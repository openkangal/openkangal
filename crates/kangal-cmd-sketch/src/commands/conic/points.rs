// SPDX-License-Identifier: AGPL-3.0-or-later
//! The piece of a conic through five points, or through four with the
//! direction it leaves the first one in.
//!
//! The conics through four points are the sums of two pairs of lines through
//! them (one pair may touch at a point); the fifth point fixes the sum. Its
//! normals at the ends give the tangents, and those the piece.

use super::Arc;
use crate::kernel::spline_shape::rho_through;
use glam::DVec2;

/// A line through `p` along `d`: zero on it, with a gradient.
#[derive(Clone, Copy)]
struct Line {
    p: DVec2,
    d: DVec2,
}

impl Line {
    fn through(p: DVec2, q: DVec2) -> Line {
        Line { p, d: q - p }
    }

    fn at(self, x: DVec2) -> f64 {
        self.d.perp_dot(x - self.p)
    }
}

/// `a[0] a[1] + k b[0] b[1]`, zero at `through`.
struct Pencil {
    a: [Line; 2],
    b: [Line; 2],
    of: [f64; 2],
}

impl Pencil {
    fn new(a: [Line; 2], b: [Line; 2], through: DVec2) -> Pencil {
        let value = |l: &[Line; 2]| l[0].at(through) * l[1].at(through);
        Pencil {
            of: [value(&b), -value(&a)],
            a,
            b,
        }
    }

    /// The direction the conic runs in at `x`, one of its points.
    fn tangent(&self, x: DVec2) -> Option<DVec2> {
        let normal = |l: &[Line; 2]| l[0].d.perp() * l[1].at(x) + l[1].d.perp() * l[0].at(x);
        let n = normal(&self.a) * self.of[0] + normal(&self.b) * self.of[1];
        n.try_normalize().map(DVec2::perp)
    }
}

/// The piece of `conic` from `start` to `end` through all of `on`; `None`
/// when they do not lie on one piece shorter than half an ellipse.
fn piece(conic: &Pencil, start: DVec2, end: DVec2, on: &[DVec2]) -> Option<Arc> {
    let (t, u) = (conic.tangent(start)?, conic.tangent(end)?);
    let cross = t.perp_dot(u);
    if cross.abs() < 1.0e-9 {
        return None;
    }
    let apex = start + t * ((end - start).perp_dot(u) / cross);
    let rhos: Option<Vec<f64>> = (on.iter())
        .map(|p| rho_through(start, apex, end, *p))
        .collect();
    let rhos = rhos?;
    let rho = *rhos.first()?;
    // Points on the other branch of a hyperbola give another parameter.
    let one = rhos.iter().all(|r| (r - rho).abs() < 1.0e-6);
    one.then_some(Arc {
        points: [start, apex, end],
        rho,
    })
}

/// From `start` to `end` through the three points `on`.
pub(super) fn five(start: DVec2, end: DVec2, on: [DVec2; 3]) -> Option<Arc> {
    let conic = Pencil::new(
        [Line::through(start, end), Line::through(on[0], on[1])],
        [Line::through(start, on[0]), Line::through(end, on[1])],
        on[2],
    );
    piece(&conic, start, end, &on)
}

/// From `start`, where it runs towards `ahead`, to `end` through the two
/// points `on`.
pub(super) fn four(start: DVec2, ahead: DVec2, end: DVec2, on: [DVec2; 2]) -> Option<Arc> {
    let conic = Pencil::new(
        [Line::through(start, ahead), Line::through(end, on[0])],
        [Line::through(start, end), Line::through(start, on[0])],
        on[1],
    );
    piece(&conic, start, end, &on)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A turned ellipse with semi-axes 40 and 25 about (12, -7).
    fn at(t: f64) -> DVec2 {
        let turn = DVec2::from_angle(0.4);
        DVec2::new(12.0, -7.0) + turn.rotate(DVec2::new(40.0 * t.cos(), 25.0 * t.sin()))
    }

    fn off(arc: Arc) -> f64 {
        let c = arc.curve().unwrap().spline_curve().unwrap();
        let [a, b] = c.domain();
        let back = DVec2::from_angle(-0.4);
        (0..=60)
            .map(|k| {
                let p =
                    back.rotate(c.eval(a + (b - a) * f64::from(k) / 60.0) - DVec2::new(12.0, -7.0));
                ((p.x / 40.0).powi(2) + (p.y / 25.0).powi(2) - 1.0).abs()
            })
            .fold(0.0, f64::max)
    }

    #[test]
    fn five_points_of_an_ellipse_give_it_back() {
        let arc = five(at(0.2), at(2.3), [at(0.7), at(1.2), at(1.9)]).unwrap();
        let far = off(arc);
        assert!(far < 1e-9, "{far}");
        // More than half of it is no single piece, nor are points beyond.
        assert!(five(at(0.2), at(3.9), [at(0.7), at(1.2), at(1.9)]).is_none());
        assert!(five(at(0.2), at(1.5), [at(0.7), at(1.2), at(1.9)]).is_none());
    }

    #[test]
    fn four_points_and_a_tangent_give_it_back() {
        let ahead = at(0.2) + (at(0.2 + 1e-6) - at(0.2 - 1e-6)) * 1e6;
        let arc = four(at(0.2), ahead, at(2.3), [at(0.9), at(1.6)]).unwrap();
        let far = off(arc);
        assert!(far < 1e-7, "{far}");
    }
}
