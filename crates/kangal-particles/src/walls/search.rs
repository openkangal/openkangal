// SPDX-License-Identifier: AGPL-3.0-or-later
//! Where a ball touches a wall: a grid of cubes with the triangles that reach
//! into each, and which of several touched triangles count.

use super::nearest::{foot, nearest};
use super::Wall;
use crate::room::Room;
use glam::DVec3;

/// So many cubes at most.
const MOST: f64 = 2e6;
/// Two places on one wall are one when their normals are so close, as a
/// cosine: for a ball 10°, for a liquid, which feels a wall from afar, 30°.
pub(crate) const BALL: f64 = 0.985;
pub(crate) const LIQUID: f64 = 0.866;

/// The triangles of a wall as designed, by cubes.
#[derive(Clone, Debug)]
pub(crate) struct WallGrid {
    room: Room,
    size: f64,
    counts: [usize; 3],
    starts: Vec<u32>,
    items: Vec<u32>,
    pub(super) corners: Vec<[DVec3; 3]>,
}

/// A place where a ball touches a wall, as seen from the wall.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Touch {
    pub triangle: u32,
    pub foot: DVec3,
    /// From the wall to the middle of the ball.
    pub normal: DVec3,
    pub distance: f64,
    /// Does it lie on a side or a corner of the triangle?
    on_rim: bool,
}

impl WallGrid {
    /// For places up to `reach` away.
    pub fn new(wall: &Wall, reach: f64) -> WallGrid {
        let corners: Vec<_> = (0..wall.triangles.len()).map(|t| wall.corners(t)).collect();
        let room = Room::around(corners.iter().flatten().copied()).grown(reach);
        let mut out = WallGrid {
            room,
            size: reach.max(f64::MIN_POSITIVE),
            counts: [0; 3],
            starts: vec![0],
            items: Vec::new(),
            corners,
        };
        if out.corners.is_empty() {
            return out;
        }
        let cubes = |size: f64| (room.size() / size).floor() + 1.0;
        while cubes(out.size).element_product() > MOST {
            out.size *= 1.26;
        }
        out.counts = cubes(out.size).to_array().map(|n| n as usize);
        let mut entries: Vec<(u32, u32)> = Vec::new();
        for t in 0..out.corners.len() {
            out.cubes_of(t, reach, &mut entries);
        }
        entries.sort_unstable();
        out.starts = vec![0; out.counts.iter().product::<usize>() + 1];
        for (c, _) in &entries {
            out.starts[*c as usize + 1] += 1;
        }
        for c in 1..out.starts.len() {
            out.starts[c] += out.starts[c - 1];
        }
        out.items = entries.into_iter().map(|e| e.1).collect();
        out
    }

    /// The cubes with a place within `reach` of triangle `t`.
    fn cubes_of(&self, t: usize, reach: f64, out: &mut Vec<(u32, u32)>) {
        let corners = self.corners[t];
        let own = Room::around(corners).grown(reach);
        let (a, b) = (self.cube(own.lo), self.cube(own.hi));
        // Half the diagonal of a cube more, as only its middle is looked at.
        let far = reach + 0.5 * 3f64.sqrt() * self.size;
        for z in a[2]..=b[2] {
            for y in a[1]..=b[1] {
                for x in a[0]..=b[0] {
                    let at = DVec3::new(x as f64, y as f64, z as f64) + 0.5;
                    let middle = self.room.lo + self.size * at;
                    if foot(middle, corners).distance_squared(middle) <= far * far {
                        out.push((self.number([x, y, z]) as u32, t as u32));
                    }
                }
            }
        }
    }

    fn cube(&self, p: DVec3) -> [usize; 3] {
        let at = ((p - self.room.lo) / self.size).to_array();
        [0, 1, 2].map(|k| (at[k] as usize).min(self.counts[k] - 1))
    }

    fn number(&self, [x, y, z]: [usize; 3]) -> usize {
        (z * self.counts[1] + y) * self.counts[0] + x
    }

    /// The triangles that may be within reach of `p`, rising.
    pub(super) fn at(&self, p: DVec3) -> &[u32] {
        if self.corners.is_empty() || !self.room.has(p) {
            return &[];
        }
        let c = self.number(self.cube(p));
        &self.items[self.starts[c] as usize..self.starts[c + 1] as usize]
    }

