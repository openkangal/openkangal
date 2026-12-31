// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a mixture is made of, and what it is as a whole.

use crate::tensor::{inverse, sum, times, turned, turned_vector, FACTOR, PAIRS};
use crate::tensor::{Matrix3, Matrix6, Vector6};

/// The nine constants along the axes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Constants {
    /// Along 1, 2 and 3, MPa.
    pub young: [f64; 3],
    /// `23, 13, 12`: how much it gets thinner along the second under a pull
    /// along the first, over how much longer it gets.
    pub poisson: [f64; 3],
    /// `23, 13, 12`, MPa.
    pub shear: [f64; 3],
}

impl Constants {
    /// The same in every direction.
    pub fn even(young: f64, poisson: f64) -> Constants {
        Constants {
            young: [young; 3],
            poisson: [poisson; 3],
            shear: [0.5 * young / (1.0 + poisson); 3],
        }
    }

    /// The same all round axis 1: `E1, E2, n12, G12, G23`.
    pub fn round([e1, e2, n12, g12, g23]: [f64; 5]) -> Constants {
        Constants {
            young: [e1, e2, e2],
            poisson: [0.5 * e2 / g23 - 1.0, n12, n12],
            shear: [g23, g12, g12],
        }
    }

    /// `E1, E2, n12, G12, G23`.
    pub fn five(&self) -> [f64; 5] {
        let [g23, _, g12] = self.shear;
        [self.young[0], self.young[1], self.poisson[2], g12, g23]
    }

    fn compliance(&self) -> Matrix6 {
        let (e, n, g) = (self.young, self.poisson, self.shear);
        let mut s = [[0.0; 6]; 6];
        for i in 0..3 {
            s[i][i] = 1.0 / e[i];
            // Twice the angle over the root of two, squared.
            s[i + 3][i + 3] = 0.5 / g[i];
        }
        for (a, b, v) in [
            (1, 2, n[0] / e[1]),
            (0, 2, n[1] / e[0]),
            (0, 1, n[2] / e[0]),
        ] {
            (s[a][b], s[b][a]) = (-v, -v);
        }
        s
    }

    /// None: these constants give a body that would do work by itself.
    pub fn stiffness(&self) -> Option<Matrix6> {
        let plain = self.young.iter().chain(&self.shear);
        if !plain.into_iter().all(|v| *v > 0.0 && v.is_finite()) {
            return None;
        }
        let c = inverse(&self.compliance())?;
        is_definite(&c).then_some(c)
    }

    /// Those of a stiffness; what couples pulls with shears is left out.
    pub fn of(stiffness: &Matrix6) -> Option<Constants> {
        let s = inverse(stiffness)?;
        let along = |i: usize, j: usize| -s[j][i] / s[i][i];
        let out = Constants {
            young: [0, 1, 2].map(|i| 1.0 / s[i][i]),
            poisson: [along(1, 2), along(0, 2), along(0, 1)],
            shear: [3, 4, 5].map(|i| 0.5 / s[i][i]),
        };
        let all = out.young.iter().chain(&out.shear);
        let is_sound = all.into_iter().all(|v| *v > 0.0 && v.is_finite());
        is_sound.then_some(out)
    }
}

/// By the pivots of the elimination without exchange.
fn is_definite(m: &Matrix6) -> bool {
    let mut a = *m;
    for c in 0..6 {
        let is_above = a[c][c] > 0.0;
        if !is_above {
            return false;
        }
        for r in c + 1..6 {
            let by = a[r][c] / a[c][c];
            for k in c..6 {
                a[r][k] -= by * a[c][k];
            }
        }
    }
    true
}

/// An even material with directions.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stuff {
    /// In the order `11 22 33 23 13 12`, with the root of two on shear.
    pub stiffness: Matrix6,
    /// The strain of one kelvin, in the same order; none: not known.
    pub growth: Option<[f64; 6]>,
    /// Along 1, 2 and 3, W/(m K); none: not known.
    pub conductivity: Option<[f64; 3]>,
    /// kg/m³.
    pub density: f64,
}

impl Stuff {
    /// None: the constants are none of a real body.
    pub fn new(constants: &Constants, density: f64) -> Option<Stuff> {
        Some(Stuff {
            stiffness: constants.stiffness()?,
            growth: None,
            conductivity: None,
            density,
        })
    }

    /// Growth along 1, 2 and 3, 1/K.
    pub fn growing(self, along: Option<[f64; 3]>) -> Stuff {
        let growth = along.map(|[a, b, c]| [a, b, c, 0.0, 0.0, 0.0]);
        Stuff { growth, ..self }
    }

    pub fn conducting(self, conductivity: Option<[f64; 3]>) -> Stuff {
        Stuff {
            conductivity,
            ..self
        }
    }

    pub fn constants(&self) -> Option<Constants> {
        Constants::of(&self.stiffness)
    }

    /// The growth along the axes.
    pub fn grows(&self) -> Option<[f64; 3]> {
        self.growth.map(|[a, b, c, ..]| [a, b, c])
    }

