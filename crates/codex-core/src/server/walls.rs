//! The frame task only picks up a check and returns readings. Scheduling,
//! graph changes and storage all run outside it.
use super::*;
use crate::coords::BlockId;
use crate::paths::Graph;
use crate::walls::{Backing, Check, Evidence, Link, Pressure, Wall};
use serde::Deserialize;

pub(super) type Fixed = dyn Fn(BlockId, Link) -> Backing + Send + Sync;

#[derive(Default)]
pub(super) struct Monitor {
    serial: u64,
    active: Option<Check>,
    result: Option<(BlockId, Evidence)>,
    verifying: Option<mpsc::Receiver<Backing>>,
    waiting: Option<Instant>,
    pressure: Pressure,
    stamp: (u64, u64),
    recent: Vec<(Link, Instant)>,
    first: Vec<(Check, Instant)>,
}

impl Monitor {
    fn cancel(&mut self) {
        self.active = None;
        self.result = None;
        self.verifying = None;
        self.waiting = None;
        self.pressure = Pressure::default();
    }

    fn start(&mut self, choices: &[(Link, Option<u64>)], now: Instant) {
        self.recent.retain(|(_, until)| *until > now);
        self.first
            .retain(|(_, then)| now.duration_since(*then) < Duration::from_secs(20));
        if let Some(&(link, reopen)) = choices
            .iter()
            .find(|(l, _)| !self.recent.iter().any(|(r, _)| l.same(*r)))
        {
            self.serial += 1;
            self.active = Some(Check {
                link,
                reopen,
                serial: self.serial,
            });
        }
    }

    // A closure needs a live barrier and an independent file search.
    // Reopening instead requires two separate live walks through it.
    fn reopen(&mut self, c: Check, e: Evidence, now: Instant) -> bool {
        self.cancel();
        let old = self
            .first
            .iter()
            .position(|(old, _)| old.link.same(c.link))
            .map(|i| self.first.swap_remove(i));
        if c.reopen.is_some() && e == Evidence::Free {
            if old.is_some_and(|(old, then)| {
                old.reopen == c.reopen && now.duration_since(then) < Duration::from_secs(20)
            }) {
                return true;
            }
            self.first.push((c, now));
            self.recent.push((c.link, now + Duration::from_millis(600)));
        } else {
            let seconds = match e {
                Evidence::Free => 15,
                Evidence::Wall => 6,
                Evidence::Unknown => 3,
            };
            self.recent
                .push((c.link, now + Duration::from_secs(seconds)));
        }
        false
    }
}

/// Closest link on the travelled leg, preferring the next one at a
/// shared endpoint. A button press never skips past a special action.
fn ahead(graph: &Graph, path: &PathInfo, here: Here, manual: bool) -> Vec<Link> {
    if !here.have_height || !path.found || path.map != here.map || path.blocked.is_some() {
        return Vec::new();
    }
    let nodes = &path.walk_nodes;
    if nodes.len() < 2 || nodes.iter().any(|&n| n as usize >= graph.node_count()) {
        return Vec::new();
    }
    let points: Vec<_> = nodes.iter().map(|&n| graph.position(n)).collect();
    let Some((mut start, q, off)) = crate::navigate::cursor(&points, here.at, true) else {
        return Vec::new();
    };
    if off > if manual { 3. } else { 5. } {
        return Vec::new();
    }
    if let Some(p) = points.get(start + 1)
        && (q[0] - p[0]).hypot(q[1] - p[1]) < 0.20
    {
        start += 1;
    }
    let mut result = Vec::new();
    for pair in nodes[start..].windows(2) {
        if pair[0] == pair[1] {
            continue;
        }
        let Some(ends) = graph.wall_link(pair[0], pair[1]) else {
            // A step too short to be told apart from the next one.
            let [a, b] = [pair[0], pair[1]].map(|n| graph.position(n));
            if manual
                && (a[0] - b[0]).hypot(a[1] - b[1]) < 0.75
                && graph.walk_edge(pair[0], pair[1])
            {
                continue;
            }
            break;
        };
        let link = Link {
            map: here.map,
            ends,
        };
        if manual {
            result.push(link);
            break;
        }
        if !link.near(here.map, here.at) {
            break;
        }
        result.push(link);
        if result.len() == 5 {
            break;
        }
    }
    result
}

