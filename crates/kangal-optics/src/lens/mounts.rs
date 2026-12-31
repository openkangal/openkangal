// SPDX-License-Identifier: AGPL-3.0-or-later
//! What stands beside the lenses and cuts light off: tubes, holders, hoods,
//! spacers, the back of a mirror.
//!
//! A bore that is round about the axis becomes [`Ring`]s. The distance of a
//! ray from the axis, squared, is a parabola that opens upwards, so within a
//! tube a ray is farthest from the axis at one of the ends. Any other body
//! is met by its triangles.

use crate::lamp::Tree;
use crate::surface::Ray;
use glam::{DVec2, DVec3};
use std::f64::consts::TAU;

/// A place on the axis where a body is open only so far from it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ring {
    pub place: f64,
    /// Half its opening, mm.
    pub open: f64,
    /// The number of its body, for [`super::Lost::Mount`].
    pub of: usize,
}

/// A body light does not go through, in the frame of the lens.
#[derive(Clone, Debug)]
pub struct Walls {
    pub number: usize,
    /// Does the axis go through it? Then it has no bore there.
    pub crossed: bool,
    /// Without those of the faces that are surfaces of the lens.
    pub triangles: Vec<[DVec3; 3]>,
}

/// Everything beside the lenses.
#[derive(Clone, Debug)]
pub struct Mounts {
    /// By rising place.
    rings: Vec<Ring>,
    walls: Vec<[DVec3; 3]>,
    /// The body of each triangle.
    of: Vec<usize>,
    tree: Tree,
    /// Nothing counts before the object and behind the picture.
    front: f64,
    back: f64,
}

impl Default for Mounts {
    fn default() -> Self {
        Mounts::new(&[], f64::NEG_INFINITY, f64::INFINITY)
    }
}

impl PartialEq for Mounts {
    fn eq(&self, other: &Mounts) -> bool {
        self.rings == other.rings
            && self.walls == other.walls
            && self.of == other.of
            && [self.front, self.back] == [other.front, other.back]
    }
}

/// Half planes about the axis a bore is looked at in.
const SIDES: usize = 72;
/// A bore is round when its radius differs by no more than this part.
const ROUND: f64 = 0.02;
/// mm between two looks at a bore, and how many there are at most.
const STEP: f64 = 0.2;
const MOST: usize = 2000;
/// Beside an edge of the bore, mm: there the radius jumps.
const BESIDE: f64 = 1e-4;
/// Rings of an even tube stay no farther from each other than this, mm.
const APART: f64 = 1.0;
/// A ray that comes from far away is looked at from here on, mm.
const FAR: f64 = 1e6;
/// Rays leave a face, or touch a wall, only this exactly, mm.
const TOUCH: f64 = 1e-6;

impl Mounts {
    /// `front`: where the object stands, `back`: where the picture is looked
    /// at; endless where there is none.
    pub fn new(bodies: &[Walls], front: f64, back: f64) -> Mounts {
        let mut rings = Vec::new();
        let (mut walls, mut of) = (Vec::new(), Vec::new());
        for b in bodies {
            let round = match b.crossed {
                true => None,
                false => bore(&b.triangles),
            };
            match round {
                Some(own) => rings.extend(own.into_iter().map(|[place, open]| Ring {
                    place,
                    open,
                    of: b.number,
                })),
                None => {
                    walls.extend_from_slice(&b.triangles);
                    of.extend(std::iter::repeat_n(b.number, b.triangles.len()));
                }
            }
        }
        let tree = Tree::new(&walls);
        Mounts {
            walls,
            of,
            tree,
            ..Mounts::of_rings(rings, front, back)
        }
    }

    pub fn of_rings(mut rings: Vec<Ring>, front: f64, back: f64) -> Mounts {
        rings.sort_by(|a, b| a.place.total_cmp(&b.place));
        Mounts {
            rings,
            walls: Vec::new(),
            of: Vec::new(),
            tree: Tree::default(),
            front,
            back,
        }
    }

    pub fn is_empty(&self) -> bool {
        self.rings.is_empty() && self.walls.is_empty()
    }

    /// Are there bodies whose bore is not round, met by their triangles?
    pub fn has_walls(&self) -> bool {
        !self.walls.is_empty()
    }

    /// How far back along `ray`, which goes to the first surface, light comes
    /// from.
    pub(super) fn start(&self, ray: &Ray) -> f64 {
        way(ray, self.front).clamp(-FAR, 0.0)
    }

