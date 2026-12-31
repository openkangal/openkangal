// SPDX-License-Identifier: AGPL-3.0-or-later
//! Laws whose answer lies along the stress an elastic step would give: only
//! its size has to be found.

use crate::six::{add_outer, elastic, equivalent, shape, trace, Matrix, Six};
use crate::Moduli;

/// The stress if the step were elastic, without its mean part.
pub struct Trial {
    pub stress: Six,
    /// After von Mises.
    pub size: f64,
    swell: f64,
}

/// The stress at the end of the step, whole, its slope, and the direction of
/// the flow as a strain of the equivalent size 1.
pub struct Ended {
    pub stress: Six,
    pub slope: Matrix,
    pub flow: Six,
}

impl Trial {
    /// Of a point with the whole strain `strain`, of which `lasting` is not
    /// elastic.
    pub fn new(strain: &Six, lasting: &[f64], moduli: Moduli) -> Trial {
        let elastic: Six = std::array::from_fn(|k| strain[k] - lasting[k]);
        let stress = shape(&elastic, moduli.shear);
        Trial {
            size: equivalent(&stress),
            stress,
            swell: trace(strain),
        }
    }

    /// The answer when `size` is left of it and that changes by `give` with
    /// the size of the trial.
    pub fn ended(&self, size: f64, give: f64, moduli: Moduli) -> Ended {
        let Moduli { shear, bulk } = moduli;
        let part = if self.size > 0.0 {
            size / self.size
        } else {
            1.0
        };
        let pressure = bulk * self.swell;
        let stress =
            std::array::from_fn(|k| part * self.stress[k] + if k < 3 { pressure } else { 0.0 });
        let mut slope = elastic(part * shear, bulk);
        let mut flow = [0.0; 6];
        if self.size > 0.0 {
            // Of the length 1 as a matrix.
            let n: Six = self.stress.map(|s| 1.5f64.sqrt() * s / self.size);
            add_outer(&mut slope, 2.0 * shear * (give - part), &n, &n);
            flow = crate::six::as_strain(&n.map(|v| 1.5f64.sqrt() * v));
        }
        Ended {
            stress,
            slope,
            flow,
        }
    }

    /// The elastic energy when `size` is left of it.
    pub fn energy(&self, size: f64, moduli: Moduli) -> f64 {
        size * size / (6.0 * moduli.shear) + 0.5 * moduli.bulk * self.swell * self.swell
    }
}