impl Hub {
    pub fn set_wall_verifier(&self, f: impl Fn(BlockId, Link) -> Backing + Send + Sync + 'static) {
        let _ = self.fixed_wall.set(Arc::new(f));
    }

    pub fn try_wall_check(
        &self,
        input: impl FnOnce(Link) -> Option<(crate::paths::Point, [f32; 2])>,
    ) -> Option<Check> {
        let mut m = self.walls.try_lock().ok()?;
        let c = m.active?;
        if c.reopen.is_none()
            && let Some((at, dir)) = input(c.link)
        {
            m.pressure.update(c.link, at, dir, Instant::now());
        } else {
            m.pressure = Pressure::default();
        }
        if m.result.is_some() || m.verifying.is_some() || m.waiting.is_some() {
            return None;
        }
        m.active
    }

    pub fn try_wall_result(&self, c: Check, id: BlockId, e: Evidence) -> bool {
        let Ok(mut m) = self.walls.try_lock() else {
            return false;
        };
        if m.active == Some(c) && m.result.is_none() && m.verifying.is_none() && m.waiting.is_none()
        {
            m.result = Some((id, e));
        }
        true
    }

    fn wall_choices(&self, g: &mut Graphs, manual: bool) -> Vec<(Link, Option<u64>)> {
        let Some(p) = self
            .latest()
            .filter(|p| !p.settling && !p.frame_uncertain && p.walking().is_some_and(|m| m.live))
        else {
            return Vec::new();
        };
        let Some(h) = Here::of(&p).filter(|h| h.have_height) else {
            return Vec::new();
        };
        let mut choices = Vec::new();
        let path = self.state.lock().ok().and_then(|s| s.path.path.clone());
        if let Some(path) = path
            && let Some(graph) = g.get(h.map, &|_| {})
        {
            choices.extend(
                ahead(&graph, &path, h, manual)
                    .into_iter()
                    .map(|l| (l, None)),
            );
        }
        if !manual {
            choices.extend(
                g.walls
                    .closed
                    .iter()
                    .filter(|w| !w.manual && w.link.near(h.map, h.at))
                    .map(|w| (w.link, Some(w.id))),
            );
        }
        choices
    }

    fn wall_changed(&self, g: &mut Graphs, wall: Wall, closing: bool) -> bool {
        g.apply_walls(wall.link.map);
        // Discard stale searches as well as the nearby-line fallback.
        self.world_epoch.fetch_add(2, Ordering::AcqRel);
        self.clear_world_paths();
        let saved = g.walls.save();
        self.log(&format!(
            "walking wall: {:?} {}, manual={}, saved={saved}{}",
            wall.link,
            if closing { "closed" } else { "reopened" },
            wall.manual,
            g.walls
                .problem()
                .map(|p| format!(" ({p})"))
                .unwrap_or_default()
        ));
        saved
    }

    pub(super) fn check_walls(&self) {
        self.check_walls_at(Instant::now());
    }

