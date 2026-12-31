// SPDX-License-Identifier: AGPL-3.0-or-later
//! Places inside a vessel: what a hopper is filled with, or a tank. Inside is
//! what lies between the faces of the vessel to all four sides and not in the
//! material of a part. Lines through the vessel are followed for that, and
//! the times they pass a face counted.

use crate::room::Room;
use crate::walls::{Wall, WallGrid};
use glam::DVec3;

/// What is to be filled.
#[derive(Clone, Copy, Debug)]
pub struct Hollow<'a> {
    pub walls: &'a [Wall],
    /// By wall and triangle: does it belong to the inner side of the vessel?
    pub inner: &'a [Vec<bool>],
    /// Of length 1.
    pub up: DVec3,
    /// How high, from the lowest place of the inner side, m; `None`: up to its
    /// highest place.
    pub level: Option<f64>,
    /// How far the places are apart.
    pub spacing: f64,
    /// How far they stay away from every wall.
    pub clear: f64,
}

/// Where a line passes a triangle.
#[derive(Clone, Copy)]
struct Pass {
    at: f64,
    wall: u16,
    inner: bool,
}

/// The lines along one axis through a lattice, by their places across it.
struct Lines {
    counts: [usize; 2],
    passes: Vec<Vec<Pass>>,
}

/// The places of a lattice along the axes `axes` from `lo` on.
struct Lattice {
    axes: [DVec3; 3],
    lo: [f64; 3],
    counts: [usize; 3],
    spacing: f64,
}

/// A little off the middle, so that no line runs along the side of a triangle.
const OFF: [f64; 3] = [0.500_123_45, 0.500_234_51, 0.500_071_93];

impl Lattice {
    fn at(&self, axis: usize, i: usize) -> f64 {
        self.lo[axis] + (i as f64 + OFF[axis]) * self.spacing
    }

    /// The numbers of the places between `a` and `b` along `axis`.
    fn between(&self, axis: usize, a: f64, b: f64) -> std::ops::Range<usize> {
        let number = |v: f64| {
            let i = ((v - self.lo[axis]) / self.spacing - OFF[axis]).ceil();
            (i.max(0.0) as usize).min(self.counts[axis])
        };
        number(a)..number(b)
    }

    /// Where the lines along `axis` pass the walls.
    fn lines(&self, axis: usize, h: &Hollow) -> Lines {
        let (a, b) = ((axis + 1) % 3, (axis + 2) % 3);
        let mut out = Lines {
            counts: [self.counts[a], self.counts[b]],
            passes: vec![Vec::new(); self.counts[a] * self.counts[b]],
        };
        for (w, wall) in h.walls.iter().enumerate() {
            for t in 0..wall.triangles.len() {
                let own = wall.corners(t);
                let c = own.map(|p| [axis, a, b].map(|k| p.dot(self.axes[k])));
                let span = |k: usize| {
                    let all = c.map(|p| p[k]);
                    let lo = all.iter().copied().fold(f64::INFINITY, f64::min);
                    (lo, all.iter().copied().fold(f64::NEG_INFINITY, f64::max))
                };
                let ((a0, a1), (b0, b1)) = (span(1), span(2));
                let inner = h.inner.get(w).and_then(|i| i.get(t)) == Some(&true);
                for i in self.between(a, a0, a1) {
                    for j in self.between(b, b0, b1) {
                        if let Some(at) = passes(c, [self.at(a, i), self.at(b, j)]) {
                            out.passes[j * out.counts[0] + i].push(Pass {
                                at,
                                wall: w as u16,
                                inner,
                            });
                        }
                    }
                }
            }
        }
        out
    }
}

/// Where the line at `p` across the first axis passes the triangle.
fn passes(c: [[f64; 3]; 3], p: [f64; 2]) -> Option<f64> {
    let side =
        |m: [f64; 3], n: [f64; 3]| (n[1] - m[1]) * (p[1] - m[2]) - (n[2] - m[2]) * (p[0] - m[1]);
    let w = [side(c[1], c[2]), side(c[2], c[0]), side(c[0], c[1])];
    let inside = w.iter().all(|v| *v > 0.0) || w.iter().all(|v| *v < 0.0);
    let whole: f64 = w.iter().sum();
    inside.then(|| (0..3).map(|k| w[k] * c[k][0]).sum::<f64>() / whole)
}

impl Lines {
    /// Is `at` on line `i`, `j` between inner faces and in no part?
    fn is_hollow(&self, i: usize, j: usize, at: f64, walls: usize) -> bool {
        let own = &self.passes[j * self.counts[0] + i];
        let odd = |of: &dyn Fn(&Pass) -> bool| {
            let before = own.iter().filter(|p| of(p) && p.at < at).count();
            let behind = own.iter().filter(|p| of(p) && p.at >= at).count();
            before % 2 == 1 && behind % 2 == 1
        };
        odd(&|p| p.inner) && !(0..walls).any(|w| odd(&|p| usize::from(p.wall) == w))
    }
}

