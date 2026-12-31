// SPDX-License-Identifier: AGPL-3.0-or-later
//! S-N curves as the damage count needs them: straight pieces on logarithmic
//! scales, with a rule above the first and below the last point
//! (docs/design/fatigue.md, "S-N curves").

use crate::error::{positive, FatigueError};
use kangal_matdata::curve::AfterLast;
use kangal_matdata::{DataError, Material, Property, SnCurves};

/// What cycles below the last point of the curve do.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Below {
    /// What the curve itself says: no damage below an endurance limit.
    #[default]
    AsCurve,
    /// No damage.
    NoDamage,
    /// The last slope goes on: Miner's rule in its elementary form, on the
    /// safe side.
    SameSlope,
    /// The flatter slope `2 k - 1` after the last slope `k` (Haibach): small
    /// cycles do damage once larger ones have opened a crack.
    Flatter,
}

/// Cycles to failure over stress amplitude, for one stress ratio.
#[derive(Clone, Debug, PartialEq)]
pub struct SnCurve {
    /// `[cycles, stress amplitude in MPa]`: cycles rise, stresses fall.
    pub points: Vec<[f64; 2]>,
    /// Lowest over highest stress of the tests; `None`: the curve holds for
    /// every one.
    pub stress_ratio: Option<f64>,
    /// Whether the last point is an endurance limit.
    pub limit: bool,
    /// Made from the tensile strength, not from tests.
    pub estimated: bool,
}

impl SnCurve {
    /// A curve through points of a table.
    pub fn table(points: Vec<[f64; 2]>, stress_ratio: Option<f64>, limit: bool) -> SnCurve {
        SnCurve {
            points,
            stress_ratio,
            limit,
            estimated: false,
        }
    }

    /// The straight line of slope `k` that ends at the endurance limit
    /// `amplitude` at `cycles`: `N = cycles (amplitude / S)^k`.
    pub fn slope(
        amplitude: f64,
        cycles: f64,
        k: f64,
        stress_ratio: Option<f64>,
    ) -> Result<SnCurve, FatigueError> {
        positive(amplitude, "the endurance limit")?;
        positive(k, "the slope of the S-N curve")?;
        if !(cycles.is_finite() && cycles > FIRST) {
            return Err(FatigueError::BadInput(
                "more than 1000 cycles at the endurance limit",
            ));
        }
        let top = amplitude * (cycles / FIRST).powf(1.0 / k);
        Ok(Self::table(
            vec![[FIRST, top], [cycles, amplitude]],
            stress_ratio,
            true,
        ))
    }

    /// The curve of `material` at `t` kelvin.
    pub fn of(material: &Material, t: f64) -> Result<SnCurve, FatigueError> {
        let curves = (material.sn_curve.as_ref())
            .ok_or_else(|| DataError::NotGiven.of(Property::SnCurve))?;
        Self::read(curves, t)
    }

    /// Those of `material` at other stress ratios, for
    /// [`crate::MeanStress::Curves`]; those whose tests do not reach `t` are
    /// left out.
    pub fn others_of(material: &Material, t: f64) -> Result<Vec<SnCurve>, FatigueError> {
        let reach = |c: &&SnCurves| {
            let read = c.amplitudes_at(t);
            !matches!(read, Err(DataError::OutsideTable { .. }))
        };
        let others = material.sn_other_ratios.iter().filter(reach);
        others.map(|c| Self::read(c, t)).collect()
    }

    fn read(curves: &SnCurves, t: f64) -> Result<SnCurve, FatigueError> {
        let points = (curves.amplitudes_at(t)).map_err(|e| e.of(Property::SnCurve))?;
        Ok(Self::table(
            points,
            curves.stress_ratio,
            curves.after_last == AfterLast::Endless,
        ))
    }

    pub(crate) fn check(&self) -> Result<(), FatigueError> {
        let bad = |p: &[f64; 2]| p.iter().any(|v| !(v.is_finite() && *v > 0.0));
        if self.points.len() < 2 || self.points.iter().any(bad) {
            return Err(FatigueError::BadInput(
                "two or more points above zero on the S-N curve",
            ));
        }
        if (self.points.windows(2)).any(|w| w[1][0] <= w[0][0] || w[1][1] > w[0][1]) {
            return Err(FatigueError::BadInput(
                "an S-N curve with rising cycles and falling stresses",
            ));
        }
        if self.points[0][1] <= self.points[self.points.len() - 1][1] {
            return Err(FatigueError::BadInput("an S-N curve that falls"));
        }
        if (self.stress_ratio).is_some_and(|r| !(r.is_finite() && r < 1.0)) {
            return Err(FatigueError::BadInput(
                "a stress ratio of the S-N curve below 1",
            ));
        }
        Ok(())
    }

    /// The mean stress over the amplitude in the tests of the curve.
    pub(crate) fn mean_over_amplitude(&self) -> f64 {
        self.stress_ratio.map_or(0.0, |r| (1.0 + r) / (1.0 - r))
    }

    /// Whether the material does not say what holds below the last point.
    pub(crate) fn ends_open(&self) -> bool {
        !self.limit
    }
}

/// Where a curve given by its slope starts; above it the slope goes on.
const FIRST: f64 = 1e3;
