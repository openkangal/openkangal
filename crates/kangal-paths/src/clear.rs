// SPDX-License-Identifier: AGPL-3.0-or-later
//! Does the tool go into the part (docs/design/tool-paths.md, "Into the
//! part")? The tool is a cylinder, the part its triangles: at each move the
//! part of every triangle above the end of the tool must stay outside of it.

use crate::moves::{plain, seen_from_above, Move};
use glam::{DVec2, DVec3, Vec3Swizzles};

/// The triangles of the part, Z out of it.
#[derive(Clone, Debug, Default)]
pub struct Part {
    triangles: Vec<([DVec3; 3], [DVec3; 2])>,
}

/// A move that goes into the part.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hit {
    /// Its place in the list without cycles.
    pub at: usize,
    /// How far the side of the tool is in the part, mm.
    pub deep: f64,
    pub place: DVec2,
    /// It was a rapid move.
    pub fast: bool,
}

fn cross(a: DVec2, b: DVec2, c: DVec2, d: DVec2) -> bool {
    let side = |p: DVec2, q: DVec2, r: DVec2| (q - p).perp_dot(r - p);
    side(a, b, c) * side(a, b, d) < 0.0 && side(c, d, a) * side(c, d, b) < 0.0
}

fn to_segment(p: DVec2, a: DVec2, b: DVec2) -> f64 {
    let d = b - a;
    let t = ((p - a).dot(d) / d.length_squared().max(1e-300)).clamp(0.0, 1.0);
    p.distance(a + d * t)
}

/// The distance of two segments.
fn between(a: DVec2, b: DVec2, c: DVec2, d: DVec2) -> f64 {
    if cross(a, b, c, d) {
        return 0.0;
    }
    [
        to_segment(a, c, d),
        to_segment(b, c, d),
        to_segment(c, a, b),
        to_segment(d, a, b),
    ]
    .into_iter()
    .fold(f64::MAX, f64::min)
}

/// The corners of the part of a triangle that is above `z`.
fn above(t: &[DVec3; 3], z: f64) -> Vec<DVec2> {
    let mut out = Vec::with_capacity(4);
    for i in 0..3 {
        let (p, q) = (t[i], t[(i + 1) % 3]);
        if p.z > z {
            out.push(p.xy());
        }
        if (p.z > z) != (q.z > z) {
            out.push(p.lerp(q, (z - p.z) / (q.z - p.z)).xy());
        }
    }
    out
}

/// How far a convex shape is from the way `a` to `b`; 0 when they meet.
fn off(shape: &[DVec2], a: DVec2, b: DVec2) -> f64 {
    let n = shape.len();
    let mut least = f64::MAX;
    let mut inside = n > 2;
    let mut turn = 0.0f64;
    for i in 0..n {
        let (p, q) = (shape[i], shape[(i + 1) % n]);
        least = least.min(between(p, q, a, b));
        let side = (q - p).perp_dot(a - p);
        inside &= side * turn >= 0.0;
        if side != 0.0 {
            turn = side;
        }
    }
    // A wall seen from above is a line: nothing is in it.
    let area: f64 = (0..n)
        .map(|i| (shape[i] - shape[0]).perp_dot(shape[(i + 1) % n] - shape[0]))
        .sum();
    if inside && area.abs() > 1e-9 {
        return 0.0;
    }
    least
}

impl Part {
    pub fn new(triangles: impl IntoIterator<Item = [DVec3; 3]>) -> Part {
        let boxed = |t: [DVec3; 3]| (t, [t[0].min(t[1]).min(t[2]), t[0].max(t[1]).max(t[2])]);
        Part {
            triangles: triangles.into_iter().map(boxed).collect(),
        }
    }

    /// How deep a cylinder of `radius` standing with its lower end at `z` goes
    /// into the part on its way from `a` to `b`; 0: not at all. What is less than
    /// `within` below or beside its surface does not count.
    pub fn deep(&self, a: DVec2, b: DVec2, z: f64, radius: f64, within: f64) -> f64 {
        let (lo, hi) = (a.min(b) - radius, a.max(b) + radius);
        let z = z + within;
        let mut most = 0.0f64;
        for (t, [low, high]) in &self.triangles {
            let far = high.z <= z || high.xy().cmplt(lo).any() || low.xy().cmpgt(hi).any();
            if far {
                continue;
            }
            let deep = radius - off(&above(t, z), a, b);
            if deep > within {
                most = most.max(deep);
            }
        }
        most
    }

