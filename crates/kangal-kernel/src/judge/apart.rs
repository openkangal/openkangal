// SPDX-License-Identifier: AGPL-3.0-or-later
//! How far a skin lies from another one, square to the other one and with the
//! side as sign. The largest distance is closed in on: the distance to a skin
//! changes no faster than the way on the first one, so cells that cannot hold
//! the largest value are thrown away and the others cut in four.

use super::{face_of, Place};
use crate::brep::{EdgeId, Face, Solid};
use crate::geom::Tri;
use crate::gsd_ops::analysis::curvatures;
use crate::solid_distance::{Feature, SolidDistance, SolidDistanceError};
use glam::{DMat3, DVec3};
use std::cmp::Ordering;
use std::collections::BinaryHeap;

/// The distance at a place of the first skin.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Apart {
    pub at: DVec3,
    /// The nearest place of the other skin.
    pub foot: DVec3,
    /// mm; above 0 on the side the other skin's normal points to.
    pub signed: f64,
    /// The sine of the angle between both normals.
    lean: f64,
}

/// What was found over a whole skin.
#[derive(Clone, Debug, Default)]
pub struct Distances {
    /// For every display triangle the values at its corners; `None` past the
    /// other skin's edge or out of reach.
    pub corners: Vec<[Option<f64>; 3]>,
    pub least: Option<Apart>,
    pub most: Option<Apart>,
    /// The largest one, whichever side; nowhere is it more than `bound`.
    pub largest: Option<Apart>,
    pub bound: f64,
    /// The share of the area without a value.
    pub beyond: f64,
}

/// The other skin, ready to be asked.
pub struct Other<'a> {
    solid: &'a Solid,
    index: SolidDistance,
    /// The faces at each edge.
    beside: Vec<Vec<usize>>,
    /// Farther ones do not count, mm.
    reach: f64,
}

/// Cells looked at, at the most.
const BUDGET: usize = 8_000;
/// The largest value is found within this share of it, and this much, mm.
const CLOSE: f64 = 0.0025;
const LEAST: f64 = 1e-6;
/// How far measured bends are trusted: they may be larger between the places.
const TRUST: f64 = 1.5;

