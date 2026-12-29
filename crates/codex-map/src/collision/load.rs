//! Stock install reader for the offline pilot. Keep the archive indices
//! open. Read one hkx at a time and reuse it for all instances of its model.
use super::*;
use crate::{
    Decompress,
    archive::{Archive, find_pem_keys, path_hash},
    binder,
    game::decompress_dcx,
    havok::{u32_le, u64_le},
    navmesh::{NavMesh, read_binder},
};
use std::{
    collections::{BTreeMap, HashMap},
    path::Path,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Collision,
    Connect,
    Asset,
}

#[derive(Debug)]
pub struct Part {
    pub name: String,
    pub model: String,
    pub kind: Kind,
    pub transform: Placement,
    pub entity: u32,
    pub instance: u32,
    /// Uninterpreted MSB groups. Availability still needs runtime state.
    pub display: [u32; 8],
    pub draw: [u32; 8],
    pub collision_mask: [u32; 32],
    /// ConnectCollision's local collision index (-1 for none) and raw
    /// destination bytes. A 255 component is left unresolved.
    pub connection: Option<(i32, [u8; 4])>,
}
fn words<const N: usize>(b: &[u8], at: usize) -> Result<[u32; N]> {
    let mut out = [0; N];
    for (i, w) in out.iter_mut().enumerate() {
        *w = u32_le(b, at + 4 * i)?
    }
    Ok(out)
}

