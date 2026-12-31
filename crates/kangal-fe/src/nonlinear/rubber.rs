// SPDX-License-Identifier: AGPL-3.0-or-later
//! Rubber: energy, stress and stiffness of the part of the strain that keeps
//! the volume, as derivatives with respect to `C = Fᵀ F`. Laws in the
//! invariants (Mooney 1940, Rivlin 1948, Yeoh 1993) and in the stretches
//! (Ogden 1972). Design: `docs/design/nonlinear.md`, "Materials".

use super::cords::Cords;
use super::logstrain::LogStrain;
use super::plastic::Memory;
use super::softening::Softening;
use super::tensor::{column, det, inverse, product, M3, M6, ONE, PAIRS, V6};

/// The energy of rubber per volume, without its change of volume: the sum of
/// both kinds of terms. MPa.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Rubber {
    /// `c10 (I1 - 3) + c01 (I2 - 3) + c20 (I1 - 3)^2 + c30 (I1 - 3)^3`. The
    /// first alone is the law of Neo-Hooke, the first two that of Mooney and
    /// Rivlin, all but the second that of Yeoh.
    pub c10: f64,
    pub c01: f64,
    pub c20: f64,
    pub c30: f64,
    /// `[m, a]` each: `m / a (l1^a + l2^a + l3^a - 3)` of the stretches. The
    /// shear modulus is half the sum of `m a`.
    pub ogden: Vec<[f64; 2]>,
    /// It is softer after its first pull; the cords are not.
    pub softens: Option<Softening>,
    pub cords: Vec<Cords>,
}

impl Rubber {
    pub fn mooney(c10: f64, c01: f64) -> Rubber {
        Rubber {
            c10,
            c01,
            ..Rubber::default()
        }
    }

    /// The shear modulus without strain.
    pub fn shear(&self) -> f64 {
        let ogden: f64 = self.ogden.iter().map(|[m, a]| m * a).sum();
        2.0 * (self.c10 + self.c01) + 0.5 * ogden
    }

    pub(super) fn is_usable(&self) -> bool {
        let shear = self.shear();
        let finite = |v: f64| v.is_finite();
        let terms = |[m, a]: &[f64; 2]| finite(*m) && finite(*a) && *a != 0.0;
        shear > 0.0
            && finite(shear)
            && finite(self.c20)
            && finite(self.c30)
            && self.ogden.iter().all(terms)
            && self.softens.is_none_or(|s| s.is_usable())
            && self.cords.iter().all(Cords::is_usable)
    }

    /// The answer to `C` of a point that remembers `before`, and what it
    /// remembers then: its largest energy, and the heat of its softening.
    pub(super) fn remembered(&self, c: &M3, stressed: bool, before: &Memory) -> (Pulled, Memory) {
        let mut out = self.answer(c, stressed);
        let mut after = *before;
        if let Some(softens) = &self.softens {
            let [most, lost] = softens.soften(&mut out, before.stress);
            after.stress = most;
            after.work += lost;
        }
        for cords in &self.cords {
            cords.add(c, &mut out);
        }
        (out, after)
    }

    /// The answer of the rubber alone, pulled for the first time; without
    /// `stressed` the terms in the stretches leave out the part of the
    /// stiffness that comes from the stress itself.
    fn answer(&self, c: &M3, stressed: bool) -> Pulled {
        let mut out = in_invariants(c, self);
        if !self.ogden.is_empty() {
            let own = in_stretches(c, &self.ogden, stressed);
            out.energy += own.energy;
            (0..6).for_each(|k| out.stress[k] += own.stress[k]);
            for (row, own) in out.stiffness.iter_mut().zip(&own.stiffness) {
                row.iter_mut().zip(own).for_each(|(v, w)| *v += w);
            }
        }
        out
    }
}

/// Energy per volume, second Piola-Kirchhoff stress and its change with
/// Green's strain.
pub(super) struct Pulled {
    pub energy: f64,
    pub stress: V6,
    pub stiffness: M6,
}

