// SPDX-License-Identifier: AGPL-3.0-or-later
//! Triangles with a displacement and a value at each corner, and what can
//! be done to them: taking some, cutting at a value, dividing at the
//! borders of the colours. Between corners everything runs straight.

use super::Values;
use crate::analysis_fields::{Skin, Step};
use glam::DVec3;

/// A corner while triangles are cut.
#[derive(Clone, Copy, Debug)]
struct Corner {
    at: DVec3,
    moves: DVec3,
    value: f64,
}

impl Corner {
    fn to(self, other: Corner, t: f64) -> Corner {
        Corner {
            at: self.at.lerp(other.at, t),
            moves: self.moves.lerp(other.moves, t),
            value: self.value + (other.value - self.value) * t,
        }
    }
}

#[derive(Clone, Debug, Default)]
pub(crate) struct Surface {
    /// On the part as designed.
    pub(crate) at: Vec<DVec3>,
    /// The displacement of each point.
    pub(crate) moves: Vec<DVec3>,
    /// A value for each point; empty: it has none.
    pub(crate) values: Vec<f64>,
    pub(crate) triangles: Vec<[u32; 3]>,
}

impl Surface {
    /// The skin of a mesh. Values of single elements part its triangles.
    pub(super) fn of_skin(skin: &Skin, step: &Step, values: Option<&Values>) -> Surface {
        let moves = |n: u32| {
            let own = step.displacement.get(n as usize).copied();
            own.unwrap_or(DVec3::ZERO)
        };
        if let Some(corners) = values.and_then(|v| v.corners.as_ref()) {
            let mut out = Surface::default();
            for (t, values) in skin.triangles.iter().zip(corners) {
                let corner = |k: usize| Corner {
                    at: skin.nodes[t[k] as usize],
                    moves: moves(t[k]),
                    value: values[k],
                };
                out.push([corner(0), corner(1), corner(2)], true);
            }
            return out;
        }
        Surface {
            at: skin.nodes.clone(),
            moves: (0..skin.nodes.len() as u32).map(moves).collect(),
            values: values.map_or_else(Vec::new, |v| v.on_nodes.clone()),
            triangles: skin.triangles.clone(),
        }
    }

    /// A cut whose results are the displacement and, when `valued`, a value.
    pub(super) fn of_cut(cut: kangal_analysis::Cut, valued: bool) -> Surface {
        let moves = |n: usize| DVec3::from_array([0, 1, 2].map(|k| cut.values[k][n]));
        Surface {
            moves: (0..cut.points.len()).map(moves).collect(),
            values: match cut.values.get(3) {
                Some(v) if valued => v.clone(),
                _ => Vec::new(),
            },
            at: cut.points,
            triangles: cut.triangles,
        }
    }

    fn corner(&self, n: u32) -> Corner {
        let n = n as usize;
        Corner {
            at: self.at[n],
            moves: self.moves[n],
            value: self.values.get(n).copied().unwrap_or(0.0),
        }
    }

    fn push(&mut self, corners: [Corner; 3], valued: bool) {
        let first = self.at.len() as u32;
        for c in corners {
            self.at.push(c.at);
            self.moves.push(c.moves);
            if valued {
                self.values.push(c.value);
            }
        }
        self.triangles.push([first, first + 1, first + 2]);
    }

    pub(super) fn append(&mut self, other: Surface) {
        let first = self.at.len() as u32;
        self.at.extend(other.at);
        self.moves.extend(other.moves);
        self.values.extend(other.values);
        let shifted = other.triangles.iter().map(|t| t.map(|n| n + first));
        self.triangles.extend(shifted);
    }

    /// The triangles `keep` takes, by their number, with their own points.
    pub(super) fn only(&self, keep: &dyn Fn(usize) -> bool) -> Surface {
        let mut place = vec![u32::MAX; self.at.len()];
        let mut out = Surface::default();
        for (_, t) in self.triangles.iter().enumerate().filter(|t| keep(t.0)) {
            let own = t.map(|n| {
                let new = &mut place[n as usize];
                if *new == u32::MAX {
                    *new = out.at.len() as u32;
                    out.at.push(self.at[n as usize]);
                    out.moves.push(self.moves[n as usize]);
                    out.values.extend(self.values.get(n as usize));
                }
                *new
            });
            out.triangles.push(own);
        }
        out
    }