impl<'a> Other<'a> {
    pub fn new(solid: &'a Solid, reach: f64) -> Result<Other<'a>, SolidDistanceError> {
        let mut beside = vec![Vec::new(); solid.edges.len()];
        for (f, face) in solid.faces.iter().enumerate() {
            for ce in face.loops.iter().flatten() {
                beside[ce.edge].push(f);
            }
        }
        Ok(Other {
            solid,
            index: SolidDistance::of_body(solid)?,
            beside,
            reach,
        })
    }

    /// The distance of `p`, a place of a skin with the unit normal `normal`.
    pub fn from(&self, p: DVec3, normal: DVec3) -> Option<Apart> {
        let near = self.index.nearest(p);
        if near.distance > self.reach {
            return None;
        }
        let at_edge = |e: EdgeId| -> Option<(usize, bool)> {
            let faces = &self.beside[e];
            Some((*faces.first()?, faces.len() == 1))
        };
        let (face, free) = match near.feature {
            Feature::Face(f) => (f, false),
            Feature::Edge(e) => at_edge(e)?,
        };
        let face: &Face = &self.solid.faces[face];
        let n = face.normal(face.surface.project(near.point));
        let way = p - near.point;
        // Past the edge the way is not square to the skin.
        if free && way.cross(n).length() > 0.01 * way.length() + 1e-6 {
            return None;
        }
        let side = if way.dot(n) < 0.0 { -1.0 } else { 1.0 };
        Some(Apart {
            at: p,
            foot: near.point,
            signed: side * near.distance,
            lean: normal.cross(n).length().min(1.0),
        })
    }
}

/// The largest bend at the corners of the triangles.
fn bend(solid: &Solid, tris: &[Tri]) -> f64 {
    (tris.iter())
        .flat_map(|t| t.p.map(|p| (face_of(solid, t), p)))
        .filter_map(|(face, p)| {
            let uv = face.surface.project(p);
            let c = curvatures(&face.surface, uv, face.normal(uv))?;
            Some(c.min.abs().max(c.max.abs()))
        })
        .fold(0.0, f64::max)
}

/// How differently a skin bends at its place near `p` and the other skin, laid
/// parallel through that place: two balls about one middle not at all, however
/// strongly both bend. `None` at a sharp edge of the other one; a pole, where no
/// bend can be read, counts for nothing beside the places round it.
fn bend_apart(face: &Face, p: DVec3, other: &Other) -> Option<f64> {
    let place = Place::near(face, p);
    let near = other.index.nearest(place.at);
    let faces: Vec<&Face> = match near.feature {
        Feature::Face(f) => vec![&other.solid.faces[f]],
        Feature::Edge(e) => (other.beside[e].iter())
            .map(|f| &other.solid.faces[*f])
            .collect(),
    };
    let (its, rest) = faces.split_first()?;
    let normal = |f: &Face| f.normal(f.surface.project(near.point));
    let n = normal(its);
    if rest.iter().any(|f| normal(f).cross(n).length() > 1e-3) {
        return None;
    }
    // Both against the same side.
    let own = face.normal(place.uv);
    let own = if own.dot(n) < 0.0 { -own } else { own };
    let (Some(a), Some(b)) = (
        curvatures(&face.surface, place.uv, own),
        curvatures(&its.surface, its.surface.project(near.point), n),
    ) else {
        return Some(0.0);
    };
    let along = |d: DVec3, k: f64| DMat3::from_cols(d * d.x, d * d.y, d * d.z) * k;
    let far = (place.at - near.point).dot(n);
    let moved = |k: f64| k / (1.0 - far * k).max(0.5);
    let apart = along(a.min_dir, a.min) + along(a.max_dir, a.max)
        - along(b.min_dir, moved(b.min))
        - along(b.max_dir, moved(b.max));
    Some(
        apart
            .to_cols_array()
            .iter()
            .map(|v| v * v)
            .sum::<f64>()
            .sqrt(),
    )
}

/// A part of a face between three places.
struct Cell {
    upper: f64,
    face: usize,
    corners: [DVec3; 3],
}

impl PartialEq for Cell {
    fn eq(&self, other: &Cell) -> bool {
        self.cmp(other) == Ordering::Equal
    }
}
impl Eq for Cell {}
impl PartialOrd for Cell {
    fn partial_cmp(&self, other: &Cell) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}
impl Ord for Cell {
    fn cmp(&self, other: &Cell) -> Ordering {
        self.upper.total_cmp(&other.upper)
    }
}

/// The distances of `skin` (display triangles `tris`) from `other` (triangles
/// `others`). `search`: the largest one is closed in on, else it is that of the
/// corners.
pub fn distances(
    skin: &Solid,
    tris: &[Tri],
    other: &Other,
    others: &[Tri],
    search: bool,
) -> Distances {
    let mut found = Distances::default();
    let at = |face: usize, p: DVec3| {
        let face = &skin.faces[face];
        let place = Place::near(face, p);
        other.from(place.at, face.normal(place.uv))
    };
    let (mut area, mut without) = (0.0, 0.0);
    for tri in tris {
        let read = tri.p.map(|p| at(tri.face as usize, p));
        for a in read.iter().flatten() {
            found.take(*a);
        }
        let size = 0.5 * (tri.p[1] - tri.p[0]).cross(tri.p[2] - tri.p[0]).length();
        area += size;
        without += size * read.iter().filter(|r| r.is_none()).count() as f64 / 3.0;
        found.corners.push(read.map(|r| r.map(|a| a.signed)));
    }
    found.beyond = if area > 0.0 { without / area } else { 0.0 };
    let value = |f: &Distances| f.largest.map_or(0.0, |a| a.signed.abs());
    found.bound = value(&found);
    if !search || found.largest.is_none() {
        return found;
    }
    // The distance grows along the skin by the sine of the angle between the
    // normals, and that angle no faster than the two skins bend apart. Where
    // that cannot be read, no faster than both bend.
    let apart = || -> Option<f64> {
        let corners = tris.iter().flat_map(|t| t.p.map(|p| (t.face as usize, p)));
        let read = |(f, p): (usize, DVec3)| bend_apart(&skin.faces[f], p, other);
        corners
            .map(read)
            .try_fold(0.0, |most: f64, k| Some(most.max(k?)))
    };
    let both = || {
        let (own, its) = (bend(skin, tris), bend(other.solid, others));
        own + its / (1.0 - (value(&found) * its).min(0.5))
    };
    let turns = TRUST * apart().unwrap_or_else(both);
    let cell = |found: &mut Distances, face: usize, corners: [DVec3; 3]| -> Cell {
        let middle = (corners[0] + corners[1] + corners[2]) / 3.0;
        let place = Place::near(&skin.faces[face], middle);
        let r = (corners.iter())
            .map(|c| c.distance(place.at))
            .fold(0.0, f64::max);
        let near = other.index.nearest(place.at).distance;
        let read = at(face, place.at);
        if let Some(a) = read {
            found.take(a);
        }
        // Without a value here there may still be one beside.
        let lean = read.map_or(1.0, |a| a.lean);
        // A little more: the way over the skin is longer than the chord.
        let upper = near + 1.02 * r * (lean + turns * r).min(1.0);
        // Past the edge of the other skin all over: nothing to find.
        let past = read.is_none() && corners.iter().all(|c| at(face, *c).is_none());
        let upper = if past { 0.0 } else { upper };
        Cell {
            upper: upper.min(other.reach),
            face,
            corners,
        }
    };
    let mut heap: BinaryHeap<Cell> = BinaryHeap::new();
    for tri in tris {
        heap.push(cell(&mut found, tri.face as usize, tri.p));
    }
    let mut count = tris.len();
    while let Some(top) = heap.pop() {
        let best = value(&found);
        found.bound = top.upper.max(best);
        if top.upper <= best * (1.0 + CLOSE) + LEAST || count >= BUDGET.max(2 * tris.len()) {
            break;
        }
        let face = &skin.faces[top.face];
        let [a, b, c] = top.corners;
        let mid = |p: DVec3, q: DVec3| Place::near(face, 0.5 * (p + q)).at;
        let (ab, bc, ca) = (mid(a, b), mid(b, c), mid(c, a));
        for small in [[a, ab, ca], [ab, b, bc], [ca, bc, c], [ab, bc, ca]] {
            heap.push(cell(&mut found, top.face, small));
        }
        count += 4;
    }
    found
}

impl Distances {
    fn take(&mut self, a: Apart) {
        if self.least.is_none_or(|b| a.signed < b.signed) {
            self.least = Some(a);
        }
        if self.most.is_none_or(|b| a.signed > b.signed) {
            self.most = Some(a);
        }
        if self.largest.is_none_or(|b| a.signed.abs() > b.signed.abs()) {
            self.largest = Some(a);
        }
    }
}