    /// The stiffness in the order `11 22 33 23 13 12` with shear strains as
    /// angles, as an engine takes it.
    pub fn by_angles(&self) -> Matrix6 {
        let mut out = self.stiffness;
        for (r, row) in out.iter_mut().enumerate() {
            for (c, v) in row.iter_mut().enumerate() {
                *v /= FACTOR[r] * FACTOR[c];
            }
        }
        out
    }

    /// Bulk and shear stiffness of a stuff that is the same in every
    /// direction, or their nearest.
    pub fn even_parts(&self) -> [f64; 2] {
        parts(&self.stiffness)
    }

    /// The stress that holds back the growth of one kelvin.
    pub(crate) fn held(&self) -> Option<Vector6> {
        Some(times(&self.stiffness, &self.growth?))
    }

    pub(crate) fn turned(&self, turn: &Matrix3) -> Stuff {
        let across =
            |k: [f64; 3]| [0, 1, 2].map(|i| (0..3).map(|p| turn[i][p] * turn[i][p] * k[p]).sum());
        Stuff {
            stiffness: turned(&self.stiffness, turn),
            growth: self.growth.map(|v| turned_vector(&v, turn)),
            conductivity: self.conductivity.map(across),
            density: self.density,
        }
    }

    /// Side by side, all with the same strain and the same slope of
    /// temperature: shares that make 1.
    pub(crate) fn beside(parts: &[(f64, Stuff)]) -> Option<Stuff> {
        let mut stiffness = [[0.0; 6]; 6];
        let mut held = Some([0.0; 6]);
        let mut conductivity = Some([0.0; 3]);
        let mut density = 0.0;
        for (share, own) in parts {
            stiffness = sum(1.0, &stiffness, *share, &own.stiffness);
            held = held.zip(own.held()).map(|(mut all, one)| {
                all.iter_mut().zip(one).for_each(|(a, o)| *a += share * o);
                all
            });
            conductivity = conductivity
                .zip(own.conductivity)
                .map(|(all, one)| [0, 1, 2].map(|i| all[i] + share * one[i]));
            density += share * own.density;
        }
        let soft = inverse(&stiffness)?;
        Some(Stuff {
            stiffness,
            growth: held.map(|b| times(&soft, &b)),
            conductivity,
            density,
        })
    }
}

/// The growth of two stuffs in any shape whose stiffness as a `whole` is known
/// (Levin 1967): exact, from the constants of both. `whole` is written with
/// angles for the shear strains. None: a growth is not known, or both are
/// equally stiff.
pub fn growth_of_two(whole: &Matrix6, [one, other]: [&Stuff; 2]) -> Option<[f64; 6]> {
    let (a, b) = (one.growth?, other.growth?);
    let mut stiffness = *whole;
    for (r, row) in stiffness.iter_mut().enumerate() {
        for (c, v) in row.iter_mut().enumerate() {
            *v *= FACTOR[r] * FACTOR[c];
        }
    }
    let soft = inverse(&one.stiffness)?;
    let apart = sum(1.0, &inverse(&other.stiffness)?, -1.0, &soft);
    let more = [0, 1, 2, 3, 4, 5].map(|i| b[i] - a[i]);
    let more = times(&inverse(&apart)?, &more);
    let more = times(&sum(1.0, &inverse(&stiffness)?, -1.0, &soft), &more);
    Some([0, 1, 2, 3, 4, 5].map(|i| a[i] + more[i]))
}

/// `K` and `G` of the nearest stiffness without directions.
pub(crate) fn parts(c: &Matrix6) -> [f64; 2] {
    let bulk: f64 = (0..3).map(|i| c[i][..3].iter().sum::<f64>()).sum::<f64>() / 9.0;
    let trace: f64 = (0..PAIRS.len()).map(|i| c[i][i]).sum();
    // The trace of an even stiffness is 3 K + 10 G.
    [bulk, (trace - 3.0 * bulk) / 10.0]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn two_stuffs_grow_as_their_stiffness_says() {
        use crate::inclusion::tests::{glass, mixed, near, resin};
        for slender in [1.0, 20.0, f64::INFINITY] {
            let own = mixed(slender);
            let got = growth_of_two(&own.by_angles(), [&resin(), &glass()]).unwrap();
            for (got, want) in got.iter().zip(own.grows().unwrap()) {
                near(*got, want, 1e-8);
            }
        }
        assert!(growth_of_two(&resin().by_angles(), [&resin(), &resin()]).is_none());
    }

    #[test]
    fn constants_go_there_and_back() {
        let own = Constants::round([230_000.0, 15_000.0, 0.2, 20_000.0, 5800.0]);
        let c = own.stiffness().unwrap();
        let back = Constants::of(&c).unwrap();
        for (a, b) in back.five().iter().zip(own.five()) {
            assert!((a / b - 1.0).abs() < 1e-12);
        }
        let even = Constants::even(3000.0, 0.35).stiffness().unwrap();
        let [k, g] = parts(&even);
        assert!((k / (3000.0 / 0.9) - 1.0).abs() < 1e-12);
        assert!((g / (3000.0 / 2.7) - 1.0).abs() < 1e-12);
        // A Poisson's ratio no body has.
        assert!(Constants::even(3000.0, 0.6).stiffness().is_none());
        assert!(Constants::round([1000.0, 1000.0, 0.2, 400.0, 200.0])
            .stiffness()
            .is_none());
    }
}
