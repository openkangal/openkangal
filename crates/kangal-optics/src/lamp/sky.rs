// SPDX-License-Identifier: AGPL-3.0-or-later
//! The light of the sky and of the sun.
//!
//! Skies: R. Perez, R. Seals, J. Michalsky (1993), R. Kittler, S. Darula, R.
//! Perez (1998), as in the standard of the CIE of 2003: how bright each place
//! is against the zenith. Place of the sun: J. Spencer (1971), as the general
//! solar position calculations of the NOAA give it, within about half a
//! degree.

use glam::DVec3;
use std::f64::consts::{FRAC_PI_2, PI, TAU};

/// Half the angle the sun is seen under, rad.
pub(super) const SUN: f64 = 0.267 * PI / 180.0;

/// The numbers of the fifteen skies: two for the way from the zenith to the
/// ground, three for the way from the sun.
const SKIES: [[f64; 5]; 15] = [
    [4.0, -0.70, 0.0, -1.0, 0.0],
    [4.0, -0.70, 2.0, -1.5, 0.15],
    [1.1, -0.80, 0.0, -1.0, 0.0],
    [1.1, -0.80, 2.0, -1.5, 0.15],
    [0.0, -1.0, 0.0, -1.0, 0.0],
    [0.0, -1.0, 2.0, -1.5, 0.15],
    [0.0, -1.0, 5.0, -2.5, 0.30],
    [0.0, -1.0, 10.0, -3.0, 0.45],
    [-1.0, -0.55, 2.0, -1.5, 0.15],
    [-1.0, -0.55, 5.0, -2.5, 0.30],
    [-1.0, -0.55, 10.0, -3.0, 0.45],
    [-1.0, -0.32, 10.0, -3.0, 0.45],
    [-1.0, -0.32, 16.0, -3.0, 0.30],
    [-1.0, -0.15, 16.0, -3.0, 0.30],
    [-1.0, -0.15, 24.0, -2.8, 0.15],
];

/// A sky over the ground.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sky {
    /// 1 to 15 of the standard: 1 is grey all over, 5 even, 12 clear.
    kind: usize,
    up: DVec3,
    /// Towards the sun.
    sun: DVec3,
    /// cd/m².
    zenith: f64,
}

impl Sky {
    /// One that gives `lux` on level ground. `None`: there is no such kind,
    /// or the sun is under the ground.
    pub fn new(kind: usize, up: DVec3, sun: DVec3, lux: f64) -> Option<Sky> {
        let known = (1..=SKIES.len()).contains(&kind) && lux >= 0.0 && lux.is_finite();
        let (up, sun) = (up.try_normalize()?, sun.try_normalize()?);
        // A sky that is the same all around does not look for the sun.
        let is_round = known && SKIES[kind - 1][2] == 0.0 && SKIES[kind - 1][4] == 0.0;
        let sun = if is_round { up } else { sun };
        if !known || sun.dot(up) <= 0.0 {
            return None;
        }
        let one = Sky {
            kind,
            up,
            sun,
            zenith: 1.0,
        };
        let ground = one.falls_on(up);
        Some(Sky {
            zenith: lux / ground,
            ..one
        })
    }

    /// Against the zenith, `towards` a place above the ground.
    fn against(&self, towards: DVec3) -> f64 {
        let [a, b, c, d, e] = SKIES[self.kind - 1];
        let round =
            |x: f64| 1.0 + c * ((d * x).exp() - (d * FRAC_PI_2).exp()) + e * x.cos().powi(2);
        let down = |cos: f64| match cos > 1e-9 {
            true => 1.0 + a * (b / cos).exp(),
            false => 1.0,
        };
        let angle = |cos: f64| cos.clamp(-1.0, 1.0).acos();
        let high = towards.dot(self.up);
        round(angle(towards.dot(self.sun))) * down(high)
            / (round(angle(self.sun.dot(self.up))) * down(1.0))
    }

    /// How bright it is `towards` a place, a unit vector, cd/m²; nothing
    /// below the ground.
    pub fn luminance(&self, towards: DVec3) -> f64 {
        match towards.dot(self.up) > 0.0 {
            true => self.zenith * self.against(towards).max(0.0),
            false => 0.0,
        }
    }

