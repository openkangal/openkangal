// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a file holds beside solids: skins, wires and points, each a body of
//! its own kind.
//!
//! | STEP | body |
//! |------|------|
//! | `SHELL_BASED_SURFACE_MODEL` | a sheet, its shells the shells of the file |
//! | `FACE_BASED_SURFACE_MODEL` | a sheet of its connected sets of faces |
//! | `GEOMETRIC_CURVE_SET`, `GEOMETRIC_SET` | a wire of the curves, points, a sheet of the B-spline surfaces |
//! | `EDGE_BASED_WIREFRAME_MODEL` | a wire of its edges |
//!
//! Faces of a skin that look to different sides are turned to agree. A skin
//! that does not hold together (three faces at an edge, a face that cannot be
//! built) comes in shell by shell, and where that fails too face by face: what
//! can be built is there, unsewn, and the notice says so. Nothing is sewn over
//! a gap: Join and Healing do that, with a distance the person chooses.

use super::brep::{self, Builder, Reader};
use super::free_curves;
use super::gaps::Healed;
use super::parse::{Graph, Param};
use super::{Look, Refused, Units};
use crate::import::taken::{Limit, Taking};
use crate::import::{bounds, ImportError};
use glam::DVec3;
use kangal_kernel::body::{point_body, surface_patch, wire};
use kangal_kernel::brep::Solid;
use kangal_kernel::surface::Surface;
use kangal_kernel::tol;
use std::collections::{BTreeMap, HashMap, HashSet};

/// The surface models.
const SKINS: [&str; 2] = ["SHELL_BASED_SURFACE_MODEL", "FACE_BASED_SURFACE_MODEL"];
/// The models of curves and points.
const WIRES: [&str; 3] = [
    "GEOMETRIC_CURVE_SET",
    "GEOMETRIC_SET",
    "EDGE_BASED_WIREFRAME_MODEL",
];
/// More pieces without a name than this are one body: a tree of thousands of
/// features helps nobody.
const MANY: usize = 100;

/// A body of a part that is no solid: a sheet, a wire or points.
#[derive(Clone, Debug)]
pub struct Loose {
    /// Its own name in the file.
    pub name: Option<String>,
    /// The layer the file puts it on.
    pub layer: Option<String>,
    pub body: Solid,
    pub look: Look,
}

/// Which entity of the file is a loose body, and how `how` has it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Wanted {
    Yes,
    /// The person asked for files without it.
    SwitchedOff,
    No,
}

pub(super) fn wanted(g: &Graph, id: u64, how: Taking) -> Wanted {
    let Some(e) = g.get(id) else {
        return Wanted::No;
    };
    let off = if SKINS.iter().any(|n| e.is(n)) {
        how.skip_surfaces
    } else if WIRES.iter().any(|n| e.is(n)) {
        how.skip_curves
    } else {
        return Wanted::No;
    };
    match off {
        true => Wanted::SwitchedOff,
        false => Wanted::Yes,
    }
}

/// Every loose body of the file. Curves that only draw a dimension or a note
/// are none.
pub(super) fn all(g: &Graph) -> Vec<u64> {
    let noted: HashSet<u64> = (g.entities.iter())
        .filter(|(_, e)| e.records.iter().any(|r| r.name.contains("ANNOTATION")))
        .flat_map(|(_, e)| &e.records)
        .filter_map(|r| r.params.get(2)?.as_ref_id())
        .collect();
    let kinds = SKINS.iter().chain(&WIRES);
    let mut out: Vec<u64> = kinds.flat_map(|n| g.all(n)).collect();
    out.retain(|id| !noted.contains(id));
    out.sort_unstable();
    out.dedup();
    out
}

/// What reading a part's loose bodies came to.
#[derive(Default)]
pub(super) struct Found {
    pub bodies: Vec<Loose>,
    pub healed: Healed,
    /// What there is to know about them, a sentence each.
    pub notes: Vec<String>,
}