    pub(super) fn check_walls_at(&self, now: Instant) {
        let Some(verify) = self.fixed_wall.get() else {
            return;
        };
        let Ok(mut g) = self.graphs.lock() else {
            return;
        };
        let stamp = (g.generation, self.load_now().unwrap_or(u64::MAX));
        let choices = self.wall_choices(&mut g, false);
        let Ok(mut m) = self.walls.lock() else { return };
        if stamp != m.stamp || choices.is_empty() {
            m.stamp = stamp;
            m.cancel();
            m.first.clear();
        }
        if let Some(c) = m.active {
            if !choices.contains(&(c.link, c.reopen)) {
                m.cancel();
            } else if m.verifying.is_some() || m.waiting.is_some() {
                let backing = if let Some(rx) = &m.verifying {
                    match rx.try_recv() {
                        Err(mpsc::TryRecvError::Empty) => return,
                        Ok(result) => result,
                        Err(_) => Backing::Absent,
                    }
                } else {
                    Backing::Uncertain
                };
                if backing == Backing::Fixed
                    || (backing == Backing::Uncertain && m.pressure.stuck(now))
                {
                    m.cancel();
                    drop(m);
                    if let Some(w) = g.walls.close(c.link, false) {
                        self.wall_changed(&mut g, w, true);
                    }
                    return;
                }
                if backing == Backing::Uncertain {
                    m.verifying = None;
                    if now < *m.waiting.get_or_insert(now + Duration::from_secs(4)) {
                        return;
                    }
                }
                m.cancel();
                m.recent.push((c.link, now + Duration::from_secs(6)));
            } else if let Some((id, e)) = m.result.take() {
                if c.reopen.is_none() && e == Evidence::Wall {
                    let (tx, rx) = mpsc::channel();
                    let verify = verify.clone();
                    // File reads must never stall the game or path thread.
                    if std::thread::Builder::new()
                        .name("codex-wall".into())
                        .spawn(move || {
                            let _ = tx.send(verify(id, c.link));
                        })
                        .is_ok()
                    {
                        m.verifying = Some(rx);
                        return;
                    }
                }
                if m.reopen(c, e, now)
                    && let Some(key) = c.reopen
                {
                    drop(m);
                    if let Some(w) = g.walls.reopen(key, false) {
                        self.wall_changed(&mut g, w, false);
                    }
                    return;
                }
            } else {
                return;
            }
        }
        m.start(&choices, now);
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
enum Change {
    #[serde(rename = "here")]
    Here(bool),
    #[serde(rename = "reopen")]
    Reopen(u64),
}

pub(super) fn handle(stream: &mut TcpStream, hub: &Hub, req: &Request) -> std::io::Result<()> {
    let Ok(mut g) = hub.graphs.lock() else {
        return respond_error(
            stream,
            "503 Service Unavailable",
            "The walking map is busy.",
        );
    };
    match req.method.as_str() {
        "GET" => {
            let walls = g.walls.closed.clone();
            drop(g);
            respond_json(stream, "200 OK", &walls)
        }
        "POST" => {
            let (wall, closing) = match serde_json::from_slice::<Change>(&req.body) {
                Ok(Change::Here(true)) => {
                    let Some((link, _)) = hub.wall_choices(&mut g, true).first().copied() else {
                        return respond_error(
                            stream,
                            "409 Conflict",
                            "No walking path is close enough. Stand on the way just before the wall.",
                        );
                    };
                    (g.walls.close(link, true), true)
                }
                Ok(Change::Reopen(id)) => (g.walls.reopen(id, true), false),
                _ => {
                    return respond_error(
                        stream,
                        "400 Bad Request",
                        "Choose a wall to reopen or mark one here.",
                    );
                }
            };
            let Some(w) = wall else {
                return respond_error(
                    stream,
                    "409 Conflict",
                    if closing {
                        "The way is already closed or the list is full."
                    } else {
                        "That wall is no longer on the list."
                    },
                );
            };
            if !closing && let Ok(mut m) = hub.walls.lock() {
                m.recent
                    .push((w.link, Instant::now() + Duration::from_secs(30)));
            }
            let saved = hub.wall_changed(&mut g, w, closing);
            let problem = g.walls.problem().map(String::from);
            drop(g);
            respond_json(
                stream,
                "200 OK",
                &serde_json::json!({"wall":w,"saved":saved,"problem":problem}),
            )
        }
        _ => respond(
            stream,
            "405 Method Not Allowed",
            "text/plain",
            "method not allowed\n",
        ),
    }
}
