// SPDX-License-Identifier: AGPL-3.0-or-later
//! Points Repetition: several points on a curve, or from X/Y/Z formulas of an
//! index parameter (docs/design/curve-laws.md).

use super::*;
use crate::reference::{CurveMeasure, PointDef};

/// The most points a repetition makes.
pub const MAX_INSTANCES: u32 = 2000;

/// How a repetition places its points.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum RepetitionMode {
    /// Evenly along a curve (Points Repetition).
    #[default]
    OnCurve,
    /// A formula point, `t` running over a range.
    Formula,
}

impl RepetitionMode {
    pub const LABELS: &'static [&'static str] = &["opt_rep_curve", "opt_rep_formula"];
}

/// Points Repetition: several points as one point result, which a Spline
/// takes all at once.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PointRepetition {
    pub mode: RepetitionMode,
    /// On curve: the curve.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub curve: Option<Reference>,
    /// On curve: from the curve's end.
    pub reversed: bool,
    /// On curve: points at both ends too (With end points).
    pub with_ends: bool,
    /// The number of points between the ends (On curve) or in all
    /// (Formula); parameter `Instances`.
    pub count: u32,
    /// On curve: a point every so many mm from the first end on, as many as
    /// the curve holds, in place of `count`; parameter `Spacing`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spacing: Option<f64>,
    pub formal: FormalKind,
    /// The range of `t`; parameters `First` and `Last`.
    pub first: f64,
    pub last: f64,
    /// A point at `last` too (not for a closed shape, where it repeats the
    /// first).
    pub include_last: bool,
    pub x: LawExpr,
    pub y: LawExpr,
    pub z: LawExpr,
}

impl Default for PointRepetition {
    fn default() -> PointRepetition {
        PointRepetition {
            mode: RepetitionMode::OnCurve,
            curve: None,
            reversed: false,
            with_ends: false,
            count: 10,
            spacing: None,
            formal: FormalKind::Angle,
            first: 0.0,
            last: TAU,
            include_last: false,
            x: LawExpr::default(),
            y: LawExpr::default(),
            z: LawExpr::default(),
        }
    }
}

impl PointRepetition {
    pub fn references(&self) -> impl Iterator<Item = FeatureId> + '_ {
        self.curve.iter().flat_map(|r| r.features())
    }

    pub fn references_mut(&mut self) -> impl Iterator<Item = &mut Reference> {
        self.curve.iter_mut()
    }

    /// The formula point at each `t`.
    fn formula_points(&self) -> Result<Vec<DVec3>, Failure> {
        let n = self.count;
        let spans = if self.include_last {
            n.saturating_sub(1).max(1)
        } else {
            n
        };
        let xyz = [&self.x, &self.y, &self.z]
            .iter()
            .map(|e| e.compile(self.formal, ParamKind::Length))
            .collect::<Result<Vec<_>, _>>()
            .map_err(formula_failed)?;
        (0..n)
            .map(|i| {
                let t = self.first + (self.last - self.first) * f64::from(i) / f64::from(spans);
                let v = |k: usize| xyz[k].at(t).map_err(formula_failed);
                Ok(DVec3::new(v(0)?, v(1)?, v(2)?))
            })
            .collect()
    }

    /// On curve: the share of the curve's length each point is at.
    fn fractions(&self, chain: &Chain) -> Result<Vec<f64>, Failure> {
        let closed = chain.closed();
        let turned = |f: f64| if self.reversed { 1.0 - f } else { f };
        if let Some(step) = self.spacing {
            let total = chain.length();
            if !(step.is_finite() && step > kangal_kernel::tol::LINEAR) {
                return Err("err_rep_spacing".into());
            }
            let slack = kangal_kernel::tol::LINEAR;
            let last = ((total + slack) / step).floor();
            if last > f64::from(MAX_INSTANCES) {
                return Err("err_rep_count".into());
            }
            // Round a closed curve the place at its whole length is the first.
            let first = u32::from(!closed && !self.with_ends);
            let shares: Vec<f64> = (first..=last as u32)
                .map(|i| (f64::from(i) * step / total).min(1.0))
                .filter(|f| !closed || total * (1.0 - f) > slack)
                .map(turned)
                .collect();
            if shares.is_empty() {
                return Err("err_rep_spacing_long".into());
            }
            return Ok(shares);
        }
        let n = self.count;
        // A closed curve has no ends: the points go round it.
        let shares: Vec<f64> = if closed {
            (0..n).map(|i| f64::from(i) / f64::from(n)).collect()
        } else {
            let inner = (1..=n).map(|i| f64::from(i) / f64::from(n + 1));
            if self.with_ends {
                std::iter::once(0.0).chain(inner).chain([1.0]).collect()
            } else {
                inner.collect()
            }
        };
        Ok(shares.into_iter().map(turned).collect())
    }

    /// On curve: a point on the curve for each place, for the planes square
    /// to the curve there (Create normal planes).
    pub fn places(
        &self,
        doc: &Document,
        built: &Build,
        body_of: BodyOf,
    ) -> Result<Vec<PointDef>, Failure> {
        let curve = self.curve.as_ref().ok_or("err_gsd_missing")?;
        let chain = Chain::gather(doc, built, body_of, curve)?;
        Ok(self
            .fractions(&chain)?
            .into_iter()
            .map(|ratio| PointDef::OnCurve {
                curve: curve.clone(),
                measure: CurveMeasure::Ratio,
                distance: 0.0,
                ratio,
                reversed: false,
            })
            .collect())
    }

    pub fn points(
        &self,
        doc: &Document,
        built: &Build,
        body_of: BodyOf,
    ) -> Result<Vec<DVec3>, Failure> {
        if self.count < 1 || self.count > MAX_INSTANCES {
            return Err("err_rep_count".into());
        }
        match self.mode {
            RepetitionMode::Formula => self.formula_points(),
            RepetitionMode::OnCurve => {
                let curve = self.curve.as_ref().ok_or("err_gsd_missing")?;
                let chain = Chain::gather(doc, built, body_of, curve)?;
                let total = chain.length();
                Ok(self
                    .fractions(&chain)?
                    .into_iter()
                    .map(|f| chain.at(f * total).0)
                    .collect())
            }
        }
    }
}

/// The wireframe result of a repetition.
pub fn repetition(
    doc: &Document,
    built: &Build,
    def: &PointRepetition,
    feature: FeatureId,
    body_of: BodyOf,
) -> Result<Body, Failure> {
    let points = def.points(doc, built, body_of)?;
    wf::point_body(feature, &points)
}
