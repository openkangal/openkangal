// SPDX-License-Identifier: AGPL-3.0-or-later
//! Places near an antenna, and the field there.

use kangal_waves::far::FarField;
use kangal_waves::C3;
use std::f64::consts::{PI, TAU};

/// Where the field near the antenna is wanted, seen from the middle of the
/// room; mm. `axis`: 0 to 2.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Near {
    /// Along an axis, from a distance on.
    Line {
        axis: usize,
        from: f64,
        length: f64,
        count: usize,
    },
    /// Across an axis at a distance, a square with this half side.
    Plane {
        axis: usize,
        at: f64,
        half: f64,
        count: usize,
    },
    Ball {
        radius: f64,
        count: usize,
    },
}

/// The fields at a place, amplitudes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NearPoint {
    /// mm, in the space of the bodies.
    pub at: [f64; 3],
    pub electric: C3,
    pub magnetic: C3,
}

impl NearPoint {
    /// V/mm and A/mm: the largest length in a period.
    pub fn sizes(&self) -> [f64; 2] {
        [&self.electric, &self.magnetic].map(super::picture::largest)
    }

    /// W/mm², the length of the mean flow.
    pub fn flow(&self) -> f64 {
        let (e, h) = (&self.electric, self.magnetic.map(|v| v.conj()));
        let of = |i: usize, j: usize| (e[i] * h[j] - e[j] * h[i]).re;
        let all = [of(1, 2), of(2, 0), of(0, 1)];
        0.5 * all.iter().map(|v| v * v).sum::<f64>().sqrt()
    }
}

fn along(i: usize, count: usize) -> f64 {
    i as f64 / (count.max(2) - 1) as f64
}

impl Near {
    fn places(&self) -> Vec<[f64; 3]> {
        match *self {
            Near::Line {
                axis,
                from,
                length,
                count,
            } => (0..count)
                .map(|i| {
                    let mut p = [0.0; 3];
                    p[axis] = from + length * along(i, count);
                    p
                })
                .collect(),
            Near::Plane {
                axis,
                at,
                half,
                count,
            } => (0..count * count)
                .map(|i| {
                    let of = |i: usize| half * (2.0 * along(i, count) - 1.0);
                    let mut p = [0.0; 3];
                    p[axis] = at;
                    p[(axis + 1) % 3] = of(i % count);
                    p[(axis + 2) % 3] = of(i / count);
                    p
                })
                .collect(),
            Near::Ball { radius, count } => (0..=count)
                .flat_map(|i| {
                    let around = if i == 0 || i == count { 1 } else { 2 * count };
                    (0..around).map(move |j| (i, j, around))
                })
                .map(|(i, j, around)| {
                    let theta = PI * i as f64 / count as f64;
                    let phi = TAU * j as f64 / around as f64;
                    kangal_waves::far::directions(theta, phi)[0].map(|v| radius * v)
                })
                .collect(),
        }
    }

    /// The field at those of its places that lie outside of the surface the
    /// currents are on, and how many do not.
    pub(super) fn seen(&self, far: &FarField) -> (Vec<NearPoint>, usize) {
        let places = self.places();
        let all = places.len();
        let found: Vec<NearPoint> = (places.into_iter())
            .filter_map(|p| {
                let (electric, magnetic) = far.near(p)?;
                Some(NearPoint {
                    at: [0, 1, 2].map(|k| p[k] + far.centre[k]),
                    electric,
                    magnetic,
                })
            })
            .collect();
        let gone = all - found.len();
        (found, gone)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kangal_waves::{c64, Z0};

    #[test]
    fn the_places_lie_where_they_should() {
        let line = Near::Line {
            axis: 2,
            from: 10.0,
            length: 5.0,
            count: 6,
        };
        assert_eq!(line.places()[5], [0.0, 0.0, 15.0]);
        let plane = Near::Plane {
            axis: 0,
            at: 7.0,
            half: 2.0,
            count: 3,
        };
        let all = plane.places();
        assert_eq!(
            (all.len(), all[0], all[8]),
            (9, [7.0, -2.0, -2.0], [7.0, 2.0, 2.0])
        );
        let ball = Near::Ball {
            radius: 3.0,
            count: 4,
        };
        // Both poles, and three rings of eight.
        assert_eq!(ball.places().len(), 26);
    }

    #[test]
    fn a_plane_wave_carries_its_power() {
        let (zero, one) = (c64::new(0.0, 0.0), c64::new(1.0, 0.0));
        let p = NearPoint {
            at: [0.0; 3],
            electric: [one, zero, zero],
            magnetic: [zero, one / Z0, zero],
        };
        assert!((p.flow() - 0.5 / Z0).abs() < 1e-15);
        assert_eq!(p.sizes()[0], 1.0);
    }
}