    /// May the tool go from `a` to `b` at the height `z`?
    pub fn is_free(&self, a: DVec2, b: DVec2, z: f64, radius: f64) -> bool {
        self.deep(a, b, z, radius, 0.0) == 0.0
    }

    /// The moves with which a tool of `radius` goes into the part. `end` is how
    /// much shorter the tool is at its whole width than at its tip.
    pub fn hits(&self, moves: &[Move], radius: f64, end: f64, within: f64) -> Vec<Hit> {
        let mut out = Vec::new();
        let mut at: Option<DVec3> = None;
        for (k, m) in plain(moves).iter().enumerate() {
            let was = at.unwrap_or_else(|| m.end(DVec3::ZERO));
            let to = m.end(was);
            if let Some(way) = seen_from_above(m, was) {
                let z = was.z.min(to.z) + end;
                let mut from = way.start();
                for p in way.chords(0.5 * within.max(1e-3)) {
                    let deep = self.deep(from, p, z, radius, within);
                    if deep > 0.0 {
                        out.push(Hit {
                            at: k,
                            deep,
                            place: (from + p) / 2.0,
                            fast: matches!(m, Move::Rapid(_)),
                        });
                        break;
                    }
                    from = p;
                }
                at = Some(to);
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mill::{beside, depths, outline, plunge, Feeds, Heights};
    use crate::piece::reversed;
    use crate::piece::tests::plate;

    /// A block 100 x 60 from z -10 to 0.
    fn block() -> Part {
        let c = |i: usize| {
            DVec3::new(
                if i & 1 == 0 { 0.0 } else { 100.0 },
                if i & 2 == 0 { 0.0 } else { 60.0 },
                if i & 4 == 0 { -10.0 } else { 0.0 },
            )
        };
        let faces = [
            [0, 1, 3, 2],
            [4, 5, 7, 6],
            [0, 1, 5, 4],
            [2, 3, 7, 6],
            [0, 2, 6, 4],
            [1, 3, 7, 5],
        ];
        let two = |f: [usize; 4]| [[f[0], f[1], f[2]], [f[0], f[2], f[3]]];
        Part::new(faces.into_iter().flat_map(two).map(|t| t.map(c)))
    }

    fn round_the_block(radius_told: f64) -> Vec<Move> {
        let ways = beside(&[reversed(&plate())], radius_told, 0.0).unwrap();
        let heights = Heights {
            travel: 20.0,
            start: 2.0,
        };
        let feeds = Feeds {
            cut: 300.0,
            down: 100.0,
        };
        let zs = depths(0.0, -11.0, 4.0);
        outline(&ways, &zs, 0.0, heights, feeds, true, &plunge(100.0))
    }

    #[test]
    fn a_way_round_the_part_keeps_out_of_it() {
        let part = block();
        assert!(part.hits(&round_the_block(5.0), 5.0, 0.0, 0.01).is_empty());
        // The way was worked out for a smaller cutter than the one that runs.
        let hits = part.hits(&round_the_block(4.5), 5.0, 0.0, 0.01);
        assert!(!hits.is_empty());
        assert!(hits.iter().all(|h| (h.deep - 0.5).abs() < 0.01));
    }

    #[test]
    fn a_rapid_move_through_the_part_is_found() {
        let part = block();
        let (a, b) = (DVec2::new(-20.0, 30.0), DVec2::new(120.0, 30.0));
        assert!(part.is_free(a, b, 0.1, 5.0) && !part.is_free(a, b, -1.0, 5.0));
        let moves = [Move::Rapid(a.extend(-1.0)), Move::Rapid(b.extend(-1.0))];
        let hits = part.hits(&moves, 5.0, 0.0, 0.01);
        assert!(hits.len() == 1 && hits[0].fast && (hits[0].deep - 5.0).abs() < 1e-9);
        // Standing on it is no hit, standing in it is one.
        assert!(part.is_free(DVec2::splat(30.0), DVec2::splat(30.0), 0.0, 5.0));
        assert!(!part.is_free(DVec2::splat(30.0), DVec2::splat(30.0), -5.0, 5.0));
    }
}
