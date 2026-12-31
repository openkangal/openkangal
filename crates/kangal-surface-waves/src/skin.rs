// SPDX-License-Identifier: AGPL-3.0-or-later
//! The skin of a body: flat triangles, and an unknown for each edge that two of
//! them share, the current that flows across it (S. M. Rao, D. R. Wilton, A. W.
//! Glisson, IEEE Trans. Antennas Propag. 30 (1982) 409).

use crate::SkinError;
use kangal_field::largest;
use kangal_field::vec3::{cross, dot, norm, sub, V3};
use std::collections::BTreeMap;
use std::f64::consts::PI;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Triangle {
    /// Anticlockwise seen from outside.
    pub corners: [V3; 3],
    pub centre: V3,
    /// Outwards, of length one.
    pub normal: V3,
    pub area: f64,
    /// Its longest edge.
    pub longest: f64,
    /// The edge opposite of each corner; `None` at the rim of an open skin.
    pub(crate) sides: [Option<Side>; 3],
}

/// The unknown of an edge as one of its two triangles has it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Side {
    pub edge: usize,
    /// The length of the edge; below 0 on the triangle the current flows into.
    pub times: f64,
}

/// Three points of a triangle, each for a third of it.
const SHARES: [V3; 3] = [
    [2.0 / 3.0, 1.0 / 6.0, 1.0 / 6.0],
    [1.0 / 6.0, 2.0 / 3.0, 1.0 / 6.0],
    [1.0 / 6.0, 1.0 / 6.0, 2.0 / 3.0],
];

/// The point of a triangle that has these shares of its corners.
pub(crate) fn place(c: &[V3; 3], [a, b, d]: V3) -> V3 {
    [0, 1, 2].map(|k| a * c[0][k] + b * c[1][k] + d * c[2][k])
}

impl Triangle {
    /// `None`: it has no area.
    pub(crate) fn of(corners: [V3; 3]) -> Option<Triangle> {
        let [a, b, c] = corners;
        let twice = cross(sub(b, a), sub(c, a));
        let length = norm(twice);
        let longest = largest([sub(b, a), sub(c, b), sub(a, c)].map(norm));
        if !(length > 1e-12 * longest * longest && length.is_finite()) {
            return None;
        }
        Some(Triangle {
            corners,
            centre: place(&corners, [1.0 / 3.0; 3]),
            normal: twice.map(|v| v / length),
            area: 0.5 * length,
            longest,
            sides: [None; 3],
        })
    }

    pub(crate) fn points(&self) -> [V3; 3] {
        SHARES.map(|s| place(&self.corners, s))
    }

    /// How far `p` is from it.
    fn distance(&self, p: V3) -> f64 {
        let [a, b, c] = self.corners;
        let within = |a: V3, b: V3| dot(cross(sub(b, a), sub(p, a)), self.normal) >= 0.0;
        if within(a, b) && within(b, c) && within(c, a) {
            return dot(sub(p, a), self.normal).abs();
        }
        let to = |a: V3, b: V3| {
            let along = sub(b, a);
            let t = (dot(sub(p, a), along) / dot(along, along)).clamp(0.0, 1.0);
            norm(sub(p, [0, 1, 2].map(|k| a[k] + t * along[k])))
        };
        to(a, b).min(to(b, c)).min(to(c, a))
    }

    /// The angle in space it fills seen from `p`, above 0 from behind (A. van Oosterom,
    /// J. Strackee, IEEE Trans. Biomed. Eng. 30 (1983) 125).
    fn seen_from(&self, p: V3) -> f64 {
        let [a, b, c] = self.corners.map(|q| sub(q, p));
        let [la, lb, lc] = [a, b, c].map(norm);
        let below = la * lb * lc + dot(a, b) * lc + dot(a, c) * lb + dot(b, c) * la;
        2.0 * dot(a, cross(b, c)).atan2(below)
    }
}

#[derive(Clone, Debug)]
pub struct Skin {
    pub triangles: Vec<Triangle>,
    /// How many unknowns.
    pub edges: usize,
    /// The longest edge.
    pub longest: f64,
    /// No rim: it goes all round one or several bodies.
    pub closed: bool,
    /// Which of the triangles it was made of each one is: the skins of hollows
    /// inside, where no wave comes, are left out.
    pub given: Vec<u32>,
}

/// The pieces that hang together by an edge.
fn pieces(count: usize, pairs: &[[usize; 2]]) -> Vec<usize> {
    fn root(of: &mut [usize], mut i: usize) -> usize {
        while of[i] != i {
            of[i] = of[of[i]];
            i = of[i];
        }
        i
    }
    let mut of: Vec<usize> = (0..count).collect();
    for [a, b] in pairs {
        let (a, b) = (root(&mut of, *a), root(&mut of, *b));
        of[a.max(b)] = a.min(b);
    }
    (0..count).map(|i| root(&mut of, i)).collect()
}