    /// How far on along `ray`, which left the last surface, light is looked
    /// at.
    pub(super) fn end(&self, ray: &Ray) -> f64 {
        way(ray, self.back).clamp(0.0, FAR)
    }

    /// The body that stands in the way of `ray` between two distances.
    pub(super) fn cuts(&self, ray: &Ray, [from, to]: [f64; 2]) -> Option<usize> {
        if self.is_empty() || to <= from {
            return None;
        }
        let ends = [from, to].map(|s| ray.to(s).z);
        let (low, high) = (ends[0].min(ends[1]), ends[0].max(ends[1]));
        let first = self.rings.partition_point(|r| r.place < low);
        let near = self.rings[first..].iter().take_while(|r| r.place <= high);
        for r in near {
            let p = ray.to((r.place - ray.at.z) / ray.along.z);
            if p.x.hypot(p.y) > r.open + TOUCH {
                return Some(r.of);
            }
        }
        if self.walls.is_empty() {
            return None;
        }
        let span = [from + TOUCH, to - TOUCH];
        let hit = self.tree.first(&self.walls, ray, span, &|_| true)?;
        Some(self.of[hit.triangle])
    }
}

/// How far along `ray` the plane at `z` is.
fn way(ray: &Ray, z: f64) -> f64 {
    let far = (z - ray.at.z) / ray.along.z;
    if far.is_nan() {
        0.0
    } else {
        far
    }
}

/// The bore of a body along the axis, `(place, radius)`, when it goes all
/// round everywhere and is round.
fn bore(triangles: &[[DVec3; 3]]) -> Option<Vec<[f64; 2]>> {
    let places = places(triangles)?;
    // For each place and side the nearest wall, and the farther end of the
    // piece of wall met there: corners of triangles lie on a round face, the
    // chords between them within it.
    let mut found = vec![[[f64::INFINITY, 0.0]; SIDES]; places.len()];
    let side = |k: usize| {
        let (sin, cos) = (TAU * (k as f64 + 0.5) / SIDES as f64).sin_cos();
        DVec2::new(cos, sin)
    };
    let sides: Vec<DVec2> = (0..SIDES).map(side).collect();
    for t in triangles {
        let low = t.iter().map(|p| p.z).fold(f64::INFINITY, f64::min);
        let high = t.iter().map(|p| p.z).fold(f64::NEG_INFINITY, f64::max);
        let first = places.partition_point(|z| *z < low);
        for (z, own) in places[first..].iter().zip(&mut found[first..]) {
            if *z > high {
                break;
            }
            let Some([p, q]) = cut(t, *z) else { continue };
            for (u, nearest) in sides.iter().zip(own.iter_mut()) {
                let (a, b) = (u.perp_dot(p), u.perp_dot(q));
                if a * b > 0.0 || a == b {
                    continue;
                }
                let r = u.dot(p + (q - p) * (a / (a - b)));
                if r > 0.0 && r < nearest[0] {
                    *nearest = [r, p.length().max(q.length())];
                }
            }
        }
    }
    let mut out: Vec<[f64; 2]> = Vec::new();
    for (z, own) in places.iter().zip(&found) {
        let least = own.iter().map(|r| r[0]).fold(f64::INFINITY, f64::min);
        let most = own.iter().map(|r| r[0]).fold(f64::NEG_INFINITY, f64::max);
        if least.is_infinite() {
            // The body has a gap here all round.
            continue;
        }
        if most.is_infinite() || most - least > ROUND * most {
            return None;
        }
        let corner = own.iter().map(|r| r[1]).fold(f64::NEG_INFINITY, f64::max);
        out.push([*z, corner.min(most * (1.0 + ROUND))]);
    }
    if out.is_empty() {
        return None;
    }
    Some(thinned(out))
}

/// Where a bore is looked at: in even steps, and at both sides of every flat
/// face square to the axis.
fn places(triangles: &[[DVec3; 3]]) -> Option<Vec<f64>> {
    let all = || triangles.iter().flatten().map(|p| p.z);
    let low = all().fold(f64::INFINITY, f64::min);
    let high = all().fold(f64::NEG_INFINITY, f64::max);
    if !(high - low).is_finite() || high <= low {
        return None;
    }
    let count = (((high - low) / STEP).ceil() as usize).clamp(4, MOST);
    let step = (high - low) / count as f64;
    // Beside the middle of a step: a place on a corner cuts nothing.
    let mut out: Vec<f64> = (0..count)
        .map(|k| low + (k as f64 + 0.4871) * step)
        .collect();
    for [a, b, c] in triangles {
        if (a.z - b.z).abs() < TOUCH && (a.z - c.z).abs() < TOUCH {
            out.extend([a.z - BESIDE, a.z + BESIDE]);
        }
    }
    out.retain(|z| *z > low && *z < high);
    out.sort_by(f64::total_cmp);
    out.dedup_by(|a, b| (*a - *b).abs() < 0.5 * BESIDE);
    Some(out)
}

