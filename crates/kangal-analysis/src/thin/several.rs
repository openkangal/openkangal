// SPDX-License-Identifier: AGPL-3.0-or-later
//! Several thin bodies as one shell. Each is meshed, held and loaded on its own;
//! where two are welded, the points of one follow the middle of the other, with
//! the way between both as a stiff arm.

use super::answers::Held;
use super::faces::{Faces, OnFace};
use super::studies::build;
use super::{ThinCase, ThinMesh};
use crate::AnalysisError;
use glam::DVec3;
use kangal_geom::brep::FaceId;
use kangal_geom::bvh::Bvh;
use kangal_midsurface::{nearest, Midsurface};
use kangal_shell::{Link, Load as Own, Model, Place, Start};
use std::collections::BTreeSet;
use std::ops::Range;

/// The middles of two welded walls are no further apart than this times both
/// thicknesses. Half would do for flat ones.
const APART: f64 = 0.65;

/// A thin body of several.
pub struct ThinPart<'a> {
    pub name: &'a str,
    pub mesh: &'a ThinMesh,
    /// Its restraints are those of the whole, in the same order for every body;
    /// one without a face on this body does nothing here.
    pub case: ThinCase<'a>,
    /// kg/m³; that of layers is their own.
    pub density: f64,
}

/// Faces of two bodies that hold together where they touch.
#[derive(Clone, Debug, PartialEq)]
pub struct Weld {
    /// What it is called in messages.
    pub name: String,
    pub bodies: [usize; 2],
    pub faces: [Vec<FaceId>; 2],
    /// They may be so far from each other, mm: a stiff arm goes over it.
    pub gap: f64,
}

/// All bodies as one model.
pub(super) struct Whole<'a> {
    pub model: Model,
    pub loads: Vec<Own>,
    /// Of each restraint.
    pub held: Vec<Vec<Held>>,
    /// The shell elements of each body.
    pub shells: Vec<Range<usize>>,
    /// Its walls, and where its numbers begin in the whole.
    pub walls: Vec<Faces<'a>>,
    pub starts: Vec<Start>,
}

pub(super) fn whole<'a>(
    parts: &[ThinPart<'a>],
    welds: &[Weld],
) -> Result<Whole<'a>, AnalysisError> {
    let count = parts.first().map_or(0, |p| p.case.restraints.len());
    let mut out = Whole {
        model: Model::default(),
        loads: Vec::new(),
        held: vec![Vec::new(); count],
        shells: Vec::new(),
        walls: Vec::with_capacity(parts.len()),
        starts: Vec::with_capacity(parts.len()),
    };
    let mut warm = false;
    for part in parts {
        let own = build(part).map_err(|e| match e {
            AnalysisError::Condition(why) if parts.len() > 1 => {
                AnalysisError::Condition(format!("{}: {why}", part.name))
            }
            e => e,
        })?;
        let start = out.model.append(own.model);
        for (all, held) in out.held.iter_mut().zip(own.held) {
            all.push(held.behind(start.point, start.spring));
        }
        for load in own.loads {
            match load {
                // It acts on everything: once is enough.
                Own::Free(_) => warm = true,
                load => out.loads.push(start.load(load)),
            }
        }
        out.shells.push(start.shell..out.model.shells.len());
        out.starts.push(start);
        out.walls.push(own.faces);
    }
    if warm {
        out.loads.push(Own::Free(1.0));
    }
    let mut welded = Welded {
        still: (out.held.iter().flatten())
            .flat_map(|h| h.grips.keys())
            .filter_map(|place| match place {
                Place::Point(p) => Some(*p),
                Place::Solid { .. } => None,
            })
            .collect(),
        tied: BTreeSet::new(),
        carries: BTreeSet::new(),
        follows: BTreeSet::new(),
    };
    for link in &out.model.links {
        if let Link::Follow { place, of } = link {
            if let Place::Point(p) = place {
                welded.tied.insert(*p);
            }
            welded.carries.extend(of.iter().map(|o| o.0));
        }
    }
    for weld in welds {
        let links = welded.join(weld, &out.walls, &out.starts)?;
        if links.is_empty() {
            return Err(AnalysisError::Condition(format!(
                "{}: its faces do not lie on each other",
                weld.name
            )));
        }
        out.model.links.extend(links);
    }
    Ok(out)
}

/// What is known of the points of the whole while welds are added.
struct Welded {
    /// Held by a restraint.
    still: BTreeSet<u32>,
    tied: BTreeSet<u32>,
    /// Others follow them.
    carries: BTreeSet<u32>,
    /// Bodies whose points follow another one.
    follows: BTreeSet<[usize; 2]>,
}