/// The references in parameter `i` of the first record of `id`.
fn members(g: &Graph, id: u64, i: usize) -> Vec<u64> {
    let list = |id| g.get(id)?.records.first()?.params.get(i)?.as_list();
    let refs = list(id).unwrap_or(&[]).iter();
    refs.filter_map(Param::as_ref_id).collect()
}

/// The name the file gives entity `id`.
pub(super) fn name_of(g: &Graph, id: u64) -> Option<String> {
    let kinds = SKINS.iter().chain(&WIRES);
    let e = g.get(id)?;
    let r = kinds.filter_map(|n| e.record(n)).next()?;
    let name = r.params.first()?.as_str()?.trim();
    (!name.is_empty()).then(|| name.to_owned())
}

/// The layer of every entity that has one.
pub(super) fn layers(g: &Graph) -> HashMap<u64, String> {
    let mut out = HashMap::new();
    for id in g.all("PRESENTATION_LAYER_ASSIGNMENT") {
        let name = g
            .get(id)
            .and_then(|e| e.record("PRESENTATION_LAYER_ASSIGNMENT"))
            .and_then(|r| r.params.first()?.as_str())
            .map(str::trim)
            .filter(|n| !n.is_empty());
        let Some(name) = name else { continue };
        for item in members(g, id, 2) {
            out.entry(item).or_insert_with(|| name.to_owned());
        }
    }
    out
}

/// The loose bodies `items` of the part `part`. What cannot be read goes to
/// `refused`.
pub(super) fn read(
    g: &Graph,
    part: &str,
    items: &[(u64, Units)],
    (colours, layers): (&HashMap<u64, [u8; 3]>, &HashMap<u64, String>),
    how: Taking,
    refused: &mut Vec<Refused>,
) -> Found {
    let mut found = Found::default();
    for &(id, units) in items {
        if kangal_kernel::interrupt::stopped() {
            break;
        }
        let name = name_of(g, id);
        let shown = name.clone().unwrap_or_else(|| part.to_owned());
        let layer = layers.get(&id).cloned();
        let is_skin = SKINS.iter().any(|n| g.get(id).is_some_and(|e| e.is(n)));
        let mut read = Item {
            g,
            units,
            how,
            colours,
            id,
            said: Vec::new(),
            healed: Healed::default(),
        };
        let bodies = match is_skin {
            true => read.skin().map(|b| vec![b]),
            false => read.set(),
        };
        found.healed = found.healed.and(read.healed);
        let said = read.said.into_iter().map(|s| format!("{shown}: {s}"));
        found.notes.extend(said);
        match bodies {
            Ok(bodies) => found
                .bodies
                .extend(bodies.into_iter().map(|(body, look)| Loose {
                    name: name.clone(),
                    layer: layer.clone(),
                    body,
                    look,
                })),
            Err(why) => refused.push(Refused { name: shown, why }),
        }
    }
    found.bodies = gathered(found.bodies);
    found
}

/// Pieces of one name, layer and kind are one body; so are those without a
/// name when they are more than [`MANY`].
pub(crate) fn gathered(all: Vec<Loose>) -> Vec<Loose> {
    let many = all.iter().filter(|l| l.name.is_none()).count() > MANY;
    let mut groups: Vec<Vec<Loose>> = Vec::new();
    let mut at = HashMap::new();
    for l in all {
        if l.name.is_none() && !many {
            groups.push(vec![l]);
            continue;
        }
        let kind = (l.body.faces.is_empty(), l.body.edges.is_empty());
        let key = (l.name.clone(), l.layer.clone(), kind);
        let k = *at.entry(key).or_insert_with(|| {
            groups.push(Vec::new());
            groups.len() - 1
        });
        groups[k].push(l);
    }
    groups.into_iter().filter_map(one).collect()
}

