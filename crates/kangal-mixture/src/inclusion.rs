// SPDX-License-Identifier: AGPL-3.0-or-later
//! Fibres of any length, or balls, all one way in an even resin (Mori and
//! Tanaka 1973, with Eshelby's tensor for spheroids). Long fibres give the
//! values of a cylinder in a cylinder exactly.

use crate::stuff::{Constants, Stuff};
use crate::tensor::{inverse, one, product, sum, times, turned_over, Matrix6};

/// Pieces of one shape in a resin.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Inclusions {
    /// The part of the volume they fill, 0 to 1.
    pub share: f64,
    /// Length over diameter: 1 for balls, infinite for endless fibres.
    pub slender: f64,
}

/// Closer to a ball than this the closed form loses digits.
const NEAR_BALL: f64 = 0.01;

/// The share by volume of what has the share `mass` by mass, with the
/// densities of `[fibre, resin]`.
pub fn by_volume(mass: f64, [fibre, resin]: [f64; 2]) -> f64 {
    let (own, other) = (mass / fibre, (1.0 - mass) / resin);
    own / (own + other)
}

/// How a slender piece turns a flow round itself: 2/3 for a ball, 1 for an
/// endless fibre.
fn depth(r: f64) -> f64 {
    let own = r * r - 1.0;
    match r > 1.0 {
        true => r / own.powf(1.5) * (r * own.sqrt() - r.acosh()),
        false => r / (-own).powf(1.5) * (r.acos() - r * (-own).sqrt()),
    }
}

fn depth_of(r: f64) -> f64 {
    if r.is_infinite() {
        return 1.0;
    }
    match (r - 1.0).abs() < NEAR_BALL {
        // The slope at the ball is 4/15 (from both sides).
        true => 2.0 / 3.0 + 4.0 / 15.0 * (r - 1.0),
        false => depth(r),
    }
}

/// Eshelby's tensor of a ball.
fn of_ball(n: f64) -> Matrix6 {
    let a = (1.0 + n) / (3.0 * (1.0 - n));
    let b = 2.0 * (4.0 - 5.0 * n) / (15.0 * (1.0 - n));
    let mut out = [[0.0; 6]; 6];
    for i in 0..3 {
        out[i][..3].fill((a - b) / 3.0);
        out[i][i] += b;
        out[i + 3][i + 3] = b;
    }
    out
}

/// That of a spheroid whose long axis is 1, in a resin of Poisson's ratio `n`.
fn eshelby(r: f64, n: f64) -> Matrix6 {
    if (r - 1.0).abs() < NEAR_BALL {
        let beside = 1.0 + NEAR_BALL.copysign(r - 1.0);
        let part = (r - 1.0).abs() / NEAR_BALL;
        return sum(1.0 - part, &of_ball(n), part, &spheroid(beside, n));
    }
    spheroid(r, n)
}

fn spheroid(r: f64, n: f64) -> Matrix6 {
    let (m, w) = (1.0 / (1.0 - n), 1.0 - 2.0 * n);
    // q = r² / (r² - 1), p = 1 / (r² - 1).
    let (g, q, p) = match r.is_infinite() {
        true => (1.0, 1.0, 0.0),
        false => (depth(r), r * r / (r * r - 1.0), 1.0 / (r * r - 1.0)),
    };
    // 3 r² p and (r² + 1) p, which stay finite.
    let (three, both) = (3.0 * q - p, q + p);
    let s1111 = 0.5 * m * (w + three - (w + 3.0 * q) * g);
    let s2222 = 0.375 * m * q + 0.25 * m * (w - 2.25 * p) * g;
    let s2233 = 0.25 * m * (0.5 * q - (w + 0.75 * p) * g);
    let s2211 = -0.5 * m * q + 0.25 * m * (3.0 * q - w) * g;
    let s1122 = -0.5 * m * (w + p) + 0.5 * m * (w + 1.5 * p) * g;
    let s2323 = 0.25 * m * (0.5 * q + (w - 0.75 * p) * g);
    let s1212 = 0.25 * m * (w - both - 0.5 * (w - 3.0 * both) * g);
    let mut out = [[0.0; 6]; 6];
    out[0][..3].copy_from_slice(&[s1111, s1122, s1122]);
    out[1][..3].copy_from_slice(&[s2211, s2222, s2233]);
    out[2][..3].copy_from_slice(&[s2211, s2233, s2222]);
    out[3][3] = 2.0 * s2323;
    (out[4][4], out[5][5]) = (2.0 * s1212, 2.0 * s1212);
    out
}

