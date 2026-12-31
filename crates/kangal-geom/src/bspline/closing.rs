// SPDX-License-Identifier: AGPL-3.0-or-later
//! A clamped surface whose first and last points coincide as a periodic one.
//! A face that runs once around needs the period to have a seam
//! (docs/design/kernel.md §5).

use super::{BsplineSurface, SurfaceError};

impl BsplineSurface {
    /// The surface, clamped in `u` with its last row of points on the first,
    /// periodic in `u`: the same points at the same parameters. How smoothly
    /// it runs over the seam is what it did before; its start stays a knot of
    /// full multiplicity.
    pub fn closed_in_u(&self) -> Result<BsplineSurface, SurfaceError> {
        let [p, _] = self.degree();
        let [nu, nv] = self.count();
        let (ku, kv) = (self.knots(0), self.knots(1));
        // The distinct rows and the knots of one period.
        let m = nu - 1;
        let one: Vec<f64> = ku[1..=nu].to_vec();
        let period = ku[nu] - ku[p];
        let knot = |j: isize| {
            let turn = j.div_euclid(m as isize);
            one[j.rem_euclid(m as isize) as usize] + period * turn as f64
        };
        let full = (0..m + 2 * p + 1).map(|i| knot(i as isize - p as isize));
        // The first point of the clamped form stands where its `p` knots do.
        let row = |i: usize| (i + m + 1 - p) % m;
        let rows = (0..m + p).flat_map(|i| (0..nv).map(move |j| row(i % m) * nv + j));
        let index: Vec<usize> = rows.collect();
        BsplineSurface::new_periodic(
            [p, self.degree()[1]],
            [full.collect(), kv.to_vec()],
            [m + p, nv],
            index.iter().map(|&k| self.points()[k]).collect(),
            (self.weights()).map(|w| index.iter().map(|&k| w[k]).collect()),
            [true, self.periodic()[1]],
        )
    }
}

#[cfg(test)]
mod tests {
    use crate::bspline::{BsplineCurve, BsplineSurface, Section, SkinSpec};
    use glam::{DVec2, DVec3};
    use std::f64::consts::TAU;

    fn ring(radius: f64, z: f64) -> BsplineCurve {
        let points: Vec<DVec3> = (0..12)
            .map(|k| {
                let (s, c) = (TAU * k as f64 / 12.0).sin_cos();
                DVec3::new(radius * c, radius * s, z + 0.2 * c * c)
            })
            .collect();
        BsplineCurve::interpolate_with(&points, true, &[]).unwrap()
    }

    #[test]
    fn a_closed_skin_is_the_same_surface_when_periodic() {
        let sections = [ring(10.0, 0.0), ring(8.0, 5.0)].map(|c| Section::new(vec![c]));
        let open = crate::bspline::skin(&sections, &SkinSpec::default())
            .unwrap()
            .surface;
        let closed: BsplineSurface = open.closed_in_u().unwrap();
        assert_eq!(closed.periodic(), [true, false]);
        assert_eq!(closed.domain(), open.domain());
        for i in 0..=40 {
            for j in 0..=4 {
                let uv = DVec2::new(i as f64 / 40.0, j as f64 / 4.0);
                assert!(closed.eval(uv).distance(open.eval(uv)) < 1e-12, "{uv}");
            }
        }
        let over = closed.eval(DVec2::new(1.25, 0.5));
        assert!(over.distance(open.eval(DVec2::new(0.25, 0.5))) < 1e-12);
    }
}
