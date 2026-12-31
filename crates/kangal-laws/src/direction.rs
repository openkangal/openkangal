// SPDX-License-Identifier: AGPL-3.0-or-later
//! Metal that yields earlier in one direction than in another (Hill 1948),
//! in the axes of the material: rolled plates, pressed sections, prints. A
//! step has one unknown, the plastic strain it adds. Design:
//! `docs/design/special-laws.md`, "Yield by direction".

use crate::six::{add_outer, elastic, inverse, times, work, Matrix, Six};
use crate::{positive, Flow, Moduli};
use kangal_fe::nonlinear::point::{About, Number, PointAnswer, PointFault, PointLaw, PointStep};

#[derive(Clone, Debug, PartialEq)]
pub struct ByDirection {
    pub moduli: Moduli,
    /// The curve all ratios are measured by.
    pub flow: Flow,
    /// The yield stress pulled along each axis over that of the curve; for a
    /// shear `yz xz xy` the square root of 3 times the yield stress over it.
    /// All 1: the same in every direction.
    pub ratios: Six,
}

const fn strain(name: &'static str) -> Number {
    Number { name, unit: "" }
}

const NUMBERS: [Number; 7] = [
    strain("plastic strain xx"),
    strain("plastic strain yy"),
    strain("plastic strain zz"),
    strain("plastic strain yz"),
    strain("plastic strain xz"),
    strain("plastic strain xy"),
    strain("equivalent plastic strain"),
];
const GATHERED: usize = 6;

impl ByDirection {
    /// The ratios of a sheet in x and y from how it narrows when pulled: the
    /// strain across over that through the thickness, along x, at 45 degrees
    /// and along y. The curve is that along x. Shears through the thickness
    /// are as without a direction.
    pub fn ratios_of_sheet([along, slanted, across]: [f64; 3]) -> Six {
        // G + H = 1 for the pull along x.
        let g = 1.0 / (1.0 + along);
        let h = along * g;
        let f = h / across;
        let n = (slanted + 0.5) * (f + g);
        let ratio = |v: f64| 1.0 / v.sqrt();
        [
            1.0,
            ratio(f + h),
            ratio(f + g),
            1.0,
            1.0,
            ratio(2.0 / 3.0 * n),
        ]
    }

    /// `F G H L M N`.
    fn hill(&self) -> Six {
        let [x, y, z, yz, xz, xy] = self.ratios.map(|r| 1.0 / (r * r));
        [
            0.5 * (y + z - x),
            0.5 * (z + x - y),
            0.5 * (x + y - z),
            1.5 * yz,
            1.5 * xz,
            1.5 * xy,
        ]
    }

    /// The square of the equivalent stress is `sᵀ P s`.
    fn form(&self) -> Matrix {
        let [f, g, h, l, m, n] = self.hill();
        let mut p = [[0.0; 6]; 6];
        p[0][..3].copy_from_slice(&[g + h, -h, -g]);
        p[1][..3].copy_from_slice(&[-h, f + h, -f]);
        p[2][..3].copy_from_slice(&[-g, -f, f + g]);
        (p[3][3], p[4][4], p[5][5]) = (2.0 * l, 2.0 * m, 2.0 * n);
        p
    }

    /// The strain a stress takes.
    fn compliance(&self) -> Matrix {
        // The stiffness of a body alike in all directions has one always.
        inverse(&elastic(self.moduli.shear, self.moduli.bulk)).unwrap_or([[0.0; 6]; 6])
    }
}

/// `a + factor b`.
fn plus(a: &Matrix, factor: f64, b: &Matrix) -> Matrix {
    std::array::from_fn(|i| std::array::from_fn(|j| a[i][j] + factor * b[i][j]))
}

const LOST: PointFault = PointFault::Failed("its yield by direction finds no balance");
const ROUNDS: usize = 100;

