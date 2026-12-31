// SPDX-License-Identifier: AGPL-3.0-or-later
//! How much of the life of a weld its loads use at one place of the toe:
//! across the weld and by shear along it (docs/design/weld-fatigue.md).

use super::{Acting, Toe, Weld};
use crate::case::{compute, FatigueCase};
use crate::error::FatigueError;
use crate::loading::Loading;
use crate::measure::Measure;
use crate::safety::{factor_below, SEARCHED};
use crate::strength::Strength;

/// The weld and its loads; the same all along the toe.
#[derive(Clone, Debug)]
pub struct Along {
    /// The class for stress across the weld; the rest counts for both.
    pub weld: Weld,
    /// The class for shear along it; `None`: shear is not looked at.
    pub shear: Option<f64>,
    pub loading: Loading,
    /// Multiplies the stresses: plates that do not lie in line.
    pub raised: f64,
    pub wanted: f64,
}

/// One place of the toe.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Judged {
    /// The largest stress range across the weld, MPa.
    pub range: f64,
    /// Of the life, after the wanted repeats.
    pub by_normal: f64,
    pub by_shear: f64,
}

impl Judged {
    /// Both together, by the sum.
    pub fn used(&self) -> f64 {
        self.by_normal + self.by_shear
    }
}

impl Along {
    /// Judges `toe` with its structural stress under each load case.
    pub fn judge(&self, toe: &Toe, stresses: &[[f64; 6]]) -> Result<Judged, FatigueError> {
        self.at(toe, stresses, 1.0)
    }

    /// How many times larger the loads may be until the wanted life is just
    /// reached there.
    pub fn reserve(&self, toe: &Toe, stresses: &[[f64; 6]]) -> Result<f64, FatigueError> {
        let own = self.reserve_below(SEARCHED.1, toe, stresses)?;
        Ok(own.unwrap_or(f64::INFINITY))
    }

    /// The same where only a reserve smaller than `most` matters, for the
    /// least of many places; `None`: it is not smaller.
    pub fn reserve_below(
        &self,
        most: f64,
        toe: &Toe,
        stresses: &[[f64; 6]],
    ) -> Result<Option<f64>, FatigueError> {
        self.at(toe, stresses, 1.0)?;
        let used = |scale: f64| {
            let own = self.at(toe, stresses, scale);
            own.map_or(f64::INFINITY, |j| j.used())
        };
        Ok(factor_below(most.min(SEARCHED.1), 1.0, used))
    }

    fn at(&self, toe: &Toe, stresses: &[[f64; 6]], scale: f64) -> Result<Judged, FatigueError> {
        let across = self.share(Measure::Direction(toe.across), self.weld, stresses, scale)?;
        let shear = |class| {
            let weld = Weld {
                class,
                acting: Acting::Shear,
                ..self.weld
            };
            let measure = Measure::ShearAlong {
                across: toe.across,
                along: toe.along,
            };
            Ok::<_, FatigueError>(self.share(measure, weld, stresses, scale)?.0)
        };
        Ok(Judged {
            range: across.1,
            by_normal: across.0,
            by_shear: self.shear.map(shear).transpose()?.unwrap_or(0.0),
        })
    }

    /// The share of the life by `measure`, and its largest range.
    fn share(
        &self,
        measure: Measure,
        weld: Weld,
        stresses: &[[f64; 6]],
        scale: f64,
    ) -> Result<(f64, f64), FatigueError> {
        let fields = stresses.iter().map(std::slice::from_ref).collect();
        let case = FatigueCase {
            measure,
            scale: scale * self.raised,
            wanted: self.wanted,
            ..FatigueCase::combined(
                fields,
                self.loading.clone(),
                Strength::Stress(weld.strength()?),
            )
        };
        let r = compute(&case, &mut |_| true)?;
        Ok((r.damage[0], r.cycle[0].range()))
    }
}