impl Inclusions {
    /// `fibre` in `resin`, along axis 1. The resin is taken as the same in
    /// every direction. None: the shares or a stiffness are not possible.
    pub fn mixed(&self, resin: &Stuff, fibre: &Stuff) -> Option<Stuff> {
        let (v, r) = (self.share, self.slender);
        if !(0.0..1.0).contains(&v) || !(r > 0.0) {
            return None;
        }
        let c = &resin.stiffness;
        let n = Constants::of(c)?.poisson[2];
        let stiffer = sum(1.0, &fibre.stiffness, -1.0, c);
        let s = eshelby(r, n);
        let alone = sum(
            1.0,
            &one(),
            1.0,
            &product(&product(&s, &inverse(c)?), &stiffer),
        );
        let alone = inverse(&alone)?;
        // The strain in a fibre for the mean strain of the whole.
        let among = inverse(&sum(1.0 - v, &one(), v, &alone))?;
        let strain = product(&alone, &among);
        let stiffness = sum(1.0, c, v, &product(&stiffer, &strain));
        let held = resin.held().zip(fibre.held()).map(|(own, other)| {
            let more = [0, 1, 2, 3, 4, 5].map(|i| other[i] - own[i]);
            let more = times(&turned_over(&strain), &more);
            [0, 1, 2, 3, 4, 5].map(|i| own[i] + v * more[i])
        });
        let soft = inverse(&stiffness)?;
        let g = depth_of(r);
        let heat = resin
            .conductivity
            .zip(fibre.conductivity)
            .map(|(own, other)| {
                let along = |i: usize| {
                    let (k, more) = (own[i], other[i] - own[i]);
                    let s = if i == 0 { 1.0 - g } else { 0.5 * g };
                    k + v * more / (1.0 + (1.0 - v) * s * more / k)
                };
                [0, 1, 2].map(along)
            });
        Some(Stuff {
            stiffness,
            growth: held.map(|b| times(&soft, &b)),
            conductivity: heat,
            density: (1.0 - v) * resin.density + v * fibre.density,
        })
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) fn near(got: f64, want: f64, within: f64) {
        assert!((got / want - 1.0).abs() < within, "{got} for {want}");
    }

    pub(crate) fn resin() -> Stuff {
        let own = Stuff::new(&Constants::even(3000.0, 0.35), 1200.0).unwrap();
        own.growing(Some([80e-6; 3])).conducting(Some([0.25; 3]))
    }

    pub(crate) fn glass() -> Stuff {
        let own = Stuff::new(&Constants::even(72_000.0, 0.22), 2540.0).unwrap();
        own.growing(Some([5e-6; 3])).conducting(Some([1.0; 3]))
    }

    pub(crate) fn mixed(slender: f64) -> Stuff {
        let share = 0.2;
        let own = Inclusions { share, slender };
        own.mixed(&resin(), &glass()).unwrap()
    }

