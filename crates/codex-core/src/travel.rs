//! Travel to a lit Site of Grace, asked for on the page (stage 55).
//!
//! The page's "Travel here" button asks the server (`POST /api/travel`),
//! the server asks the DLL ([`Traveller`]), and the DLL asks the game on
//! its frame thread: the same function the game's map calls when a grace
//! is chosen there, after the same checks. This
//! module is the part that needs no game: what can be answered and in
//! which words, the order of the checks ([`decide`]), which grace a
//! request means ([`grace_entity`]) and what the page is told
//! ([`TravelView`]).

use serde::Serialize;

/// Why the travel was not started.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// The game's travel function was not found (another game version)
    /// or the game is not supported: the page does not offer the button.
    NotOffered(String),
    /// The game has no Site of Grace with this flag.
    UnknownGrace,
    /// No character in the world: title screen, loading screen.
    NotInWorld,
    Dead,
    /// A travel asked for before has not arrived yet.
    Travelling,
    /// One of the game's menus other than its map is open, or a cutscene
    /// plays.
    Menu,
    /// Co-op, an invasion, Seamless Co-op with others in the session.
    Multiplayer,
    /// An enemy's or a boss's health bar is on the screen. The game's
    /// map cannot be opened while enemies fight the character; the mod
    /// cannot read that state itself, so it goes by what the HUD shows.
    Fighting,
    NotLit,
    /// The game's own check says no; `text` is what its map would say,
    /// in the game's language, when the text was found.
    Game {
        why: GameBlock,
        text: Option<String>,
    },
    /// The game's frame thread did not answer in time.
    NoAnswer,
}

/// What the game's own check found (the special effect on the character
/// that forbids travel).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GameBlock {
    /// 4270: the area's event flag forbids it.
    Area,
    /// 4271: others are in the world.
    Multiplayer,
    /// 4272: the game is connecting to a session.
    Session,
    /// 4282, 4286, 4288 and any other effect with the same state: set
    /// by the game's event scripts and its combat watch.
    Other(i32),
}

impl GameBlock {
    /// The special effect the game's map asks for, in the map's order.
    pub const ORDER: [i32; 6] = [4272, 4288, 4271, 4286, 4270, 4282];

    pub fn of(effect: i32) -> GameBlock {
        match effect {
            4270 => GameBlock::Area,
            4271 => GameBlock::Multiplayer,
            4272 => GameBlock::Session,
            e => GameBlock::Other(e),
        }
    }

    /// The text of the game's menu its map shows for this cause.
    pub fn text_id(effect: i32) -> i32 {
        match effect {
            4270 => 211002,
            4271 => 211003,
            4272 => 211004,
            4286 => 211005,
            4282 => 211006,
            4288 => 211007,
            _ => 211010,
        }
    }

    /// Of the effects found on the character, the one the game's map
    /// would name (its order; any other effect last).
    pub fn pick(effects: &[i32]) -> Option<i32> {
        GameBlock::ORDER
            .iter()
            .copied()
            .find(|e| effects.contains(e))
            .or_else(|| effects.first().copied())
    }
}

