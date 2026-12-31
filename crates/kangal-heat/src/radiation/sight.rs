// SPDX-License-Identifier: AGPL-3.0-or-later
//! What plain triangles see of each other, for those who have no elements: the walls of a
//! flow, whose shine is computed beside it.

use super::facets::{gather, Patch};
use super::lambert::Triangle;
use super::mirrors::images;
use super::model::Mirror;
use super::rays::Obstacles;
use super::view::{make_whole, Scene};
use crate::vec3::{norm, sub};

/// The triangles that see each other.
pub struct Sighted<'a> {
    /// Each seen from outside the solid, so that its corners turn by the right hand about the
    /// way it looks.
    pub triangles: &'a [[[f64; 3]; 3]],
    /// Which face each belongs to, counted from 0 in the order they first come: no patch has
    /// parts of two, unless there are more faces than patches.
    pub faces: &'a [usize],
    /// All that stands in the way, these triangles too.
    pub things: Vec<[[f64; 3]; 3]>,
    pub mirrors: &'a [Mirror],
    /// Patches at most.
    pub most: usize,
    /// They close a room; else what they lack of a full view is open.
    pub closed: bool,
}

/// How much patches of the triangles see of each other.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Sight {
    /// The patch of each triangle; `u32::MAX`: it takes no part.
    pub patch: Vec<u32>,
    /// The area of each patch, as it was given.
    pub own: Vec<f64>,
    /// By rows: the area of each times the part of its view another fills.
    pub seen: Vec<f64>,
    /// The same for the open.
    pub outside: Vec<f64>,
    /// The mean part of the views the numbers missed, before they were made whole.
    pub missed: f64,
}

/// `areas` gives each patch its area, from the patch of each triangle and how many there are;
/// one of none takes no part. `None`: it was stopped.
pub fn sight(
    of: Sighted,
    areas: impl FnOnce(&[u32], usize) -> Vec<f64>,
    stopped: &dyn Fn() -> bool,
) -> Option<Sight> {
    let parts = gather(of.triangles, of.faces, of.most.max(1));
    let mut patch = vec![u32::MAX; of.triangles.len()];
    for (k, part) in parts.iter().enumerate() {
        part.iter().for_each(|t| patch[*t] = k as u32);
    }
    let all = areas(&patch, parts.len());
    let (mut own, mut patches) = (Vec::new(), Vec::new());
    for (part, area) in parts.iter().zip(&all) {
        let taken = Patch {
            triangles: part.iter().map(|t| of.triangles[*t]).collect(),
            area: *area,
        };
        let counts = *area > 0.0 && taken.flat_area() > 0.0;
        let number = if counts { own.len() as u32 } else { u32::MAX };
        part.iter().for_each(|t| patch[*t] = number);
        if counts {
            own.push(*area);
            patches.push(taken);
        }
    }
    let n = own.len();
    if n == 0 {
        return Some(Sight {
            patch,
            ..Sight::default()
        });
    }
    let (mut low, mut high) = ([f64::MAX; 3], [f64::MIN; 3]);
    for p in of.things.iter().chain(of.triangles).flatten() {
        for k in 0..3 {
            low[k] = low[k].min(p[k]);
            high[k] = high[k].max(p[k]);
        }
    }
    let middle = [0, 1, 2].map(|k| 0.5 * (low[k] + high[k]));
    let images = images(of.mirrors, middle, norm(sub(high, low)));
    let things = Obstacles::new(of.things);
    let mut seen = Scene::new(&patches, of.mirrors, images, things).areas(stopped)?;
    // Flat triangles are a little smaller than what they stand for.
    let grown: Vec<f64> = (patches.iter())
        .map(|p| (p.area / p.flat_area()).sqrt())
        .collect();
    for i in 0..n {
        for j in 0..n {
            seen[i * n + j] *= grown[i] * grown[j];
        }
    }
    let (missed, outside) = make_whole(&mut seen, &own, of.closed);
    Some(Sight {
        patch,
        own,
        seen,
        outside,
        missed: missed.mean,
    })
}

/// Triangles that may stand between two places.
pub struct Shadows(Obstacles);

impl Shadows {
    pub fn new(triangles: Vec<[[f64; 3]; 3]>) -> Shadows {
        let triangles: Vec<Triangle> = triangles;
        Shadows(Obstacles::new(triangles))
    }

    /// Does anything cross the line from `a` to `b`, its ends left out?
    pub fn between(&self, a: [f64; 3], b: [f64; 3]) -> bool {
        self.0.between(a, b)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A side of a cube of 10, seen from inside, in 2 n² triangles.
    fn side(axis: usize, high: bool, n: usize) -> Vec<Triangle> {
        let step = 10.0 / n as f64;
        let at = |i: usize, j: usize| {
            let mut p = [0.0; 3];
            p[axis] = if high { 10.0 } else { 0.0 };
            p[(axis + 1) % 3] = i as f64 * step;
            p[(axis + 2) % 3] = j as f64 * step;
            p
        };
        let mut out = Vec::new();
        for i in 0..n {
            for j in 0..n {
                let [a, b, c, d] = [at(i, j), at(i + 1, j), at(i + 1, j + 1), at(i, j + 1)];
                // By the right hand about the axis, which looks into the cube at the low side.
                out.extend(match high {
                    false => [[a, b, c], [a, c, d]],
                    true => [[a, c, b], [a, d, c]],
                });
            }
        }
        out
    }

    /// In a cube the opposite side fills 0.1998 of the view, each other one 0.2.
    #[test]
    fn the_sides_of_a_cube_see_each_other() {
        let (mut triangles, mut faces) = (Vec::new(), Vec::new());
        for f in 0..6 {
            let own = side(f / 2, f % 2 == 1, 4);
            faces.extend(vec![f; own.len()]);
            triangles.extend(own);
        }
        let of = Sighted {
            triangles: &triangles,
            faces: &faces,
            things: triangles.clone(),
            mirrors: &[],
            most: 6,
            closed: true,
        };
        let s = sight(of, |_, n| vec![100.0; n], &|| false).unwrap();
        assert_eq!(s.own.len(), 6);
        assert!(s.missed < 0.01, "{}", s.missed);
        assert!((s.seen[1] - 19.98).abs() < 0.1, "{}", s.seen[1]);
        assert!((s.seen[2] - 20.0).abs() < 0.1, "{}", s.seen[2]);
        assert_eq!(s.outside, vec![0.0; 6]);
    }

    /// One that has no area takes no part, and what it filled of the views is open.
    #[test]
    fn a_patch_without_area_is_open() {
        let mut triangles = side(0, false, 2);
        triangles.extend(side(0, true, 2));
        let faces: Vec<usize> = (0..16).map(|t| t / 8).collect();
        let of = Sighted {
            triangles: &triangles,
            faces: &faces,
            things: Vec::new(),
            mirrors: &[],
            most: 2,
            closed: false,
        };
        let s = sight(of, |_, _| vec![100.0, 0.0], &|| false).unwrap();
        assert_eq!((s.own.len(), s.patch[0], s.patch[8]), (1, 0, u32::MAX));
        assert!((s.outside[0] - 100.0).abs() < 1e-9, "{:?}", s.outside);
    }
}