    /// Against the integral over all directions the tensor stands for
    /// (values worked out by a program of its own).
    #[test]
    fn the_tensor_of_a_spheroid() {
        for (r, want) in [
            (5.0, [0.115_015_503_8, 0.675_860_355_8, 0.234_357_975_5]),
            (20.0, [0.015_243_353_69, 0.690_820_631_9, 0.247_440_114_2]),
        ] {
            let s = eshelby(r, 0.35);
            near(s[0][0], want[0], 1e-8);
            near(s[1][1], want[1], 1e-8);
            near(0.5 * s[5][5], want[2], 1e-8);
        }
        // It runs through the ball without a step.
        for r in [0.9901, 0.98999, 0.9999, 1.0, 1.0001, 1.0099, 1.01001] {
            let (s, ball) = (eshelby(r, 0.35), of_ball(0.35));
            for (a, b) in s.iter().flatten().zip(ball.iter().flatten()) {
                assert!((a - b).abs() < 0.6 * (r - 1.0).abs() + 1e-9, "{r}: {a} {b}");
            }
            assert!((depth_of(r) - 2.0 / 3.0).abs() < 0.3 * (r - 1.0).abs() + 1e-9);
        }
    }

    #[test]
    fn a_long_fibre_is_a_cylinder_in_a_cylinder() {
        let [e1, e2, n12, g12, g23] = mixed(f64::INFINITY).constants().unwrap().five();
        near(e1, 16_811.159_92, 1e-9);
        near(e2, 4507.268_130, 1e-9);
        near(n12, 0.318_612_713_6, 1e-9);
        near(g12, 1617.164_930, 1e-9);
        near(g23, 1529.265_882, 1e-9);
        // A very long one is nearly endless.
        near(mixed(1e4).constants().unwrap().young[0], e1, 1e-4);
        // A fibre with its own directions.
        let carbon = Constants::round([230_000.0, 15_000.0, 0.2, 20_000.0, 5800.0]);
        let carbon = Stuff::new(&carbon, 1780.0).unwrap();
        let resin = Stuff::new(&Constants::even(3500.0, 0.35), 1200.0).unwrap();
        let own = Inclusions {
            share: 0.6,
            slender: f64::INFINITY,
        };
        let ply = own.mixed(&resin, &carbon).unwrap();
        let want = [
            139_422.7918,
            7858.3425,
            0.254_762_769_3,
            4184.3682,
            2752.8559,
        ];
        for (got, want) in ply.constants().unwrap().five().iter().zip(want) {
            near(*got, want, 1e-7);
        }
        assert_eq!(ply.growth, None);
        near(ply.density, 1548.0, 1e-12);
    }

    #[test]
    fn short_fibres_and_balls() {
        let own = mixed(20.0);
        let want = [
            13_715.426_78,
            4475.121_79,
            0.326_411_640_2,
            1621.929_42,
            1530.547_43,
        ];
        for (got, want) in own.constants().unwrap().five().iter().zip(want) {
            near(*got, want, 1e-8);
        }
        let grows = own.grows().unwrap();
        near(grows[0], 19.260_461e-6, 1e-6);
        near(grows[1], 77.101_438e-6, 1e-6);
        let k = own.conductivity.unwrap();
        near(k[0], 0.397_609_068_0, 1e-8);
        near(k[1], 0.318_433_743_5, 1e-8);
        let long = mixed(f64::INFINITY).conductivity.unwrap();
        near(long[0], 0.4, 1e-12);
        near(long[2], 0.318_181_818_2, 1e-9);
        // Balls: the lower bound of Hashin and Shtrikman, with its growth.
        let balls = mixed(1.0);
        near(balls.even_parts()[0], 4377.964_953, 1e-9);
        near(balls.grows().unwrap()[1], 6.059_486_952_7e-5, 1e-9);
        near(balls.conductivity.unwrap()[2], 1.0 / 3.0, 1e-12);
    }

    #[test]
    fn a_share_by_mass_is_less_by_volume() {
        // 30 % by mass of glass in polyamide.
        let v = by_volume(0.3, [2540.0, 1140.0]);
        assert!((v - 0.161).abs() < 1e-3, "{v}");
        assert!(Inclusions {
            share: 1.0,
            slender: 5.0
        }
        .mixed(&resin(), &glass())
        .is_none());
    }
}