impl Refusal {
    /// A short word for the page and the tests.
    pub fn code(&self) -> &'static str {
        match self {
            Refusal::NotOffered(_) => "not_offered",
            Refusal::UnknownGrace => "unknown_grace",
            Refusal::NotInWorld => "not_in_world",
            Refusal::Dead => "dead",
            Refusal::Travelling => "travelling",
            Refusal::Menu => "menu",
            Refusal::Multiplayer => "multiplayer",
            Refusal::Fighting => "fighting",
            Refusal::NotLit => "not_lit",
            Refusal::Game { .. } => "game",
            Refusal::NoAnswer => "no_answer",
        }
    }

    /// The reason in plain words. The game's own sentence comes first
    /// when it has one for the cause.
    pub fn message(&self) -> String {
        match self {
            Refusal::NotOffered(why) => format!("Travel from the page is not available: {why}"),
            Refusal::UnknownGrace => "The game knows no such Site of Grace".into(),
            Refusal::NotInWorld => "The game is loading or at the title screen".into(),
            Refusal::Dead => "You can't travel while dead".into(),
            Refusal::Travelling => "Already travelling".into(),
            Refusal::Menu => "Close the game's menu first (or wait for the cutscene to end)".into(),
            Refusal::Multiplayer => "Not in co-op or other multiplayer".into(),
            Refusal::Fighting => {
                "You can't travel while enemies are near (a health bar is shown)".into()
            }
            Refusal::NotLit => "This grace is not lit yet".into(),
            Refusal::Game { why, text } => {
                let ours = match why {
                    GameBlock::Area => "The game does not allow travel from here",
                    GameBlock::Multiplayer => "Not in co-op or other multiplayer",
                    GameBlock::Session => "Not while the game joins a multiplayer session",
                    GameBlock::Other(_) => "The game does not allow travel right now",
                };
                match text.as_deref().map(str::trim).filter(|t| !t.is_empty()) {
                    Some(t) => format!("{} ({ours})", t.replace(['\r', '\n'], " ")),
                    None => ours.into(),
                }
            }
            Refusal::NoAnswer => "The game did not answer; try again".into(),
        }
    }

    /// The HTTP status of the answer.
    pub fn status(&self) -> &'static str {
        match self {
            Refusal::NotOffered(_) | Refusal::NoAnswer => "503 Service Unavailable",
            Refusal::UnknownGrace => "404 Not Found",
            _ => "409 Conflict",
        }
    }
}

/// What the DLL read of the game for one question.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Facts {
    /// A character stands in the world (not a title or loading screen).
    pub in_world: bool,
    pub dead: bool,
    /// A travel started before is still under way.
    pub travelling: bool,
    /// The game shows its normal HUD: no menu, no cutscene.
    pub normal_play: bool,
    /// The character sits at a Site of Grace (the game's own flag), so
    /// the menu that is open is the grace's.
    pub resting: bool,
    /// The game's own map is open: the menu travel is asked for in.
    pub map_open: bool,
    pub multiplayer: bool,
    /// An enemy's or a boss's health bar is on the screen.
    pub fighting: bool,
    /// The grace asked for: `None` when only "can I travel now" is asked.
    pub grace: Option<GraceFacts>,
    /// The effects on the character that forbid travel (state 278).
    pub blocking: Vec<i32>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct GraceFacts {
    /// The game has a grace with the flag asked for.
    pub known: bool,
    pub lit: bool,
}

/// The checks, in the order the answers are most useful: what is wrong
/// with the request, then what is wrong with the moment, then the grace,
/// then the game's own check. `text`: the game's sentence for an effect.
pub fn decide(f: &Facts, text: impl Fn(i32) -> Option<String>) -> Result<(), Refusal> {
    if f.grace.is_some_and(|g| !g.known) {
        return Err(Refusal::UnknownGrace);
    }
    if !f.in_world {
        return Err(Refusal::NotInWorld);
    }
    if f.dead {
        return Err(Refusal::Dead);
    }
    if f.travelling {
        return Err(Refusal::Travelling);
    }
    if !f.normal_play && !f.resting && !f.map_open {
        return Err(Refusal::Menu);
    }
    if f.multiplayer {
        return Err(Refusal::Multiplayer);
    }
    if f.fighting {
        return Err(Refusal::Fighting);
    }
    if f.grace.is_some_and(|g| !g.lit) {
        return Err(Refusal::NotLit);
    }
    if let Some(effect) = GameBlock::pick(&f.blocking) {
        return Err(Refusal::Game {
            why: GameBlock::of(effect),
            text: text(effect),
        });
    }
    Ok(())
}

/// The entity the game's travel function takes for the grace whose lit
/// flag is `flag`: `rows` are the game's graces as `(lit flag, entity)`
/// (`BonfireWarpParam`: `eventflagId`, `bonfireEntityId`). The game's map
/// passes the row's entity, so only a row with one will do.
pub fn grace_entity(rows: impl IntoIterator<Item = (u32, u32)>, flag: u32) -> Option<u32> {
    if flag == 0 {
        return None;
    }
    rows.into_iter()
        .find(|&(f, entity)| f == flag && entity != 0 && entity != u32::MAX)
        .map(|(_, entity)| entity)
}

