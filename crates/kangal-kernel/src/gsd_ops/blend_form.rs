// SPDX-License-Identifier: AGPL-3.0-or-later
//! How a blend leaves a support beyond its bend (docs/design/match-and-fill.md):
//! the rate at which the bend changes, a second handle for the bulge, and ends
//! that go on along the border of the support.
//!
//! With `r' = D`, `r'' = k N`, `r''' = k' N - k^2 D` along the support's section,
//! a cross curve with
//! `P' = v D`, `P'' = v^2 k N + g D`, `P''' = v^3 (k' N - k^2 D) + 3 v g k N`
//! has the same bend and rate for every `v` and `g`: they shape the bulge only.

use super::normal_curvature;
use crate::brep::Solid;
use crate::judge::cuts::bend_of_cut;
use crate::sew::MERGE_DISTANCE;
use glam::DVec3;

/// How an end of a side runs across.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Led {
    /// Square to the curve.
    #[default]
    Square,
    /// On along the border the support has there.
    Border,
}

/// What a side of a blend may ask for beside its continuity.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct BlendForm {
    /// With curvature: the rate at which it changes is met too.
    pub rate: bool,
    /// The second handle: 0 as the tension gives it; above it the blend runs
    /// on longer before it turns, below it turns at once.
    pub bulge: f64,
    /// The start and the end of an open side.
    pub ends: [Led; 2],
}

/// What a side gives a cross curve at a place.
#[derive(Clone, Copy, Debug)]
pub(super) struct Leaves {
    /// Unit direction into the blend and unit normal of the support.
    pub d: DVec3,
    pub n: DVec3,
    /// The support's bend along `d`, seen along `n`, and its change with the
    /// length.
    pub bend: f64,
    pub rate: f64,
}

impl Leaves {
    /// The derivatives of the cross curve for the speed `v` and the second
    /// handle `bulge` over the distance `chord`.
    pub fn derivatives(&self, v: f64, bulge: f64, chord: f64) -> [DVec3; 3] {
        let g = bulge * v * v / chord;
        let (d, n, k) = (self.d, self.n, self.bend);
        [
            d * v,
            n * (v * v * k) + d * g,
            (n * self.rate - d * (k * k)) * v.powi(3) + n * (3.0 * v * g * k),
        ]
    }
}

/// The first four control points of a cross curve of degree 7 from `p` with the
/// derivatives `ders`.
pub(super) fn from_end(p: DVec3, ders: [DVec3; 3]) -> [DVec3; 4] {
    let [a, b, c] = ders;
    let q1 = p + a / 7.0;
    let q2 = 2.0 * q1 - p + b / 42.0;
    [p, q1, q2, 3.0 * q2 - 3.0 * q1 + p + c / 210.0]
}

/// The change of the support's bend along `d` with the length, at `p` on `face`
/// with the normal `n`, read back into the support over steps of `h`.
pub(super) fn rate_along(
    support: &Solid,
    face: usize,
    p: DVec3,
    n: DVec3,
    d: DVec3,
    h: f64,
) -> Option<f64> {
    let surface = &support.faces[face].surface;
    let m = d.cross(n);
    let bend = |back: f64| {
        let mut q = p - d * back;
        let mut uv = surface.project(q);
        for _ in 0..8 {
            q = surface.eval(uv);
            let off = (q - p).dot(m);
            if off.abs() < 1e-11 {
                break;
            }
            uv = surface.project(q - m * off);
        }
        bend_of_cut(surface, uv, m).map(|(k, side)| k * side.dot(n).signum())
    };
    let (a, b, c) = (bend(0.0)?, bend(h)?, bend(2.0 * h)?);
    Some((3.0 * a - 4.0 * b + c) / (2.0 * h))
}

/// The angle by which the direction `d`, square to the curve's direction `t` at
/// its end `p`, has to turn towards `t` to go on along the support's border.
/// `None`: no border leaves the curve there.
pub(super) fn border_lean(support: &Solid, p: DVec3, t: DVec3, d: DVec3) -> Option<f64> {
    let mut best: Option<f64> = None;
    for e in support.free_edges() {
        let edge = &support.edges[e];
        for (at, sign) in [(edge.t0, 1.0), (edge.t1, -1.0)] {
            if edge.eval(at).distance(p) > MERGE_DISTANCE {
                continue;
            }
            // Out of the support is against the way the border leaves the place.
            let back = -(edge.curve.d1(at) * sign).normalize_or_zero();
            let (x, y) = (back.dot(d), back.dot(t));
            // The curve itself, or a border on its other side.
            if x < 1e-3 {
                continue;
            }
            let lean = y.atan2(x);
            if best.is_none_or(|b| lean.abs() < b.abs()) {
                best = Some(lean);
            }
        }
    }
    best
}