    /// Does `other` have the same points and triangles?
    pub(super) fn same_places(&self, other: &Surface) -> bool {
        self.triangles == other.triangles
            && self.values.len() == other.values.len()
            && self.at.len() == other.at.len()
            && (self.at.iter().zip(&other.at)).all(|(a, b)| a.distance_squared(*b) < 1e-12)
    }

    /// What has a value above `limit`, or below it.
    pub(super) fn beyond(&self, limit: f64, above: bool) -> Surface {
        self.part(&|c| {
            if above {
                c.value - limit
            } else {
                limit - c.value
            }
        })
    }

    /// What lies behind the plane through `point`, on the side `normal` does
    /// not look to.
    pub(super) fn behind(&self, [point, normal]: [DVec3; 2]) -> Surface {
        self.part(&|c| (point - c.at).dot(normal))
    }

    /// Where `inside` is not negative.
    fn part(&self, inside: &dyn Fn(&Corner) -> f64) -> Surface {
        let valued = !self.values.is_empty();
        let mut out = Surface::default();
        for t in &self.triangles {
            let corners = t.map(|n| self.corner(n));
            let [kept, _] = divide(corners, corners.map(|c| inside(&c)));
            kept.into_iter().flatten().for_each(|t| out.push(t, valued));
        }
        out
    }

    /// Where `side`, a number for each point, is not negative.
    pub(super) fn where_positive(&self, side: &[f64]) -> Surface {
        let valued = !self.values.is_empty();
        let mut out = Surface::default();
        for t in &self.triangles {
            let own = t.map(|n| side[n as usize]);
            let [kept, _] = divide(t.map(|n| self.corner(n)), own);
            kept.into_iter().flatten().for_each(|t| out.push(t, valued));
        }
        out
    }

    /// The same surface with a border at each of `levels`, so that no
    /// triangle reaches over one.
    pub(super) fn divided(&self, levels: &[f64]) -> Surface {
        if self.values.is_empty() {
            return self.clone();
        }
        let mut out = Surface::default();
        let mut open: Vec<[Corner; 3]> = Vec::new();
        for t in &self.triangles {
            let corners = t.map(|n| self.corner(n));
            open.push(corners);
            for level in levels {
                let values = corners.map(|c| c.value);
                let reaches = values.iter().any(|v| v < level) && values.iter().any(|v| v > level);
                if !reaches {
                    continue;
                }
                for part in std::mem::take(&mut open) {
                    let halves = divide(part, part.map(|c| c.value - level));
                    open.extend(halves.into_iter().flatten().flatten());
                }
            }
            open.drain(..).for_each(|t| out.push(t, true));
        }
        out
    }

    /// The line where the value is `level`: pairs of a place and its
    /// displacement.
    pub(super) fn line_at(&self, level: f64) -> Vec<[(DVec3, DVec3); 2]> {
        let mut out = Vec::new();
        for t in &self.triangles {
            let c = t.map(|n| self.corner(n));
            let mut ends = Vec::new();
            for (a, b) in [(0, 1), (1, 2), (2, 0)] {
                let (u, v) = (c[a].value - level, c[b].value - level);
                if (u < 0.0) != (v < 0.0) {
                    let p = c[a].to(c[b], u / (u - v));
                    ends.push((p.at, p.moves));
                }
            }
            if let [a, b] = ends[..] {
                out.push([a, b]);
            }
        }
        out
    }
}