    /// The triangles that may be within reach of `p`, with their numbers.
    pub fn around(&self, p: DVec3) -> impl Iterator<Item = (u32, [DVec3; 3])> + '_ {
        self.at(p).iter().map(|t| (*t, self.corners[*t as usize]))
    }

    /// The places where a ball of `radius` at `p` touches, the nearest first;
    /// `out` is emptied before. Only places nearer than all beside them count,
    /// and only one of those with normals closer than `alike` (a cosine): a
    /// ball on a flat or round side drawn with many triangles stands on one of
    /// them, while one in a corner stands on both sides.
    pub fn touches(&self, p: DVec3, radius: f64, alike: f64, out: &mut Vec<Touch>) {
        out.clear();
        for &t in self.at(p) {
            let corners = self.corners[t as usize];
            let weights = nearest(p, corners);
            let foot = corners[0] * weights[0] + corners[1] * weights[1] + corners[2] * weights[2];
            let away = p - foot;
            let distance = away.length();
            if distance >= radius {
                continue;
            }
            let normal = match distance > 1e-9 * radius {
                true => away / distance,
                false => (corners[1] - corners[0])
                    .cross(corners[2] - corners[0])
                    .normalize_or_zero(),
            };
            out.push(Touch {
                triangle: t,
                foot,
                normal,
                distance,
                on_rim: weights.iter().any(|w| *w <= 1e-9),
            });
        }
        if out.len() < 2 {
            return;
        }
        out.sort_by(|a, b| {
            let near = a.distance.total_cmp(&b.distance);
            near.then(a.triangle.cmp(&b.triangle))
        });
        let mut places: Vec<Touch> = Vec::new();
        for (i, own) in out.iter().enumerate() {
            if places.iter().any(|k| own.normal.dot(k.normal) > alike) {
                continue;
            }
            // On a rim another triangle shares, which goes on to nearer places.
            let goes_on = |k: &Touch| {
                let on = foot(own.foot, self.corners[k.triangle as usize]);
                on.distance(own.foot) < 1e-6 * radius
            };
            if !(own.on_rim && out[..i].iter().any(goes_on)) {
                places.push(*own);
            }
        }
        *out = places;
    }

    /// The nearest triangle to `p` and how far it is, when it is within reach.
    pub fn nearest(&self, p: DVec3) -> Option<(u32, f64)> {
        let far = |t: &u32| (*t, foot(p, self.corners[*t as usize]).distance(p));
        self.at(p)
            .iter()
            .map(far)
            .min_by(|a, b| a.1.total_cmp(&b.1).then(a.0.cmp(&b.0)))
    }
}

#[cfg(test)]
mod tests {
    use super::super::plate;
    use super::*;
    use crate::walls::refined;

    fn touches(wall: &Wall, p: DVec3, radius: f64) -> Vec<Touch> {
        let mut out = Vec::new();
        WallGrid::new(wall, radius).touches(p, radius, BALL, &mut out);
        out
    }

    #[test]
    fn a_ball_on_many_flat_triangles_stands_on_one() {
        let mut wall = plate(1.0, 0.0);
        (wall.points, wall.triangles, _) = refined(&wall.points, &wall.triangles, 0.07, 100_000);
        for at in [(0.0, 0.0), (0.31, -0.2), (0.777, 0.5)] {
            let own = touches(&wall, DVec3::new(at.0, at.1, 0.095), 0.1);
            assert_eq!(own.len(), 1);
            assert!((own[0].distance - 0.095).abs() < 1e-12);
            assert!(own[0].normal.distance(DVec3::Z) < 1e-9);
        }
        // Beside the rim it touches the rim, and from below the lower side.
        let beside = touches(&wall, DVec3::new(1.05, 0.0, 0.05), 0.1);
        assert_eq!(beside.len(), 1);
        assert!(beside[0].normal.x > 0.7);
        let below = touches(&wall, DVec3::new(0.2, 0.0, -0.09), 0.1);
        assert!(below[0].normal.z < -0.999);
        assert!(touches(&wall, DVec3::new(0.0, 0.0, 0.2), 0.1).is_empty());
    }

    /// In a round tube drawn with flat pieces there is one wall, not one for
    /// each piece within reach.
    #[test]
    fn a_round_side_is_one_wall_from_afar() {
        const N: u32 = 64;
        let mut tube = Wall::default();
        for z in [-1.0, 1.0] {
            tube.points.extend((0..N).map(|i| {
                let (sin, cos) = (std::f64::consts::TAU * f64::from(i) / f64::from(N)).sin_cos();
                DVec3::new(cos, sin, z)
            }));
        }
        for i in 0..N {
            let j = (i + 1) % N;
            tube.triangles.extend([[i, j, j + N], [i, j + N, i + N]]);
        }
        let grid = WallGrid::new(&tube, 0.4);
        let mut out = Vec::new();
        for i in 0..50 {
            let (sin, cos) = (f64::from(i) * 0.137).sin_cos();
            let p = DVec3::new(cos, sin, 0.1) * 0.8;
            grid.touches(p, 0.4, LIQUID, &mut out);
            assert_eq!(out.len(), 1, "{out:?}");
            let inwards = -DVec3::new(cos, sin, 0.0);
            assert!(out[0].normal.dot(inwards) > 0.995);
        }
    }

    #[test]
    fn a_ball_in_a_corner_stands_on_all_sides() {
        let mut wall = plate(1.0, 0.0);
        // A side at x = -1 and one at y = -1.
        let first = wall.points.len() as u32;
        wall.points.extend([
            DVec3::new(-1.0, -1.0, 0.0),
            DVec3::new(-1.0, 1.0, 0.0),
            DVec3::new(-1.0, 1.0, 2.0),
            DVec3::new(-1.0, -1.0, 2.0),
            DVec3::new(1.0, -1.0, 0.0),
            DVec3::new(1.0, -1.0, 2.0),
        ]);
        for t in [[0, 1, 2], [0, 2, 3], [0, 4, 5], [0, 5, 3]] {
            wall.triangles.push(t.map(|n: u32| n + first));
        }
        let own = touches(&wall, DVec3::new(-0.905, -0.91, 0.095), 0.1);
        assert_eq!(own.len(), 3);
        let sum: DVec3 = own.iter().map(|t| t.normal).sum();
        assert!(sum.distance(DVec3::ONE) < 1e-9);
    }
}