/// The piece of the plane at `z` within a triangle.
fn cut(t: &[DVec3; 3], z: f64) -> Option<[DVec2; 2]> {
    let mut out = [DVec2::ZERO; 2];
    let mut count = 0;
    for k in 0..3 {
        let (a, b) = (t[k], t[(k + 1) % 3]);
        if (a.z < z) != (b.z < z) && count < 2 {
            let p = a + (b - a) * ((z - a.z) / (b.z - a.z));
            out[count] = p.truncate();
            count += 1;
        }
    }
    (count == 2).then_some(out)
}

/// Without the places between two others that are as narrow, but never a long
/// way without any.
fn thinned(all: Vec<[f64; 2]>) -> Vec<[f64; 2]> {
    let mut out: Vec<[f64; 2]> = Vec::new();
    for (k, own) in all.iter().enumerate() {
        let before = out.last().is_some_and(|b| {
            let near = own[0] - b[0] < APART;
            near && b[1] <= own[1]
        });
        let behind = all.get(k + 1).is_some_and(|n| n[1] <= own[1]);
        if !(before && behind) {
            out.push(*own);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A tube of `count` flat sides about the axis from 0 to `long`.
    fn tube(count: usize, [inner, outer]: [f64; 2], long: f64) -> Vec<[DVec3; 3]> {
        let at = |r: f64, k: usize, z: f64| {
            let (s, c) = (TAU * k as f64 / count as f64).sin_cos();
            DVec3::new(r * c, r * s, z)
        };
        let mut out = Vec::new();
        for k in 0..count {
            let corner = [
                [inner, 0.0],
                [outer, 0.0],
                [outer, long],
                [inner, long],
                [inner, 0.0],
            ];
            for pair in corner.windows(2) {
                let [[r1, z1], [r2, z2]] = [pair[0], pair[1]];
                let (a, b) = (at(r1, k, z1), at(r1, k + 1, z1));
                let (c, d) = (at(r2, k + 1, z2), at(r2, k, z2));
                out.push([a, b, c]);
                out.push([a, c, d]);
            }
        }
        out
    }

    fn of(triangles: Vec<[DVec3; 3]>) -> Mounts {
        let walls = Walls {
            number: 7,
            crossed: false,
            triangles,
        };
        Mounts::new(&[walls], f64::NEG_INFINITY, f64::INFINITY)
    }

    fn slanted(up: f64) -> Ray {
        Ray::new(DVec3::new(0.0, 0.0, -10.0), DVec3::new(0.0, up, 1.0))
    }

    #[test]
    fn a_tube_is_rings_and_cuts_at_its_far_end() {
        let m = of(tube(64, [5.0, 6.0], 20.0));
        assert!(!m.has_walls() && !m.is_empty());
        assert!(m.rings.iter().all(|r| (r.open - 5.0).abs() < 1e-9));
        // At z = 20 the ray is 30·up from the axis.
        assert_eq!(m.cuts(&slanted(4.9 / 30.0), [0.0, 100.0]), None);
        assert_eq!(m.cuts(&slanted(5.1 / 30.0), [0.0, 100.0]), Some(7));
        // Its way ends before the tube gets too narrow.
        assert_eq!(m.cuts(&slanted(5.1 / 30.0), [0.0, 20.0]), None);
    }

    #[test]
    fn a_square_bore_is_met_by_its_walls() {
        let m = of(tube(4, [5.0, 6.0], 20.0));
        assert!(m.has_walls());
        // The corners stand on x and y, the sides 5/√2 from the axis.
        assert_eq!(m.cuts(&slanted(4.9 / 30.0), [0.0, 100.0]), None);
        let to_side = DVec3::new(1.0, 1.0, 0.0).normalize() * (4.0 / 30.0) + DVec3::Z;
        let ray = Ray::new(DVec3::new(0.0, 0.0, -10.0), to_side);
        assert_eq!(m.cuts(&ray, [0.0, 100.0]), Some(7));
    }
}