/// The parts of a triangle where `side` is not negative and where it is not
/// positive: up to two triangles each.
fn divide(c: [Corner; 3], side: [f64; 3]) -> [[Option<[Corner; 3]>; 2]; 2] {
    if side.iter().all(|s| *s >= 0.0) {
        return [[Some(c), None], [None, None]];
    }
    if side.iter().all(|s| *s <= 0.0) {
        return [[None, None], [Some(c), None]];
    }
    // The corner alone on its side comes first; one exactly on the border
    // makes an empty triangle, which is left out below.
    let positive = side.iter().filter(|s| **s >= 0.0).count();
    let lone = if positive == 1 {
        side.iter().position(|s| *s >= 0.0)
    } else {
        side.iter().position(|s| *s < 0.0)
    };
    let i = lone.unwrap_or(0);
    let (a, b, d) = (c[i], c[(i + 1) % 3], c[(i + 2) % 3]);
    let (sa, sb, sd) = (side[i], side[(i + 1) % 3], side[(i + 2) % 3]);
    let p = a.to(b, sa / (sa - sb));
    let q = a.to(d, sa / (sa - sd));
    let solid = |t: [Corner; 3]| {
        let area = (t[1].at - t[0].at)
            .cross(t[2].at - t[0].at)
            .length_squared();
        (area > 0.0).then_some(t)
    };
    let tip = [solid([a, p, q]), None];
    let rest = [solid([p, b, d]), solid([p, d, q])];
    if positive == 1 {
        [tip, rest]
    } else {
        [rest, tip]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A square of 10 whose value is x.
    fn square() -> Surface {
        let at: Vec<DVec3> = [(0.0, 0.0), (10.0, 0.0), (10.0, 10.0), (0.0, 10.0)]
            .map(|(x, y)| DVec3::new(x, y, 0.0))
            .to_vec();
        Surface {
            moves: at.iter().map(|p| *p * 2.0).collect(),
            values: at.iter().map(|p| p.x).collect(),
            triangles: vec![[0, 1, 2], [0, 2, 3]],
            at,
        }
    }

    fn area(s: &Surface) -> f64 {
        let of = |t: &[u32; 3]| {
            let [a, b, c] = t.map(|n| s.at[n as usize]);
            // Signed: a triangle turned over would be found.
            (b - a).cross(c - a).z / 2.0
        };
        s.triangles.iter().map(of).sum()
    }

    #[test]
    fn what_lies_beyond_a_value_is_cut_exactly() {
        let high = square().beyond(3.0, true);
        assert!((area(&high) - 70.0).abs() < 1e-9);
        assert!(high.values.iter().all(|v| *v >= 3.0 - 1e-12));
        let low = square().beyond(3.0, false);
        assert!((area(&low) - 30.0).abs() < 1e-9);
        let at = DVec3::Y * 4.0;
        assert!((area(&square().behind([at, DVec3::Y])) - 40.0).abs() < 1e-9);
        assert!((area(&square().behind([at, -DVec3::Y])) - 60.0).abs() < 1e-9);
        // The displacement goes along.
        for (p, m) in high.at.iter().zip(&high.moves) {
            assert!(p.distance(*m / 2.0) < 1e-9);
        }
    }

    #[test]
    fn dividing_at_the_borders_keeps_the_surface() {
        let parts = square().divided(&[2.5, 5.0, 7.5]);
        assert!((area(&parts) - 100.0).abs() < 1e-9);
        for t in &parts.triangles {
            let v = t.map(|n| parts.values[n as usize]);
            let lo = v.iter().copied().fold(f64::MAX, f64::min);
            let hi = v.iter().copied().fold(f64::MIN, f64::max);
            assert!((lo / 2.5 + 1e-9).floor() >= (hi / 2.5 - 1e-9).ceil() - 1.0);
        }
        // A border along the corners changes nothing.
        assert_eq!(square().divided(&[0.0, 10.0]).triangles.len(), 2);
    }

    #[test]
    fn the_line_of_a_value_runs_across_the_surface() {
        let line = square().line_at(5.0);
        let long: f64 = line.iter().map(|[a, b]| a.0.distance(b.0)).sum();
        assert!((long - 10.0).abs() < 1e-9);
        assert!(line.iter().flatten().all(|p| (p.0.x - 5.0).abs() < 1e-9));
    }
}