/// A travel the game was asked for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct Started {
    /// The grace's lit flag, as asked.
    pub grace: u32,
    /// The entity given to the game.
    pub entity: u32,
}

/// The DLL's side: asks the game on its frame thread and waits for the
/// answer (a few frames).
pub trait Traveller: Send + Sync {
    fn travel(&self, grace_flag: u32) -> Result<Started, Refusal>;
}

/// Whether travel is possible right now, whatever the grace: what the
/// DLL tells the hub a few times a second.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Now {
    pub refusal: Option<Refusal>,
}

/// `GET /api/travel`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct TravelView {
    /// The game's travel function was found: the page may show buttons.
    pub offered: bool,
    /// Why not, when not offered.
    pub why: Option<String>,
    /// The setting: show the "Travel here" button (`[travel] button`).
    pub button: bool,
    /// Travel is possible right now (to a lit grace).
    pub can: bool,
    /// Why not right now: a short word and the reason in plain words.
    pub code: Option<&'static str>,
    pub reason: Option<String>,
}

impl TravelView {
    pub fn new(offered: &Result<(), String>, button: bool, now: Option<&Now>) -> TravelView {
        let refusal = match (offered, now) {
            (Err(why), _) => Some(Refusal::NotOffered(why.clone())),
            (Ok(()), None) => Some(Refusal::NotInWorld),
            (Ok(()), Some(n)) => n.refusal.clone(),
        };
        TravelView {
            offered: offered.is_ok(),
            why: offered.as_ref().err().cloned(),
            button,
            can: refusal.is_none(),
            code: refusal.as_ref().map(Refusal::code),
            reason: refusal.as_ref().map(Refusal::message),
        }
    }
}

/// The answer to `POST /api/travel`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct TravelAnswer {
    pub ok: bool,
    pub grace: u32,
    pub code: Option<&'static str>,
    pub reason: Option<String>,
    /// The reason again, where the server's other errors have theirs
    /// (the page's request helper shows it).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