    /// The light on a face that looks along `normal`, lx.
    pub fn falls_on(&self, normal: DVec3) -> f64 {
        const ROWS: usize = 90;
        const ROUND: usize = 180;
        let (u, v) = normal.any_orthonormal_pair();
        let mut sum = 0.0;
        for i in 0..ROWS {
            // Even steps of the square of the sine: each cell the same share
            // of light by the cosine.
            let sin = ((i as f64 + 0.5) / ROWS as f64).sqrt();
            let cos = (1.0 - sin * sin).sqrt();
            for k in 0..ROUND {
                let (s, c) = (TAU * (k as f64 + 0.5) / ROUND as f64).sin_cos();
                sum += self.luminance(normal * cos + (u * c + v * s) * sin);
            }
        }
        PI * sum / (ROWS * ROUND) as f64
    }
}

/// When and where.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Moment {
    /// Of the year, the first is 1.
    pub day: f64,
    /// Of the clock, and how many hours it is ahead of Greenwich, summer time
    /// included.
    pub hour: f64,
    pub zone: f64,
    /// rad.
    pub north: f64,
    pub east: f64,
}

/// Towards the sun: its parts to the east, to the north and up.
pub fn sun(m: &Moment) -> DVec3 {
    let g = TAU / 365.0 * (m.day - 1.0 + (m.hour - 12.0) / 24.0);
    // Minutes the sun is ahead of the clock.
    let ahead = 229.18
        * (0.000_075 + 0.001_868 * g.cos()
            - 0.032_077 * g.sin()
            - 0.014_615 * (2.0 * g).cos()
            - 0.040_849 * (2.0 * g).sin());
    let high = 0.006_918 - 0.399_912 * g.cos() + 0.070_257 * g.sin() - 0.006_758 * (2.0 * g).cos()
        + 0.000_907 * (2.0 * g).sin()
        - 0.002_697 * (3.0 * g).cos()
        + 0.001_48 * (3.0 * g).sin();
    let minutes = 60.0 * m.hour + ahead + 4.0 * m.east.to_degrees() - 60.0 * m.zone;
    let turn = (minutes / 4.0 - 180.0).to_radians();
    let ((sh, ch), (sd, cd), (sl, cl)) = (turn.sin_cos(), high.sin_cos(), m.north.sin_cos());
    DVec3::new(-cd * sh, sd * cl - cd * ch * sl, sl * sd + cl * cd * ch)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `angle` from the zenith towards x.
    fn leaning(angle: f64) -> DVec3 {
        let (s, c) = angle.to_radians().sin_cos();
        DVec3::new(s, 0.0, c)
    }

    /// 45 degrees from the zenith, opposite to a sun at 30.
    #[test]
    fn the_skies_of_the_standard() {
        let of = |kind| Sky::new(kind, DVec3::Z, leaning(-30.0), 1000.0).unwrap();
        for (kind, known, ground) in [(1, 0.8325846, 2.44955), (12, 0.4544525, 3.19058)] {
            let sky = of(kind);
            let got = sky.luminance(leaning(45.0)) / sky.luminance(DVec3::Z);
            assert!((got - known).abs() < 1e-6, "{kind} {got}");
            let own = 1000.0 / sky.luminance(DVec3::Z);
            assert!((own / ground - 1.0).abs() < 2e-3, "{kind} {own}");
        }
        assert!((of(5).luminance(leaning(70.0)) - 1000.0 / PI).abs() < 1e-6);
        // A wall sees half of an even sky.
        assert!((of(5).falls_on(DVec3::X) - 500.0).abs() < 3.0);
        assert_eq!(of(5).luminance(DVec3::NEG_Z), 0.0);
        assert!(Sky::new(16, DVec3::Z, DVec3::Z, 1.0).is_none());
        assert!(Sky::new(12, DVec3::Z, DVec3::X, 1.0).is_none());
        assert!(Sky::new(1, DVec3::Z, DVec3::NEG_Z, 1.0).is_some());
    }

    #[test]
    fn the_sun_of_a_summer_morning() {
        let to = sun(&Moment {
            day: 172.0,
            hour: 10.0,
            zone: 3.0,
            north: 40f64.to_radians(),
            east: 30f64.to_radians(),
        });
        assert!((to.length() - 1.0).abs() < 1e-12);
        assert!((to.z.acos().to_degrees() - 41.4188).abs() < 1e-3);
        assert!((to.x.atan2(to.y).to_degrees() - 99.5468).abs() < 1e-3);
    }
}