impl PointLaw for ByDirection {
    fn about(&self) -> About {
        About {
            numbers: &NUMBERS,
            shear: self.moduli.shear,
            bulk: self.moduli.bulk,
            shares_volume: true,
            needs_time: false,
            symmetric: true,
            stiffens: false,
            lets_go: None,
        }
    }

    fn fault(&self) -> Option<&'static str> {
        if !self.flow.is_usable() {
            return Some("the first yield stress of its law by direction is not above zero, or its curve falls");
        }
        if !positive(&self.ratios) {
            return Some("a ratio of its yield by direction is not above zero");
        }
        let [f, g, h, ..] = self.hill();
        let opens = f * g + g * h + h * f <= 0.0;
        opens.then_some("the ratios of its yield by direction are so far apart that it would never yield some way")
    }

    fn answer(
        &self,
        step: &PointStep,
        kept: &[f64],
        keeps: &mut [f64],
    ) -> Result<PointAnswer, PointFault> {
        let own: Six = std::array::from_fn(|k| step.strain[k] - kept[k]);
        let gathered = kept[GATHERED];
        let stiffness = elastic(self.moduli.shear, self.moduli.bulk);
        let form = self.form();
        let size = |s: &Six| work(s, &times(&form, s)).max(0.0).sqrt();
        let trial = times(&stiffness, &own);
        let now = self.flow.at(gathered)[0];
        if size(&trial) <= now {
            return Ok(PointAnswer {
                stress: trial,
                slope: step.slope.then_some(stiffness),
                stored: 0.5 * work(&trial, &own),
                lost: 0.0,
                flowed: 0.0,
                crept: 0.0,
            });
        }
        let soft = self.compliance();
        // The stress when the step adds `d`, and the matrix that gives it.
        let at = |d: f64| -> Option<(Six, Matrix, [f64; 2])> {
            let yields = self.flow.at(gathered + d);
            let matrix = inverse(&plus(&soft, d / yields[0], &form))?;
            Some((times(&matrix, &own), matrix, yields))
        };
        let (mut low, mut high) = (0.0, now / self.moduli.shear);
        while {
            let (s, _, [y, _]) = at(high).ok_or(LOST)?;
            size(&s) > y
        } {
            low = high;
            high *= 2.0;
            if !high.is_finite() {
                return Err(LOST);
            }
        }
        let mut d = low;
        let mut found = None;
        for _ in 0..ROUNDS {
            let (s, matrix, [y, hard]) = at(d).ok_or(LOST)?;
            let f = size(&s);
            let rest = f - y;
            if rest.abs() <= 1e-12 * now || high - low <= 1e-15 * high {
                found = Some((s, f, hard));
                break;
            }
            if rest > 0.0 {
                low = d;
            } else {
                high = d;
            }
            let pull = times(&form, &s);
            let falls = work(&pull, &times(&matrix, &pull)) / f * (1.0 / y - d * hard / (y * y));
            let next = d + rest / (falls + hard);
            d = match next > low && next < high {
                true => next,
                false => 0.5 * (low + high),
            };
        }
        let (stress, f, hard) = found.ok_or(LOST)?;
        let flow = times(&form, &stress).map(|v| v / f);
        for k in 0..6 {
            keeps[k] = kept[k] + d * flow[k];
        }
        keeps[GATHERED] = gathered + d;
        let slope = match step.slope {
            true => {
                let mut bent = plus(&soft, d / f, &form);
                add_outer(&mut bent, -d / f, &flow, &flow);
                let mut x = inverse(&bent).ok_or(LOST)?;
                let along = times(&x, &flow);
                let below = work(&flow, &along) + hard;
                add_outer(&mut x, -1.0 / below, &along, &along);
                Some(x)
            }
            false => None,
        };
        let left: Six = std::array::from_fn(|k| own[k] - d * flow[k]);
        Ok(PointAnswer {
            stress,
            slope,
            stored: 0.5 * work(&stress, &left),
            lost: d * work(&stress, &flow),
            flowed: d,
            crept: 0.0,
        })
    }
}