/// The places, the lowest first. Never more than `most` are looked for: then
/// there are none, and the caller has to say why.
pub fn hollow(h: &Hollow, most: usize) -> Option<Vec<DVec3>> {
    let up = h.up;
    let first = up.any_orthonormal_vector();
    let axes = [first, up.cross(first), up];
    let mut inner = Vec::new();
    for (wall, own) in h.walls.iter().zip(h.inner) {
        for (t, _) in own.iter().enumerate().filter(|(_, is)| **is) {
            inner.extend(
                wall.corners(t)
                    .map(|p| DVec3::from_array(axes.map(|a| p.dot(a)))),
            );
        }
    }
    if inner.is_empty() || h.spacing <= 0.0 {
        return Some(Vec::new());
    }
    let room = Room::around(inner);
    let mut size = room.size();
    if let Some(level) = h.level {
        size.z = size.z.min(level);
    }
    let counts = (size / h.spacing).ceil().max(DVec3::ONE);
    if counts.element_product() > most as f64 {
        return None;
    }
    let lattice = Lattice {
        axes,
        lo: room.lo.to_array(),
        counts: counts.to_array().map(|n| n as usize),
        spacing: h.spacing,
    };
    let along = [lattice.lines(0, h), lattice.lines(1, h)];
    let grids: Vec<WallGrid> = (h.walls.iter())
        .map(|w| WallGrid::new(w, h.clear.max(1e-3 * h.spacing)))
        .collect();
    let [nx, ny, nz] = lattice.counts;
    let mut out = Vec::new();
    for k in 0..nz {
        let z = lattice.at(2, k);
        if z > lattice.lo[2] + size.z {
            break;
        }
        for j in 0..ny {
            for i in 0..nx {
                let (x, y) = (lattice.at(0, i), lattice.at(1, j));
                let walls = h.walls.len();
                // Lines along the first axis go by the second and the third,
                // those along the second by the third and the first.
                let open = along[0].is_hollow(j, k, x, walls) && along[1].is_hollow(k, i, y, walls);
                let p = axes[0] * x + axes[1] * y + axes[2] * z;
                let near = |g: &WallGrid| g.nearest(p).is_some_and(|n| n.1 < h.clear);
                if open && !grids.iter().any(near) {
                    out.push(p);
                }
            }
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The six sides of a box, outwards.
    fn sides(lo: DVec3, hi: DVec3) -> (Vec<DVec3>, Vec<[u32; 3]>) {
        let corner = |i: usize| {
            let pick = |k: usize| if i >> k & 1 == 1 { hi[k] } else { lo[k] };
            DVec3::new(pick(0), pick(1), pick(2))
        };
        let quads = [
            [0, 2, 3, 1],
            [4, 5, 7, 6],
            [0, 1, 5, 4],
            [2, 6, 7, 3],
            [0, 4, 6, 2],
            [1, 3, 7, 5],
        ];
        let halves = quads
            .iter()
            .flat_map(|q| [[q[0], q[1], q[2]], [q[0], q[2], q[3]]]);
        ((0..8).map(corner).collect(), halves.collect())
    }

    /// A thick trough, open at the top, with a post in it.
    #[test]
    fn a_vessel_is_filled_beside_what_stands_in_it() {
        let (mut points, outer) = sides(DVec3::ZERO, DVec3::new(1.2, 1.2, 1.1));
        let (within, all) = sides(DVec3::splat(0.1), DVec3::new(1.1, 1.1, 1.1));
        let first = points.len() as u32;
        points.extend(within);
        // Without the lid of either: the rim between them is of no matter.
        let mut triangles: Vec<[u32; 3]> = [&outer[..2], &outer[4..]].concat();
        let walls_of_outer = triangles.len();
        triangles.extend(
            [&all[..2], &all[4..]]
                .concat()
                .iter()
                .map(|t| t.map(|n| n + first)),
        );
        let mut inner = vec![false; walls_of_outer];
        inner.resize(triangles.len(), true);
        let vessel = Wall {
            points,
            triangles,
            ..Wall::default()
        };
        let (points, triangles) = sides(DVec3::new(0.4, 0.4, 0.05), DVec3::new(0.8, 0.8, 2.0));
        let post = Wall {
            points,
            triangles,
            ..Wall::default()
        };
        let walls = [vessel, post];
        let inner = [inner, vec![false; 12]];
        let h = Hollow {
            walls: &walls,
            inner: &inner,
            up: DVec3::Z,
            level: Some(0.5),
            spacing: 0.02,
            clear: 0.0,
        };
        let all = hollow(&h, 1_000_000).unwrap();
        let volume = all.len() as f64 * 0.02f64.powi(3);
        assert!(
            (volume / (0.5 * (1.0 - 0.16)) - 1.0).abs() < 0.03,
            "{volume}"
        );
        for p in &all {
            assert!(p.cmpgt(DVec3::splat(0.1)).all() && p.z < 0.6);
            let in_post = (p.x - 0.6).abs() < 0.2 && (p.y - 0.6).abs() < 0.2;
            assert!(!in_post && p.x < 1.1 && p.y < 1.1);
        }
        assert!(all.windows(2).all(|w| w[0].z <= w[1].z));
        let kept_away = hollow(&Hollow { clear: 0.05, ..h }, 1_000_000).unwrap();
        assert!(kept_away
            .iter()
            .all(|p| p.z >= 0.15 - 1e-9 && p.x >= 0.15 - 1e-9));
        assert!(hollow(&h, 100).is_none(), "too many are told, not made");
    }
}