/// Wires that meet end to end as one wire each.
pub(crate) fn chained(wires: Vec<Solid>) -> Vec<Solid> {
    fn root(of: &mut [usize], mut k: usize) -> usize {
        while of[k] != k {
            of[k] = of[of[k]];
            k = of[k];
        }
        k
    }
    let mut of: Vec<usize> = (0..wires.len()).collect();
    let mut grid: HashMap<(i64, i64, i64), Vec<(usize, DVec3)>> = HashMap::new();
    let ends = |w: &Solid| -> Vec<DVec3> {
        let ends = w.edges.iter().flat_map(|e| [e.start, e.end]);
        ends.map(|v| w.vertices[v]).collect()
    };
    for (k, w) in wires.iter().enumerate() {
        for p in ends(w) {
            let (x, y, z) = bounds::grid_cell(p, 2.0 * tol::LINEAR);
            for d in 0..27 {
                let cell = (x + d % 3 - 1, y + d / 3 % 3 - 1, z + d / 9 - 1);
                let near = grid.get(&cell).into_iter().flatten();
                for &(other, _) in near.filter(|n| n.1.distance(p) <= tol::LINEAR) {
                    let (a, b) = (root(&mut of, k), root(&mut of, other));
                    of[a.max(b)] = a.min(b);
                }
            }
            grid.entry((x, y, z)).or_default().push((k, p));
        }
    }
    let mut groups: BTreeMap<usize, Vec<&Solid>> = BTreeMap::new();
    for (k, w) in wires.iter().enumerate() {
        groups.entry(root(&mut of, k)).or_default().push(w);
    }
    let joined = |group: Vec<&Solid>| match group.as_slice() {
        [one] => (*one).clone(),
        several => {
            let edges = several.iter().flat_map(|w| &w.edges);
            let curves: Vec<_> = edges.map(|e| (e.curve.clone(), [e.t0, e.t1])).collect();
            wire(&curves).unwrap_or_else(|_| Solid::side_by_side(several))
        }
    };
    groups.into_values().map(joined).collect()
}

/// The pieces side by side, with their colours.
fn one(mut pieces: Vec<Loose>) -> Option<Loose> {
    if pieces.len() < 2 {
        return pieces.pop();
    }
    let body = Solid::side_by_side(&pieces.iter().map(|l| &l.body).collect::<Vec<_>>());
    let first = pieces[0].look.body;
    let shared = first.filter(|_| pieces.iter().all(|l| l.look.body == first));
    let mut faces = Vec::new();
    let mut before = 0;
    for l in &pieces {
        let count = l.body.faces.len();
        let own: HashMap<usize, [u8; 3]> = l.look.faces.iter().copied().collect();
        faces.extend((0..count).filter_map(|k| {
            let of_piece = l.look.body.filter(|_| shared.is_none());
            Some((before + k, own.get(&k).copied().or(of_piece)?))
        }));
        before += count;
    }
    let first = pieces.swap_remove(0);
    Some(Loose {
        body,
        look: Look {
            body: shared,
            faces,
            material: None,
        },
        ..first
    })
}

/// One entity being read.
struct Item<'a> {
    g: &'a Graph,
    units: Units,
    how: Taking,
    colours: &'a HashMap<u64, [u8; 3]>,
    id: u64,
    said: Vec<String>,
    healed: Healed,
}

/// A sheet with the entity of each of its faces.
type Skin = (Solid, Vec<u64>);

