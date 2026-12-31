// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the shape of a mode is (docs/design/analysis-results-kept.md,
//! "Modes"): a twist, a stretch or a bend, told by the motion itself and not
//! by the mass that moves, so it holds for a part that is held nowhere too.
//!
//! The skin is cut into slices across an axis. How each slice moves is taken
//! apart: it turns about the axis, goes along it, goes across it with the tilt
//! that belongs to that, or changes its own shape. What has the most of the
//! squared motion of all slices names the mode. The axes looked at are the
//! long axis of the part and X, Y and Z, as far as the part is long along them.

use crate::analysis_fields::Skin;
use glam::{DMat3, DVec2, DVec3};

/// How many slices the part is cut into.
const SLICES: usize = 24;
/// A kind of motion names the mode from this share of all of it on.
const MOST: f64 = 0.5;
/// Slices that all turn (or go) alike, to this part of it, do not strain the
/// part: it moves as a whole.
const VARIES: f64 = 0.2;
/// An axis along which the part is shorter than this share of its longest is
/// none to twist about: a disc has its slices all in one place.
const LONG: f64 = 0.5;

/// What a mode does. The axes have length one.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Motion {
    /// The ends turn against each other about this axis.
    Twists(DVec3),
    /// The ends move against each other along it.
    Stretches(DVec3),
    /// It goes across its axis, most along this direction.
    Bends(DVec3),
}

/// The skin of the part with the area each node stands for.
pub(crate) struct Shape<'a> {
    nodes: &'a [DVec3],
    weights: Vec<f64>,
    axes: Vec<DVec3>,
}

/// The motion of a mode seen along one axis, as shares of all of it.
struct Seen {
    axis: DVec3,
    twist: f64,
    stretch: f64,
    bend: f64,
    /// How much the turn and the way along the axis differ from slice to
    /// slice, against what they are.
    twist_varies: f64,
    stretch_varies: f64,
    /// Where it goes across the axis, squared, along X, Y and Z.
    across: DVec3,
}

impl<'a> Shape<'a> {
    /// `None` for a skin without an area.
    pub fn of(skin: &'a Skin) -> Option<Shape<'a>> {
        let nodes = skin.nodes.as_slice();
        let mut weights = vec![0.0; nodes.len()];
        for t in &skin.triangles {
            let t = t.map(|n| n as usize);
            let [a, b, c] = [nodes.get(t[0])?, nodes.get(t[1])?, nodes.get(t[2])?];
            let area = (*b - *a).cross(*c - *a).length() / 6.0;
            t.iter().for_each(|n| weights[*n] += area);
        }
        let all: f64 = weights.iter().sum();
        if !(all > 0.0 && all.is_finite()) {
            return None;
        }
        let mut shape = Shape {
            nodes,
            weights,
            axes: Vec::new(),
        };
        let candidates = [shape.long_axis(all), DVec3::X, DVec3::Y, DVec3::Z];
        let lengths = candidates.map(|a| {
            let [lo, hi] = shape.reach(a);
            hi - lo
        });
        let longest = lengths.into_iter().fold(0.0, kangal_field::larger);
        let long = candidates.iter().zip(lengths);
        let long = long.filter(|(_, l)| *l >= LONG * longest && *l > 0.0);
        shape.axes = long.map(|(a, _)| *a).collect();
        Some(shape)
    }

    fn weighed(&self) -> impl Iterator<Item = (usize, DVec3, f64)> + '_ {
        let all = self.nodes.iter().zip(&self.weights).enumerate();
        all.filter(|(_, (_, w))| **w > 0.0)
            .map(|(i, (p, w))| (i, *p, *w))
    }

    /// The direction the skin reaches farthest from its middle.
    fn long_axis(&self, all: f64) -> DVec3 {
        let middle = self.weighed().map(|(_, p, w)| p * w).sum::<DVec3>() / all;
        let mut spread = DMat3::ZERO;
        for (_, p, w) in self.weighed() {
            let d = p - middle;
            spread += DMat3::from_cols(d * d.x, d * d.y, d * d.z) * w;
        }
        // Each step takes the shares of the shorter axes down.
        let mut axis = DVec3::new(0.61, 0.57, 0.55).normalize();
        for _ in 0..64 {
            axis = (spread * axis).normalize_or(axis);
        }
        axis
    }

    /// From where to where it reaches along `axis`.
    fn reach(&self, axis: DVec3) -> [f64; 2] {
        let along = self.weighed().map(|(_, p, _)| p.dot(axis));
        along.fold([f64::INFINITY, f64::NEG_INFINITY], |[lo, hi], x| {
            [lo.min(x), hi.max(x)]
        })
    }