fn offset(b: &[u8], at: usize) -> Result<usize> {
    let i = u64_le(b, at)? as usize;
    if i >= b.len() {
        return Err("MSB offset outside file".into());
    }
    Ok(i)
}
fn name(b: &[u8], at: usize) -> Result<String> {
    let s = binder::utf16_at(
        b.get(..b.len().min(at + 512))
            .ok_or("MSB string out of range")?,
        at,
    );
    if s.is_empty() {
        return Err("missing MSB name".into());
    }
    Ok(s)
}
/// Read model references explicitly. Do not infer models from part suffixes.
/// ConnectCollision stays distinct, it does not activate a walk or another
/// instance of a mesh already placed by a collision part.
pub fn parts(b: &[u8]) -> Result<Vec<Part>> {
    if !b.starts_with(b"MSB ") {
        return Err("not an MSB".into());
    }
    let mut at = 16;
    let mut models = vec![];
    let mut parts = vec![];
    for _ in 0..16 {
        let table = name(b, offset(b, at + 8)?)?;
        let n = u32_le(b, at + 4)? as usize;
        if !(1..=1 << 20).contains(&n) {
            return Err("invalid MSB count".into());
        }
        for i in 0..n - 1 {
            let o = offset(b, at + 16 + i * 8)?;
            let read_name = || name(b, o + offset(b, o)?);
            match table.as_str() {
                "MODEL_PARAM_ST" => models.push(read_name()?.to_ascii_lowercase()),
                "PARTS_PARAM_ST" => {
                    let kind = match u32_le(b, o + 12)? {
                        5 => Kind::Collision,
                        11 => Kind::Connect,
                        13 => Kind::Asset,
                        _ => continue,
                    };
                    let model = models
                        .get(u32_le(b, o + 20)? as usize)
                        .ok_or("invalid MSB model reference")?
                        .clone();
                    let transform = Placement {
                        position: vector(b, o + 32)?,
                        degrees: vector(b, o + 44)?,
                        scale: vector(b, o + 56)?,
                    };
                    let e = offset(b, o + 96)?;
                    let groups = o + offset(b, o + 80)?;
                    let connection = if kind == Kind::Connect {
                        let data = o + offset(b, o + 104)?;
                        Some((u32_le(b, data)? as i32, u32_le(b, data + 4)?.to_le_bytes()))
                    } else {
                        None
                    };
                    parts.push(Part {
                        display: words(b, groups)?,
                        draw: words(b, groups + 32)?,
                        collision_mask: words(b, groups + 64)?,
                        connection,
                        name: read_name()?,
                        model,
                        kind,
                        transform,
                        instance: u32_le(b, o + 8)?,
                        entity: if e == 0 { 0 } else { u32_le(b, o + e)? },
                    });
                }
                _ => {}
            }
        }
        if table == "PARTS_PARAM_ST" {
            return Ok(parts);
        }
        at = offset(b, at + 16 + 8 * (n - 1))?;
        if at == 0 {
            break;
        }
    }
    Err("missing MSB parts".into())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Layer {
    High,
    Low,
    Extern,
    AssetHigh,
    AssetLow,
}
impl Layer {
    fn prefix(self) -> char {
        match self {
            Self::High | Self::AssetHigh => 'h',
            Self::Low | Self::AssetLow => 'l',
            Self::Extern => 'f',
        }
    }
}

/// The returned tree contains only placements accepted by the caller.
/// Counts in shapes, materials and unknown are pre-instancing.
#[derive(Default, Debug)]
pub struct Report {
    pub members: usize,
    pub empty: usize,
    pub placed: usize,
    pub posed: usize,
    pub no_binder: usize,
    pub unsupported: BTreeMap<String, usize>,
    pub shapes: BTreeMap<String, usize>,
    pub materials: BTreeMap<i32, usize>,
    pub unknown: usize,
    pub invalid_keys: usize,
    pub extra_rows: usize,
    pub ambiguous: usize,
    pub dead: usize,
    pub max_radius: f32,
    pub unplaced: Vec<String>,
    pub errors: Vec<String>,
    pub partial: Vec<String>,
}
impl Report {
    fn record(&mut self, m: &Member) {
        self.members += 1;
        self.empty += usize::from(m.bodies.iter().all(|b| b.faces.is_empty()));
        self.posed += m.posed;
        self.unknown += m.unknown;
        self.invalid_keys += m.invalid_keys;
        self.extra_rows += m.extra_rows;
        self.ambiguous += m.ambiguous;
        self.dead += m.dead;
        self.max_radius = self.max_radius.max(m.max_radius);
        for (k, n) in &m.shapes {
            *self.shapes.entry(k.clone()).or_default() += n
        }
        for (k, n) in &m.unsupported {
            *self.unsupported.entry(k.clone()).or_default() += n
        }
        for (&k, n) in &m.materials {
            *self.materials.entry(k).or_default() += n
        }
    }
}

pub struct Catalog<'a> {
    archives: Vec<Archive>,
    index: HashMap<u64, (usize, usize)>,
    pub(super) decoder: &'a dyn Decompress,
}
impl<'a> Catalog<'a> {
    pub fn open(dir: &Path, decoder: &'a dyn Decompress) -> Result<Self> {
        Self::open_reusing(dir, decoder, Vec::new())
    }