impl TravelAnswer {
    pub fn of(grace: u32, result: &Result<Started, Refusal>) -> TravelAnswer {
        TravelAnswer {
            ok: result.is_ok(),
            grace,
            code: result.as_ref().err().map(Refusal::code),
            reason: result.as_ref().err().map(Refusal::message),
            error: result.as_ref().err().map(Refusal::message),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fine() -> Facts {
        Facts {
            in_world: true,
            dead: false,
            travelling: false,
            normal_play: true,
            resting: false,
            map_open: false,
            multiplayer: false,
            fighting: false,
            grace: Some(GraceFacts {
                known: true,
                lit: true,
            }),
            blocking: vec![],
        }
    }

    fn no_text(_: i32) -> Option<String> {
        None
    }

    #[test]
    fn a_lit_grace_in_normal_play_is_fine() {
        assert_eq!(decide(&fine(), no_text), Ok(()));
        // And the general question, without a grace.
        let f = Facts {
            grace: None,
            ..fine()
        };
        assert_eq!(decide(&f, no_text), Ok(()));
    }

    #[test]
    fn the_open_map_is_no_menu_to_close() {
        let map = Facts {
            normal_play: false,
            map_open: true,
            ..fine()
        };
        assert_eq!(decide(&map, no_text), Ok(()));
        // The other rules hold with the map open as without.
        let refused = |f: Facts| decide(&f, no_text).unwrap_err().code();
        assert_eq!(
            refused(Facts {
                multiplayer: true,
                ..map.clone()
            }),
            "multiplayer"
        );
        assert_eq!(
            refused(Facts {
                blocking: vec![4270],
                ..map.clone()
            }),
            "game"
        );
        assert_eq!(
            refused(Facts {
                map_open: false,
                ..map
            }),
            "menu"
        );
    }

    #[test]
    fn each_cause_refuses_with_its_own_words() {
        let cases: Vec<(Facts, &str, &str)> = vec![
            (
                Facts {
                    in_world: false,
                    ..fine()
                },
                "not_in_world",
                "The game is loading or at the title screen",
            ),
            (
                Facts {
                    dead: true,
                    ..fine()
                },
                "dead",
                "You can't travel while dead",
            ),
            (
                Facts {
                    travelling: true,
                    ..fine()
                },
                "travelling",
                "Already travelling",
            ),
            (
                Facts {
                    normal_play: false,
                    ..fine()
                },
                "menu",
                "Close the game's menu first (or wait for the cutscene to end)",
            ),
            (
                Facts {
                    multiplayer: true,
                    ..fine()
                },
                "multiplayer",
                "Not in co-op or other multiplayer",
            ),
            (
                Facts {
                    fighting: true,
                    ..fine()
                },
                "fighting",
                "You can't travel while enemies are near (a health bar is shown)",
            ),
            (
                Facts {
                    grace: Some(GraceFacts {
                        known: true,
                        lit: false,
                    }),
                    ..fine()
                },
                "not_lit",
                "This grace is not lit yet",
            ),
            (
                Facts {
                    grace: Some(GraceFacts {
                        known: false,
                        lit: false,
                    }),
                    ..fine()
                },
                "unknown_grace",
                "The game knows no such Site of Grace",
            ),
            (
                Facts {
                    blocking: vec![4270],
                    ..fine()
                },
                "game",
                "The game does not allow travel from here",
            ),
        ];
        for (facts, code, message) in cases {
            let r = decide(&facts, no_text).unwrap_err();
            assert_eq!(r.code(), code);
            assert_eq!(r.message(), message);
        }
    }

    #[test]
    fn the_order_of_the_checks() {
        // An unknown grace is said first, whatever else is wrong.
        let f = Facts {
            in_world: false,
            grace: Some(GraceFacts::default()),
            ..fine()
        };
        assert_eq!(decide(&f, no_text), Err(Refusal::UnknownGrace));
        // Loading before dead before a menu before multiplayer.
        let f = Facts {
            in_world: false,
            dead: true,
            normal_play: false,
            multiplayer: true,
            ..fine()
        };
        assert_eq!(decide(&f, no_text), Err(Refusal::NotInWorld));
        let f = Facts {
            dead: true,
            normal_play: false,
            ..fine()
        };
        assert_eq!(decide(&f, no_text), Err(Refusal::Dead));
        // Not lit before the game's own check (the map shows no travel
        // for an unlit grace at all).
        let f = Facts {
            grace: Some(GraceFacts {
                known: true,
                lit: false,
            }),
            blocking: vec![4271],
            ..fine()
        };
        assert_eq!(decide(&f, no_text), Err(Refusal::NotLit));
        // A rest at a grace is no menu to close first; another menu is.
        let f = Facts {
            normal_play: false,
            resting: true,
            ..fine()
        };
        assert_eq!(decide(&f, no_text), Ok(()));
        let f = Facts {
            normal_play: false,
            ..fine()
        };
        assert_eq!(decide(&f, no_text), Err(Refusal::Menu));
        // Multiplayer as the mod sees it before the game's effects.
        let f = Facts {
            multiplayer: true,
            blocking: vec![4270],
            ..fine()
        };
        assert_eq!(decide(&f, no_text), Err(Refusal::Multiplayer));
    }

    #[test]
    fn the_games_check_names_the_cause_as_its_map_does() {
        // The map asks 4272, 4288, 4271, 4286, 4270, 4282 in this order.
        assert_eq!(GameBlock::pick(&[4270, 4271]), Some(4271));
        assert_eq!(GameBlock::pick(&[4282, 4270, 4272]), Some(4272));
        assert_eq!(GameBlock::pick(&[4282, 4286]), Some(4286));
        // An effect the map does not know by number: the general text.
        assert_eq!(GameBlock::pick(&[9999]), Some(9999));
        assert_eq!(GameBlock::text_id(9999), 211010);
        assert_eq!(GameBlock::pick(&[]), None);
        for (effect, id) in [
            (4270, 211002),
            (4271, 211003),
            (4272, 211004),
            (4286, 211005),
            (4282, 211006),
            (4288, 211007),
        ] {
            assert_eq!(GameBlock::text_id(effect), id);
        }
        // The game's sentence comes first, ours explains it.
        let f = Facts {
            blocking: vec![4286],
            ..fine()
        };
        let r = decide(&f, |e| {
            (e == 4286).then(|| " The game says no ".to_string())
        })
        .unwrap_err();
        assert_eq!(
            r,
            Refusal::Game {
                why: GameBlock::Other(4286),
                text: Some(" The game says no ".into())
            }
        );
        assert_eq!(
            r.message(),
            "The game says no (The game does not allow travel right now)"
        );
        // The game's line breaks become spaces.
        let trapped = Refusal::Game {
            why: GameBlock::Other(4286),
            text: Some("You have been trapped.\nYou cannot travel.".into()),
        };
        assert!(
            trapped
                .message()
                .starts_with("You have been trapped. You cannot travel. (")
        );
        let r = decide(
            &Facts {
                blocking: vec![4271],
                ..fine()
            },
            no_text,
        )
        .unwrap_err();
        assert_eq!(r.message(), "Not in co-op or other multiplayer");
    }

    #[test]
    fn a_grace_is_found_by_its_lit_flag() {
        let rows = [
            (76101, 1042361950),
            (76100, 1042371950),
            (0, 5),
            (71190, 0),
            (71191, u32::MAX),
            (76101, 7),
        ];
        assert_eq!(grace_entity(rows, 76101), Some(1042361950));
        assert_eq!(grace_entity(rows, 76100), Some(1042371950));
        // No such flag, no flag at all, a row without an entity.
        assert_eq!(grace_entity(rows, 76102), None);
        assert_eq!(grace_entity(rows, 0), None);
        assert_eq!(grace_entity(rows, 71190), None);
        assert_eq!(grace_entity(rows, 71191), None);
    }

    #[test]
    fn the_view_for_the_page() {
        let ok: Result<(), String> = Ok(());
        // Offered, nothing read yet: not possible right now.
        let v = TravelView::new(&ok, true, None);
        assert!(v.offered && v.button && !v.can);
        assert_eq!(v.code, Some("not_in_world"));
        // Possible.
        let v = TravelView::new(&ok, true, Some(&Now { refusal: None }));
        assert!(v.can);
        assert_eq!((v.code, v.reason.as_deref()), (None, None));
        // Not right now.
        let now = Now {
            refusal: Some(Refusal::Menu),
        };
        let v = TravelView::new(&ok, false, Some(&now));
        assert!(v.offered && !v.button && !v.can);
        assert_eq!(v.code, Some("menu"));
        // Not offered: the reason wins over the moment.
        let v = TravelView::new(&Err("not found".into()), true, Some(&Now { refusal: None }));
        assert!(!v.offered && !v.can);
        assert_eq!(v.why.as_deref(), Some("not found"));
        assert_eq!(v.code, Some("not_offered"));
        assert_eq!(
            v.reason.as_deref(),
            Some("Travel from the page is not available: not found")
        );
    }

    #[test]
    fn the_answer_and_its_status() {
        let a = TravelAnswer::of(
            76101,
            &Ok(Started {
                grace: 76101,
                entity: 1042361950,
            }),
        );
        assert!(a.ok);
        assert_eq!((a.code, a.reason, a.error), (None, None, None));
        let r = Err(Refusal::NotLit);
        let a = TravelAnswer::of(76102, &r);
        assert!(!a.ok);
        assert_eq!(a.code, Some("not_lit"));
        assert_eq!(a.reason.as_deref(), Some("This grace is not lit yet"));
        assert_eq!(a.error, a.reason);
        assert_eq!(Refusal::NotLit.status(), "409 Conflict");
        assert_eq!(Refusal::UnknownGrace.status(), "404 Not Found");
        assert_eq!(Refusal::NoAnswer.status(), "503 Service Unavailable");
        assert_eq!(
            Refusal::NotOffered(String::new()).status(),
            "503 Service Unavailable"
        );
    }
}