    /// What the part does whose nodes move by `moved`; `None`: nothing of
    /// these mostly (its walls bend, or it moves as a whole).
    pub fn motion(&self, moved: &[DVec3]) -> Option<Motion> {
        if moved.len() != self.nodes.len() {
            return None;
        }
        let seen: Vec<Seen> = (self.axes.iter())
            .filter_map(|a| self.seen_along(*a, moved))
            .collect();
        // The first of equals: the long axis.
        let most = |share: fn(&Seen) -> f64| {
            let mut best: Option<&Seen> = None;
            for s in &seen {
                if best.is_none_or(|b| share(s) > share(b) + 1e-6) {
                    best = Some(s);
                }
            }
            best.filter(|b| share(b) >= MOST)
        };
        let twist = most(|s| s.twist).filter(|s| s.twist_varies > VARIES);
        let stretch = most(|s| s.stretch).filter(|s| s.stretch_varies > VARIES);
        // Both at least a half: only of a motion that is just between them.
        match (twist, stretch) {
            (Some(t), Some(s)) if s.stretch > t.twist => return Some(Motion::Stretches(s.axis)),
            (Some(t), _) => return Some(Motion::Twists(t.axis)),
            (None, Some(s)) => return Some(Motion::Stretches(s.axis)),
            (None, None) => {}
        }
        // A bend belongs to the long axis: across a short one everything
        // that goes along the long one would be a bend as well.
        let long = seen.first().filter(|s| s.bend >= MOST)?;
        let v = long.across;
        let way = match (v.x >= v.y && v.x >= v.z, v.y >= v.z) {
            (true, _) => DVec3::X,
            (false, true) => DVec3::Y,
            (false, false) => DVec3::Z,
        };
        Some(Motion::Bends(way))
    }

    fn seen_along(&self, axis: DVec3, moved: &[DVec3]) -> Option<Seen> {
        let [lo, hi] = self.reach(axis);
        let u = axis.any_orthonormal_vector();
        let v = axis.cross(u);
        let mut slices = vec![Slice::default(); SLICES];
        let slice_of = |p: DVec3| {
            let k = (p.dot(axis) - lo) / (hi - lo) * SLICES as f64;
            (k.max(0.0) as usize).min(SLICES - 1)
        };
        let flat = |p: DVec3| DVec2::new(p.dot(u), p.dot(v));
        let mut total = 0.0;
        for (i, p, w) in self.weighed() {
            let s = &mut slices[slice_of(p)];
            s.weight += w;
            s.middle += flat(p) * w;
            s.moved += moved[i] * w;
            total += w * moved[i].length_squared();
        }
        if !(total > 0.0 && total.is_finite()) {
            return None;
        }
        for s in slices.iter_mut().filter(|s| s.weight > 0.0) {
            s.middle /= s.weight;
            s.moved /= s.weight;
        }
        for (i, p, w) in self.weighed() {
            let s = &mut slices[slice_of(p)];
            let (r, d) = (flat(p) - s.middle, moved[i] - s.moved);
            s.polar += w * r.length_squared();
            s.turned += w * r.perp_dot(flat(d));
            // The tilt: how far it goes along the axis over the place across.
            let along = d.dot(axis);
            s.spread += DVec3::new(r.x * r.x, r.y * r.y, r.x * r.y) * w;
            s.tilted += r * (along * w);
        }
        let mut out = Seen {
            axis,
            twist: 0.0,
            stretch: 0.0,
            bend: 0.0,
            twist_varies: 0.0,
            stretch_varies: 0.0,
            across: DVec3::ZERO,
        };
        let (mut turns, mut ways) = (Vec::new(), Vec::new());
        for s in slices.iter().filter(|s| s.weight > 0.0) {
            let along = s.moved.dot(axis);
            let across = s.moved - axis * along;
            ways.push((along, s.weight));
            out.stretch += s.weight * along * along / total;
            out.across += across * across * s.weight / total;
            out.bend += (s.weight * across.length_squared() + s.tilt()) / total;
            if s.polar > 0.0 {
                let turn = s.turned / s.polar;
                turns.push((turn, s.polar));
                out.twist += s.polar * turn * turn / total;
            }
        }
        out.twist_varies = varies(&turns);
        out.stretch_varies = varies(&ways);
        Some(out)
    }
}

/// What the nodes of one slice do together.
#[derive(Clone, Copy, Default)]
struct Slice {
    weight: f64,
    /// Its middle across the axis, and how that moves.
    middle: DVec2,
    moved: DVec3,
    /// The area moment about the middle, and that of the motion round it.
    polar: f64,
    turned: f64,
    /// `x²`, `y²` and `xy` about the middle, and those of the motion along
    /// the axis.
    spread: DVec3,
    tilted: DVec2,
}

impl Slice {
    /// The squared motion its tilt takes.
    fn tilt(&self) -> f64 {
        let DVec3 {
            x: xx,
            y: yy,
            z: xy,
        } = self.spread;
        let det = xx * yy - xy * xy;
        let t = self.tilted;
        // A slice in one line tilts about one axis only.
        if det <= 1e-9 * (xx + yy).powi(2) {
            return match xx + yy > 0.0 {
                true => t.length_squared() / (xx + yy),
                false => 0.0,
            };
        }
        (t.x * t.x * yy - 2.0 * t.x * t.y * xy + t.y * t.y * xx) / det
    }
}

/// How far values with weights lie from their mean, against their size: 0 when
/// they are all alike, 1 when their mean is 0.
fn varies(values: &[(f64, f64)]) -> f64 {
    let sum = |of: &dyn Fn(f64) -> f64| values.iter().map(|(v, w)| of(*v) * w).sum::<f64>();
    let (all, mean, square) = (sum(&|_| 1.0), sum(&|v| v), sum(&|v| v * v));
    if all <= 0.0 || square <= 0.0 {
        return 0.0;
    }
    (1.0 - mean * mean / (all * square)).max(0.0).sqrt()
}

#[cfg(test)]
#[path = "mode_motion_tests.rs"]
mod tests;