/// How far from an end its lean is felt, a share of the side.
const FELT: f64 = 0.3;

/// The lean at the share `s` for those at both ends.
pub(super) fn lean_at(ends: [f64; 2], s: f64) -> f64 {
    let fade = |x: f64| {
        if x < 1.0 {
            (1.0 - x).powi(2) * (1.0 + 2.0 * x)
        } else {
            0.0
        }
    };
    ends[0] * fade(s / FELT) + ends[1] * fade((1.0 - s) / FELT)
}

/// More than this, 70 degrees, a border cannot turn the blend's.
pub(super) const MOST_LEAN: f64 = 70.0 * std::f64::consts::PI / 180.0;

/// What `support` gives along `d` at `p` on `face`.
pub(super) fn leaves(
    support: &Solid,
    face: usize,
    uv: glam::DVec2,
    [p, d, n]: [DVec3; 3],
    curved: bool,
    rate: Option<f64>,
) -> Leaves {
    let surface = &support.faces[face].surface;
    let bend = match curved {
        true => normal_curvature(surface, uv, n, d).unwrap_or(0.0),
        false => 0.0,
    };
    let rate = rate.and_then(|h| rate_along(support, face, p, n, d, h));
    Leaves {
        d,
        n,
        bend,
        rate: rate.unwrap_or(0.0),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::body::surface_patch;
    use crate::geom::Frame;
    use crate::surface::{Surface, Torus};

    /// Derivatives of the curve of degree 7 at its start.
    fn at_start(q: [DVec3; 4]) -> [DVec3; 3] {
        [
            7.0 * (q[1] - q[0]),
            42.0 * (q[2] - 2.0 * q[1] + q[0]),
            210.0 * (q[3] - 3.0 * q[2] + 3.0 * q[1] - q[0]),
        ]
    }

    /// The section x = 30 cos t, y = 20 sin t at 0.7: whatever both handles are,
    /// bend and rate stay.
    #[test]
    fn the_handles_do_not_touch_bend_and_rate() {
        let t = 0.7_f64;
        let d1 = DVec3::new(-30.0 * t.sin(), 20.0 * t.cos(), 0.0);
        let d = d1.normalize();
        let leaves = Leaves {
            d,
            n: DVec3::Z.cross(d),
            bend: 0.040070,
            rate: -0.0019778,
        };
        for (v, g) in [(60.0, 0.0), (90.0, 0.0), (60.0, 0.03), (60.0, -0.02)] {
            let q = from_end(DVec3::ZERO, leaves.derivatives(v, g, 1.0));
            let [a, b, c] = at_start(q);
            let l = a.length();
            let k = a.cross(b).z / l.powi(3);
            let r = (a.cross(c).z / l.powi(3) - 3.0 * a.cross(b).z * a.dot(b) / l.powi(5)) / l;
            assert!((k - leaves.bend).abs() < 1e-12, "{k}");
            assert!((r - leaves.rate).abs() < 1e-12, "{r}");
        }
    }

    /// A ring cut by a plane that holds its axis is a circle: no rate. Cut
    /// slanting, the numbers of three places near each other agree with it.
    #[test]
    fn the_rate_is_read_from_the_section() {
        let ring = Surface::Torus(Torus {
            frame: Frame::WORLD,
            major: 30.0,
            minor: 10.0,
        });
        let sheet = surface_patch(&ring, [0.0, 1.0], [0.2, 1.2]).unwrap();
        let uv = glam::DVec2::new(0.5, 0.7);
        let p = ring.eval(uv);
        let [u, v] = ring.d1(uv).map(|x| x.normalize());
        let n = u.cross(v);
        let rate = rate_along(&sheet, 0, p, n, v, 0.01).unwrap();
        assert!(rate.abs() < 1e-7, "{rate}");
        // Across it the ring is alike on both sides: no rate either.
        let rate = rate_along(&sheet, 0, p, n, u, 0.01).unwrap();
        assert!(rate.abs() < 1e-4, "{rate}");
        let way = (u + v).normalize();
        let there = rate_along(&sheet, 0, p, n, way, 0.02).unwrap();
        let finer = rate_along(&sheet, 0, p, n, way, 0.01).unwrap();
        assert!(finer.abs() > 1e-4 && (there - finer).abs() < 1e-5);
    }

    #[test]
    fn the_lean_fades_from_both_ends() {
        let at = |s| lean_at([0.5, -0.2], s);
        assert_eq!((at(0.0), at(0.5), at(1.0)), (0.5, 0.0, -0.2));
        assert!((at(0.15) - 0.25).abs() < 1e-12);
    }
}