impl Skin {
    /// `triangles` anticlockwise seen from outside.
    pub fn of(points: &[V3], triangles: &[[u32; 3]]) -> Result<Skin, SkinError> {
        let all: Vec<u32> = (0..triangles.len() as u32).collect();
        Skin::of_these(points, triangles, all)
    }

    fn of_these(points: &[V3], all: &[[u32; 3]], given: Vec<u32>) -> Result<Skin, SkinError> {
        let triangles: Vec<[u32; 3]> = given.iter().map(|t| all[*t as usize]).collect();
        let mut out = Vec::with_capacity(triangles.len());
        let mut at_edge: BTreeMap<[u32; 2], Vec<(usize, usize, bool)>> = BTreeMap::new();
        for (t, own) in triangles.iter().enumerate() {
            if own.iter().any(|i| *i as usize >= points.len()) {
                return Err(SkinError::BadSkin("names a point that is not there"));
            }
            let made = Triangle::of(own.map(|i| points[i as usize]));
            out.push(made.ok_or(SkinError::BadSkin("has a triangle without an area"))?);
            for i in 0..3 {
                let (a, b) = (own[(i + 1) % 3], own[(i + 2) % 3]);
                let edge = at_edge.entry([a.min(b), a.max(b)]).or_default();
                edge.push((t, i, a < b));
            }
        }
        if out.is_empty() {
            return Err(SkinError::BadSkin("has no area"));
        }
        let (mut edges, mut pairs, mut closed) = (0, Vec::new(), true);
        for ([a, b], own) in &at_edge {
            let (one, other) = match own[..] {
                [_] => {
                    closed = false;
                    continue;
                }
                [one, other] => (one, other),
                _ => {
                    return Err(SkinError::BadSkin(
                        "has an edge at which more than two faces meet",
                    ))
                }
            };
            if one.2 == other.2 {
                return Err(SkinError::BadSkin("does not face one way"));
            }
            let length = norm(sub(points[*a as usize], points[*b as usize]));
            for ((t, i, _), times) in [(one, length), (other, -length)] {
                out[t].sides[i] = Some(Side { edge: edges, times });
            }
            pairs.push([one.0, other.0]);
            edges += 1;
        }
        if edges == 0 {
            return Err(SkinError::BadSkin("has no edge a current could cross"));
        }
        if closed {
            // Each body turned outwards has a volume above 0.
            let piece = pieces(triangles.len(), &pairs);
            let mut volumes = vec![0.0; out.len()];
            for (t, piece) in out.iter().zip(&piece) {
                volumes[*piece] += t.area * dot(sub(t.centre, points[0]), t.normal);
            }
            let outside = given.iter().zip(&piece).filter(|g| volumes[*g.1] > 0.0);
            let outside: Vec<u32> = outside.map(|g| *g.0).collect();
            if outside.is_empty() {
                return Err(SkinError::BadSkin("faces inwards"));
            }
            if outside.len() < given.len() {
                return Skin::of_these(points, all, outside);
            }
        }
        Ok(Skin {
            longest: largest(out.iter().map(|t| t.longest)),
            triangles: out,
            edges,
            closed,
            given,
        })
    }

    /// Edges in the length of a wave.
    pub fn per_wave(&self, wave_number: f64) -> f64 {
        std::f64::consts::TAU / (wave_number * self.longest)
    }

    /// Is `p` inside a closed skin?
    pub fn holds(&self, p: V3) -> bool {
        let whole: f64 = self.triangles.iter().map(|t| t.seen_from(p)).sum();
        self.closed && whole > 2.0 * PI
    }

    /// How far `p` is from it, and the longest edge of the triangle there.
    pub fn nearest(&self, p: V3) -> (f64, f64) {
        let each = self.triangles.iter().map(|t| (t.distance(p), t.longest));
        each.fold((f64::INFINITY, 0.0), |a, b| if b.0 < a.0 { b } else { a })
    }

    /// Up to `most` places well inside a closed skin.
    pub(crate) fn inner_places(&self, most: usize) -> Vec<V3> {
        if !self.closed {
            return Vec::new();
        }
        let step = self.triangles.len().div_ceil(8 * most);
        for deep in [4.0, 2.0] {
            let under = |t: &Triangle| {
                let by = deep * self.longest;
                [0, 1, 2].map(|k| t.centre[k] - by * t.normal[k])
            };
            let good = |p: &V3| self.nearest(*p).0 >= self.longest && self.holds(*p);
            let own = self.triangles.iter().step_by(step).map(under).filter(good);
            let own: Vec<V3> = own.take(most).collect();
            if !own.is_empty() {
                return own;
            }
        }
        Vec::new()
    }
}