impl Item<'_> {
    /// The sheet of a surface model.
    fn skin(&mut self) -> Result<(Solid, Look), ImportError> {
        let shells = members(self.g, self.id, 1);
        if shells.is_empty() {
            return Err(brep::missing(self.id, "SHELL"));
        }
        let (mut sheet, entities) = match self.whole(&shells) {
            Ok(skin) => skin,
            Err(why) => self.in_pieces(&shells, why)?,
        };
        if !self.how.exact {
            let same = super::analytic::recognise_faces(&mut sheet);
            self.healed.surfaces.recognised = self.healed.surfaces.recognised.and(same);
        }
        let closed = closed_shells(&sheet);
        if closed > 0 {
            self.said.push(match sheet.shells.len() {
                1 => "a closed skin, read as a surface: Close Surface makes the solid of it"
                    .to_owned(),
                n => format!(
                    "{closed} of its {n} skins are closed: Close Surface makes solids of them"
                ),
            });
        }
        let look = self.look(&shells, &entities);
        Ok((sheet, look))
    }

    /// The faces of all `shells` as one sheet; tried once more at the usual
    /// accuracy when the file states a finer one.
    fn whole(&mut self, shells: &[u64]) -> Result<Skin, ImportError> {
        let wider = Limit::wider(self.units.uncertainty);
        let once = |uncertainty: f64| {
            let units = Units {
                uncertainty,
                ..self.units
            };
            let mut b = Builder::new(self.g, units, self.how);
            b.add_shells(shells)?;
            b.finish_sheet()
        };
        let first = once(self.units.uncertainty);
        let read = match (first, wider) {
            (Err(why), Some(wider)) if !kangal_kernel::interrupt::stopped() => {
                once(wider).or(Err(why))
            }
            (first, _) => first,
        }?;
        self.healed = self.healed.and(read.healed);
        match read.turned {
            0 => {}
            1 => self
                .said
                .push("1 face was turned to agree with the others".into()),
            n => (self.said).push(format!("{n} faces were turned to agree with the others")),
        }
        Ok((read.sheet, read.entities))
    }

    /// Shell by shell, and face by face where a shell does not hold together
    /// (`why` the whole did not).
    fn in_pieces(&mut self, shells: &[u64], why: ImportError) -> Result<Skin, ImportError> {
        let mut done: Vec<Skin> = Vec::new();
        let (mut apart, mut lost) = (0, 0);
        for &shell in shells {
            if shells.len() > 1 {
                if let Ok(skin) = self.whole(&[shell]) {
                    done.push(skin);
                    continue;
                }
            }
            let b = Builder::new(self.g, self.units, self.how);
            let (faces, along) = b.shell_faces(shell)?;
            for face in faces {
                if kangal_kernel::interrupt::stopped() {
                    return Err(why);
                }
                let mut b = Builder::new(self.g, self.units, self.how);
                match b.add_faces(&[face], along).and_then(|()| b.finish_sheet()) {
                    Ok(read) => {
                        self.healed = self.healed.and(read.healed);
                        done.push((read.sheet, read.entities));
                        apart += 1;
                    }
                    Err(_) => lost += 1,
                }
            }
        }
        if done.is_empty() {
            return Err(why);
        }
        if apart + lost > 0 {
            let out = match lost {
                0 => String::new(),
                n => format!(", {n} could not be built and are left out"),
            };
            self.said.push(format!(
                "its faces do not hold together as the file has them ({}): {apart} are in one by one, unsewn{out}",
                why.detail
            ));
        }
        let sheet = Solid::side_by_side(&done.iter().map(|d| &d.0).collect::<Vec<_>>());
        Ok((sheet, done.into_iter().flat_map(|d| d.1).collect()))
    }

    /// The colours: a face's own, its shell's, the model's.
    fn look(&self, shells: &[u64], entities: &[u64]) -> Look {
        let of = |id: &u64| self.colours.get(id).copied();
        let mut of_shell: HashMap<u64, [u8; 3]> = HashMap::new();
        let b = Builder::new(self.g, self.units, self.how);
        for shell in shells {
            if let (Some(c), Ok((faces, _))) = (of(shell), b.shell_faces(*shell)) {
                of_shell.extend(faces.into_iter().map(|f| (f, c)));
            }
        }
        let body = of(&self.id);
        let faces = (entities.iter().enumerate())
            .filter_map(|(k, f)| Some((k, of(f).or_else(|| of_shell.get(f).copied())?)))
            .filter(|(_, c)| Some(*c) != body)
            .collect();
        Look {
            body,
            faces,
            material: None,
        }
    }

    /// The bodies of a set of curves, points and surfaces: one of each kind.
    fn set(&mut self) -> Result<Vec<(Solid, Look)>, ImportError> {
        let g = self.g;
        let r = Reader::new(g, self.units, self.how);
        let mut b = Builder::new(g, self.units, self.how);
        let (mut points, mut patches) = (Vec::new(), Vec::new());
        let mut left: BTreeMap<String, usize> = BTreeMap::new();
        let mut curves: Vec<free_curves::Piece> = Vec::new();
        let edges = g
            .get(self.id)
            .is_some_and(|e| e.is("EDGE_BASED_WIREFRAME_MODEL"));
        for item in members(g, self.id, 1) {
            if edges {
                for edge in members(g, item, 1) {
                    if b.add_edge(edge).is_err() {
                        *left.entry("EDGE_CURVE".into()).or_default() += 1;
                    }
                }
                continue;
            }
            let Some(e) = g.get(item) else { continue };
            if e.is("CARTESIAN_POINT") {
                points.push(r.point(item)?);
                continue;
            }
            if super::spline::is_bspline_surface(e) {
                match r.surface(item).ok().and_then(|s| patch(&s)) {
                    Some(sheet) => patches.push(sheet),
                    None => *left.entry(e.type_name()).or_default() += 1,
                }
                continue;
            }
            match free_curves::pieces(&r, item) {
                Ok(pieces) => {
                    for (curve, range) in &pieces {
                        b.add_curve(curve.clone(), *range);
                    }
                    curves.extend(pieces);
                }
                Err(_) => *left.entry(e.type_name()).or_default() += 1,
            }
        }
        let mut out = Vec::new();
        let look = Look {
            body: self.colours.get(&self.id).copied(),
            ..Look::default()
        };
        match b.finish_wire() {
            Ok(Some((all, healed))) => {
                self.healed = self.healed.and(healed);
                out.push((all, Look::default()));
            }
            Ok(None) => {}
            // They do not hold together: each on its own.
            Err(why) => {
                let one = |c: &free_curves::Piece| wire(std::slice::from_ref(c)).ok();
                let each: Vec<Solid> = curves.iter().filter_map(one).collect();
                if each.is_empty() {
                    return Err(why);
                }
                self.said.push(format!(
                    "{} of its {} curves are in, side by side ({})",
                    each.len(),
                    curves.len(),
                    why.detail
                ));
                let whole = Solid::side_by_side(&each.iter().collect::<Vec<_>>());
                out.push((whole, Look::default()));
            }
        }
        if !patches.is_empty() {
            let sheet = Solid::side_by_side(&patches.iter().collect::<Vec<_>>());
            out.push((sheet, look));
        }
        if !points.is_empty() {
            if let Some(why) = bounds::too_large(&points) {
                return Err(why);
            }
            let body = point_body(&points)
                .map_err(|e| ImportError::new("err_step_bad_geometry", e.to_string()))?;
            out.push((body, Look::default()));
        }
        let left: Vec<(String, usize)> = left.into_iter().collect();
        if out.is_empty() {
            return Err(match left.is_empty() {
                true => brep::missing(self.id, "a curve or a point"),
                false => brep::unmapped(&left),
            });
        }
        if !left.is_empty() {
            let what = brep::unmapped(&left).detail;
            self.said
                .push(format!("without what has no end or is not read: {what}"));
        }
        Ok(out)
    }
}

/// A surface that ends of itself, whole.
fn patch(s: &Surface) -> Option<Solid> {
    let d = s.domain();
    let ends = d.u.iter().chain(&d.v).all(|x| x.is_finite());
    ends.then(|| surface_patch(s, d.u, d.v).ok()).flatten()
}

/// The shells without a free edge.
fn closed_shells(sheet: &Solid) -> usize {
    let mut uses = vec![0usize; sheet.edges.len()];
    for ce in sheet.faces.iter().flat_map(|f| f.loops.iter().flatten()) {
        uses[ce.edge] += 1;
    }
    let closed = |faces: &[usize]| {
        let mut edges = (faces.iter()).flat_map(|&f| sheet.faces[f].loops.iter().flatten());
        edges.all(|ce| uses[ce.edge] == 2)
    };
    (sheet.shells.iter())
        .filter(|s| !s.faces.is_empty() && closed(&s.faces))
        .count()
}