impl Welded {
    fn join(
        &mut self,
        weld: &Weld,
        walls: &[Faces],
        starts: &[Start],
    ) -> Result<Vec<Link>, AnalysisError> {
        let [one, two] = weld.bodies;
        if one == two || one.max(two) >= walls.len() {
            return Err(AnalysisError::BadInput("the bodies of a weld"));
        }
        // A narrow face between walls carries nothing; the others do.
        let on = |k: usize| -> Vec<OnFace> {
            let faces = weld.faces[k].iter();
            let own = faces.filter_map(|f| walls[weld.bodies[k]].on(*f).ok());
            own.collect()
        };
        let sides = [on(0), on(1)];
        if sides.iter().any(Vec::is_empty) {
            return Err(AnalysisError::Condition(format!(
                "{}: none of its faces on one of the bodies is a side or an end of a thin wall",
                weld.name
            )));
        }
        let ends = |k: usize| sides[k].iter().all(|f| matches!(f, OnFace::End(_)));
        // A wall that stands on another one hangs on it.
        let mut hangs = usize::from(!ends(0) || ends(1));
        let pair = |hangs: usize| [weld.bodies[hangs], weld.bodies[1 - hangs]];
        if self.follows.contains(&pair(1 - hangs)) {
            hangs = 1 - hangs;
        }
        self.follows.insert(pair(hangs));
        let [below, above] = [&walls[weld.bodies[1 - hangs]], &walls[weld.bodies[hangs]]];
        let first = [starts[weld.bodies[1 - hangs]], starts[weld.bodies[hangs]]].map(|s| s.point);

        let mut points = BTreeSet::new();
        for f in &sides[hangs] {
            points.extend(f.points(above.middle));
        }
        let middle = Middle::new(below);
        let mut out = Vec::new();
        for p in points {
            let own = p + first[1];
            let is_taken = |set: &BTreeSet<u32>| set.contains(&own);
            if is_taken(&self.still) || is_taken(&self.tied) || is_taken(&self.carries) {
                continue;
            }
            let x = above.middle.points[p as usize] + above.normals[p as usize] * above.aside(p);
            let Some(of) = middle.under(x, above.reach_at(p), weld.gap) else {
                continue;
            };
            let of = of.map(|(p, by)| (p + first[0], by));
            self.tied.insert(own);
            self.carries.extend(of.map(|o| o.0));
            out.push(Link::Follow {
                place: Place::Point(own),
                of: of.to_vec(),
            });
        }
        Ok(out)
    }
}

/// The middle of the walls of a body, to find what lies under a point.
struct Middle<'a> {
    walls: &'a Faces<'a>,
    index: Bvh,
    /// The shell element of each triangle.
    cells: Vec<usize>,
    thickest: f64,
}

impl<'a> Middle<'a> {
    fn new(walls: &'a Faces<'a>) -> Middle<'a> {
        let own = walls.middle;
        let boxes: Vec<(DVec3, DVec3)> = (0..own.triangles.len())
            .map(|n| {
                let [a, b, c] = corners(own, n);
                (a.min(b).min(c), a.max(b).max(c))
            })
            .collect();
        let mut cells = vec![0; own.triangles.len()];
        for (n, cell) in own.cells.iter().enumerate() {
            cell.triangles().for_each(|t| cells[t] = n);
        }
        let all = (0..own.cells.len()).map(|n| walls.reach(n) + 2.0 * walls.offsets[n].abs());
        Middle {
            walls,
            index: Bvh::new(&boxes),
            thickest: all.fold(0.0, f64::max),
            cells,
        }
    }

    /// The points of the triangle whose wall touches one of `thickness` with its
    /// middle at `x`, or is no further away than `gap`, with their shares.
    fn under(&self, x: DVec3, thickness: f64, gap: f64) -> Option<[(u32, f64); 3]> {
        let own = self.walls.middle;
        let far = DVec3::splat(thickness + self.thickest + gap);
        let mut best: Option<(f64, usize, [f64; 3])> = None;
        for n in self.index.overlapping(x - far, x + far) {
            let cell = self.cells[n];
            let c = corners(own, n);
            let shares = nearest(x, c);
            let foot: DVec3 = (0..3).map(|k| c[k] * shares[k]).sum();
            let foot = foot + self.walls.up(cell) * self.walls.offsets[cell];
            let away = foot.distance(x);
            let reach = APART * (thickness + self.walls.reach(cell)) + gap;
            if away <= reach && best.is_none_or(|b| away < b.0) {
                best = Some((away, n, shares));
            }
        }
        let (_, n, shares) = best?;
        let t = own.triangles[n];
        Some([0, 1, 2].map(|k| (t[k], shares[k])))
    }
}

fn corners(own: &Midsurface, triangle: usize) -> [DVec3; 3] {
    own.triangles[triangle].map(|p| own.points[p as usize])
}