/// Ogden's terms on the logarithmic strain, whose axes are those of the
/// stretches.
fn in_stretches(c: &M3, terms: &[[f64; 2]], stressed: bool) -> Pulled {
    let log = LogStrain::new(c);
    let e = log.own();
    let mean = (e[0] + e[1] + e[2]) / 3.0;
    let (mut energy, mut stress, mut d) = (0.0, [0.0; 6], [[0.0; 6]; 6]);
    for &[m, a] in terms {
        let powers = e.map(|e| (a * (e - mean)).exp());
        let middle = (powers[0] + powers[1] + powers[2]) / 3.0;
        energy += 3.0 * m / a * (middle - 1.0);
        for i in 0..3 {
            stress[i] += m * (powers[i] - middle);
            for j in 0..3 {
                let own = if i == j { powers[i] } else { 0.0 };
                d[i][j] += m * a * (own - (powers[i] + powers[j] - middle) / 3.0);
            }
        }
    }
    // Shear turns the axes: the stress over the strain between them.
    for (k, &(i, j)) in PAIRS.iter().enumerate().skip(3) {
        let apart = e[i] - e[j];
        let turn = if apart.abs() > 1e-7 {
            (stress[i] - stress[j]) / apart
        } else {
            0.5 * (d[i][i] + d[j][j]) - d[i][j]
        };
        d[k][k] = 0.5 * turn;
    }
    let (stress, stiffness) = log.pulled_own(&stress, d, stressed);
    Pulled {
        energy,
        stress,
        stiffness,
    }
}

fn in_invariants(c: &M3, law: &Rubber) -> Pulled {
    let i3 = det(c);
    let inv = inverse(c, i3);
    let i1 = c[0][0] + c[1][1] + c[2][2];
    let square = product(c, c);
    let i2 = 0.5 * (i1 * i1 - square[0][0] - square[1][1] - square[2][2]);
    let (a, b) = (i3.powf(-1.0 / 3.0), i3.powf(-2.0 / 3.0));
    let (own, back) = (column(c), column(&inv));
    // The derivatives of the invariants with the volume taken out.
    let first: V6 = std::array::from_fn(|k| a * (ONE[k] - i1 / 3.0 * back[k]));
    let slope: V6 = std::array::from_fn(|k| i1 * ONE[k] - own[k]);
    let second: V6 = std::array::from_fn(|k| b * (slope[k] - 2.0 / 3.0 * i2 * back[k]));
    // The derivatives of the energy with the first invariant.
    let over = a * i1 - 3.0;
    let w1 = law.c10 + over * (2.0 * law.c20 + 3.0 * law.c30 * over);
    let w11 = 2.0 * law.c20 + 6.0 * law.c30 * over;
    let around = spread(&inv);
    let unit = spread(&super::tensor::UNIT);
    let mut stiffness = [[0.0; 6]; 6];
    for (r, row) in stiffness.iter_mut().enumerate() {
        for (s, v) in row.iter_mut().enumerate() {
            let d1 = a
                * (i1 / 9.0 * back[r] * back[s] - (back[r] * ONE[s] + ONE[r] * back[s]) / 3.0
                    + i1 / 3.0 * around[r][s]);
            let d2 = b
                * (4.0 / 9.0 * i2 * back[r] * back[s]
                    - 2.0 / 3.0 * (back[r] * slope[s] + slope[r] * back[s])
                    + ONE[r] * ONE[s]
                    - unit[r][s]
                    + 2.0 / 3.0 * i2 * around[r][s]);
            *v = 4.0 * (w1 * d1 + law.c01 * d2 + w11 * first[r] * first[s]);
        }
    }
    Pulled {
        energy: over * (law.c10 + over * (law.c20 + law.c30 * over)) + law.c01 * (b * i2 - 3.0),
        stress: std::array::from_fn(|k| 2.0 * (w1 * first[k] + law.c01 * second[k])),
        stiffness,
    }
}

/// `1/2 (a_ik a_jl + a_il a_jk)`: minus the change of the inverse of a matrix
/// whose inverse is `a`.
pub(super) fn spread(a: &M3) -> M6 {
    PAIRS.map(|(i, j)| PAIRS.map(|(k, l)| 0.5 * (a[i][k] * a[j][l] + a[i][l] * a[j][k])))
}