    /// Reuse stock archives already opened for this install. Keep our own
    /// order (including the DLC's precedence) and open any missing ones.
    pub fn open_reusing(
        dir: &Path,
        decoder: &'a dyn Decompress,
        mut opened: Vec<(&'static str, Archive)>,
    ) -> Result<Self> {
        let keys =
            find_pem_keys(&std::fs::read(dir.join("eldenring.exe")).map_err(|e| e.to_string())?);
        let mut archives = vec![];
        let mut index = HashMap::new();
        for name in ["Data0", "Data1", "Data2", "Data3", "DLC"] {
            if name == "DLC" && !crate::dlc_installed(dir) {
                continue;
            }
            let a = match opened.iter().position(|(n, _)| *n == name) {
                Some(i) => opened.swap_remove(i).1,
                None => Archive::open(dir, name, &keys)?,
            };
            for (i, e) in a.entries.iter().enumerate() {
                index.insert(e.hash, (archives.len(), i));
            }
            archives.push(a);
        }
        Ok(Self {
            archives,
            index,
            decoder,
        })
    }

    fn entry(&mut self, path: &str) -> Result<(&mut Archive, crate::archive::Entry)> {
        let &(a, i) = self
            .index
            .get(&path_hash(path))
            .ok_or_else(|| format!("missing {path}"))?;
        let archive = &mut self.archives[a];
        let e = archive.entries[i].clone();
        Ok((archive, e))
    }
    pub(super) fn has(&self, path: &str) -> bool {
        self.index.contains_key(&path_hash(path))
    }
    pub(super) fn read(&mut self, path: &str) -> Result<Vec<u8>> {
        let (a, e) = self.entry(path)?;
        let bytes = a.read_entry(&e)?;
        if path.ends_with(".dcx") {
            decompress_dcx(self.decoder, &bytes)
        } else {
            Ok(bytes)
        }
    }
    pub fn parts(&mut self, id: BlockId) -> Result<Vec<Part>> {
        parts(&self.read(&format!("/map/mapstudio/{}.msb.dcx", id.name()))?)
    }
    /// The sizes of a block's layout and terrain files. An update that changes
    /// the block changes one of them.
    pub(super) fn sizes(&self, id: BlockId) -> [u64; 5] {
        let name = id.name();
        let terrain = |k, ext| format!("/map/m{:02}/{name}/{k}{}.{ext}", id.area(), &name[1..]);
        [
            format!("/map/mapstudio/{name}.msb.dcx"),
            terrain('l', "hkxbhd"),
            terrain('l', "hkxbdt"),
            terrain('h', "hkxbhd"),
            terrain('h', "hkxbdt"),
        ]
        .map(|path| {
            (self.index.get(&path_hash(&path)))
                .map_or(0, |&(a, i)| self.archives[a].entries[i].size)
        })
    }
    pub fn nav(&mut self, id: BlockId) -> Result<Vec<(String, NavMesh)>> {
        let name = id.name();
        read_binder(&self.read(&format!(
            "/map/m{:02}/{name}/{name}.nvmhktbnd.dcx",
            id.area()
        ))?)
    }

    /// Stream a layer. The predicate sees the exact binder member basename
    /// and MSB part. Handle errors, unplaced and unsupported before trusting
    /// a result. For assets there may be numbered states sharing a model.
    /// Select the intended state explicitly in the predicate.
    pub fn load(
        &mut self,
        frame: Frame,
        parts: &[Part],
        layer: Layer,
        accept: impl Fn(&str, &Part) -> bool,
    ) -> Result<(Block, Report)> {
        self.load_into(Builder::new(frame), parts, layer, accept)
    }

    /// Stream a local column without constructing a whole-block tree.
    /// The same completeness and placement rules as in `load` apply.
    pub fn load_window(
        &mut self,
        frame: Frame,
        parts: &[Part],
        layer: Layer,
        centre: [f32; 2],
        half: f32,
        accept: impl Fn(&str, &Part) -> bool,
    ) -> Result<(Block, Report)> {
        let local = Builder::local(frame, centre, half).ok_or("invalid collision window")?;
        self.load_into(local, parts, layer, accept)
    }

    fn load_into(
        &mut self,
        mut build: Builder,
        parts: &[Part],
        layer: Layer,
        accept: impl Fn(&str, &Part) -> bool,
    ) -> Result<(Block, Report)> {
        let frame = build.frame;
        let mut report = Report::default();
        let mut no_binder = 0;
        let assets = matches!(layer, Layer::AssetHigh | Layer::AssetLow);
        let mut by_model = BTreeMap::<&str, Vec<&Part>>::new();
        for p in parts.iter().filter(|p| (p.kind == Kind::Asset) == assets) {
            by_model.entry(&p.model).or_default().push(p)
        }
        let mut add_member =
            |label: &str, instances: &[&Part], member: Result<Member>| -> Result<()> {
                let m = match member {
                    Ok(m) => m,
                    Err(e) => {
                        report.errors.push(format!("{label}: {e}"));
                        return Ok(());
                    }
                };
                report.record(&m);
                if !m.unsupported.is_empty() {
                    report.partial.push(format!("{label}: {:?}", m.unsupported))
                }
                let before = report.placed;
                for &part in instances {
                    if accept(label, part) {
                        build.place(&m, label, &part.name, part.transform)?;
                        report.placed += 1;
                    }
                }
                if report.placed == before {
                    report.unplaced.push(label.to_string())
                }
                Ok(())
            };
        let k = layer.prefix();
        if assets {
            for (model, instances) in by_model {
                let group = model.get(..6).ok_or("short asset model")?;
                let path = format!("/asset/aeg/{group}/{model}_{k}.geomhkxbnd.dcx");
                if !self.has(&path) {
                    no_binder += 1;
                    continue;
                }
                let b = self.read(&path)?;
                for f in binder::parse(&b)? {
                    let label = basename(&f.name);
                    if !label.ends_with(".hkx") {
                        return Err(format!("unexpected asset member {label}"));
                    }
                    let end = f.offset.checked_add(f.size).ok_or("asset size overflow")?;
                    let data = b
                        .get(f.offset as usize..end as usize)
                        .ok_or("asset member outside binder")?;
                    add_member(&label, &instances, Member::read(data, None))?;
                }
            }
        } else {
            let id = frame.id.name();
            let stem = format!("/map/m{:02}/{id}/{k}{}", frame.id.area(), &id[1..]);
            let files = binder::parse(&self.read(&format!("{stem}.hkxbhd"))?)?;
            let decoder = self.decoder;
            let (a, e) = self.entry(&format!("{stem}.hkxbdt"))?;
            let mut unpack = |f: &binder::BinderFile| {
                if f.offset.checked_add(f.size).is_none_or(|end| end > e.size) {
                    return Err("collision member outside binder".to_string());
                }
                decompress_dcx(decoder, &a.read_at(&e, f.offset, f.size as usize)?)
            };
            let comp = files
                .iter()
                .find(|f| f.name.ends_with(".compendium.dcx"))
                .map(&mut unpack)
                .transpose()?;
            for f in files {
                let label = basename(&f.name);
                if label.ends_with(".compendium.dcx") {
                    continue;
                }
                let tail = label
                    .strip_suffix(".hkx.dcx")
                    .and_then(|s| s.rsplit_once('_'))
                    .ok_or_else(|| format!("unknown collision member {label}"))?
                    .1;
                let model = format!("h{tail}");
                let instances = by_model.get(model.as_str()).map_or(&[][..], Vec::as_slice);
                add_member(
                    &label,
                    instances,
                    unpack(&f).and_then(|bytes| Member::read(&bytes, comp.as_deref())),
                )?;
            }
        }
        for source in &mut build.sources {
            source.layer = Some(layer);
        }
        report.no_binder = no_binder;
        Ok((build.finish(), report))
    }
}
fn basename(path: &str) -> String {
    path.rsplit(['/', '\\'])
        .next()
        .unwrap_or_default()
        .to_ascii_lowercase()
}

impl Builder {
    /// Diagnostic reference surface. Fan-triangulate each convex nav face.
    /// The hit key is the original face index in the named nav member.
    pub fn reference(&mut self, name: &str, mesh: &NavMesh) -> Result<()> {
        let source = self.sources.len() as u32;
        self.sources.push(Source {
            block: self.frame.id,
            layer: None,
            member: name.into(),
            part: String::new(),
            body: 0,
            filter: 0,
            convex: false,
        });
        for i in 0..mesh.faces.len() {
            let edges = mesh.face_edges(i);
            let vertex = |j: usize| self.frame.project(mesh.vertices[edges[j].a as usize]);
            for j in 2..edges.len() {
                let mut p = [vertex(0), vertex(j - 1), vertex(j)];
                if !p.iter().copied().all(valid) {
                    return Err("invalid nav vertex".into());
                }
                if cross(sub(p[1], p[0]), sub(p[2], p[0]))[2] < 0. {
                    p.swap(1, 2)
                }
                self.faces.push(Triangle {
                    p,
                    source,
                    key: i as u32,
                    material: -1,
                });
            }
        }
        Ok(())
    }
}
