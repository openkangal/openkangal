// SPDX-License-Identifier: AGPL-3.0-or-later
//! The measures an element is judged by, and their warning and error limits
//! with the reasons for the default values.
//!
//! Design: `docs/design/mesh-quality.md`.

use crate::quality::{ElementQuality, QualityError, SCALED_JACOBIAN_TOLERANCE};

/// A measure of an element.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Measure {
    MinDihedral,
    MaxDihedral,
    AspectRatio,
    Shape,
    ScaledJacobian,
    Volume,
    EdgeRatio,
    Condition,
    EdgeToVolume,
    CornerJacobian,
    SizeJump,
    MiddleOffset,
}

/// Which end of a measure is the bad one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BadSide {
    Low,
    High,
}

impl Measure {
    pub const ALL: [Measure; 12] = [
        Measure::MinDihedral,
        Measure::MaxDihedral,
        Measure::AspectRatio,
        Measure::Shape,
        Measure::ScaledJacobian,
        Measure::Volume,
        Measure::EdgeRatio,
        Measure::Condition,
        Measure::EdgeToVolume,
        Measure::CornerJacobian,
        Measure::SizeJump,
        Measure::MiddleOffset,
    ];

    /// The name limits of one's own are stored under; never changed.
    pub fn id(self) -> &'static str {
        match self {
            Measure::MinDihedral => "smallest_angle",
            Measure::MaxDihedral => "largest_angle",
            Measure::AspectRatio => "aspect_ratio",
            Measure::Shape => "shape",
            Measure::ScaledJacobian => "scaled_jacobian",
            Measure::Volume => "volume",
            Measure::EdgeRatio => "edge_ratio",
            Measure::Condition => "condition",
            Measure::EdgeToVolume => "edge_to_volume",
            Measure::CornerJacobian => "corner_jacobian",
            Measure::SizeJump => "size_jump",
            Measure::MiddleOffset => "middle_offset",
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Measure::MinDihedral => "smallest dihedral angle",
            Measure::MaxDihedral => "largest dihedral angle",
            Measure::AspectRatio => "aspect ratio",
            Measure::Shape => "shape",
            Measure::ScaledJacobian => "scaled Jacobian",
            Measure::Volume => "volume",
            Measure::EdgeRatio => "edge ratio",
            Measure::Condition => "condition number",
            Measure::EdgeToVolume => "ratio of edges to volume",
            Measure::CornerJacobian => "corner Jacobian",
            Measure::SizeJump => "size jump to a neighbour",
            Measure::MiddleOffset => "middle node offset",
        }
    }

    /// The unit, empty for a plain number.
    pub fn unit(self) -> &'static str {
        match self {
            Measure::MinDihedral | Measure::MaxDihedral => "°",
            Measure::Volume => "mm³",
            _ => "",
        }
    }

    pub fn bad_side(self) -> BadSide {
        match self {
            Measure::MinDihedral
            | Measure::Shape
            | Measure::ScaledJacobian
            | Measure::Volume
            | Measure::CornerJacobian => BadSide::Low,
            _ => BadSide::High,
        }
    }

    /// The value of an element; `None` where the measure does not apply (the
    /// scaled Jacobian and the middle nodes of a linear tetrahedron).
    pub fn of(self, q: &ElementQuality) -> Option<f64> {
        match self {
            Measure::MinDihedral => Some(q.min_dihedral),
            Measure::MaxDihedral => Some(q.max_dihedral),
            Measure::AspectRatio => Some(q.aspect_ratio),
            Measure::Shape => Some(q.shape),
            Measure::ScaledJacobian => q.scaled_jacobian,
            Measure::Volume => Some(q.volume),
            Measure::EdgeRatio => Some(q.edge_ratio),
            Measure::Condition => Some(q.condition),
            Measure::EdgeToVolume => Some(q.edge_to_volume),
            Measure::CornerJacobian => Some(q.corner_jacobian),
            Measure::SizeJump => Some(q.size_jump),
            Measure::MiddleOffset => q.middle_offset,
        }
    }
}

/// How an element stands against the limits.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum Grade {
    #[default]
    Good,
    Warning,
    Error,
}

/// The limits of one measure. A value at a limit counts as beyond it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Limit {
    pub warning: Option<f64>,
    pub error: Option<f64>,
    /// One element beyond the error limit makes the whole mesh unusable: the
    /// element's equations are wrong, not only inaccurate.
    pub fatal: bool,
    /// It counts for the grade of an element and the verdict. The others are
    /// told only, until limits of one's own are set for them.
    pub judges: bool,
    /// Why the default limits are where they are.
    pub reason: &'static str,
}

/// The limits of every measure, and how many elements may pass them.
#[derive(Clone, Debug, PartialEq)]
pub struct QualityLimits {
    limits: [Limit; Measure::ALL.len()],
    /// Share of elements beyond a warning limit up to which a mesh is still
    /// good.
    pub warning_share: f64,
    /// Share of elements beyond an error limit from which a mesh is not
    /// usable.
    pub error_share: f64,
}

/// The limit of a measure that is told only.
fn told(warning: f64, reason: &'static str) -> Limit {
    Limit {
        warning: Some(warning),
        error: None,
        fatal: false,
        judges: false,
        reason,
    }
}

impl Default for QualityLimits {
    fn default() -> QualityLimits {
        let limits = Measure::ALL.map(|m| match m {
            Measure::MinDihedral => Limit {
                warning: Some(10.0),
                error: Some(2.0),
                fatal: false,
                judges: true,
                reason: "Stiffness terms grow with the cotangent of the angle: 16 times the \
                         regular tet's at 10°, 80 times at 2°. The mesher aims at 12°, so an \
                         element below 10° stands where it could not do better.",
            },
            Measure::MaxDihedral => Limit {
                warning: Some(165.0),
                error: Some(175.0),
                fatal: false,
                judges: true,
                reason: "The error of a gradient (strain, heat flux) grows with one over the \
                         sine of the largest angle: 4 times at 165°, 11 times at 175°.",
            },
            Measure::AspectRatio => Limit {
                warning: Some(10.0),
                error: Some(50.0),
                fatal: false,
                judges: true,
                reason: "A flat element reaches 10 when it is as thick as 1/17 of its edges \
                         (smallest angle 7°), and 50 at 1/87 (1.3°).",
            },
            Measure::Shape => Limit {
                warning: Some(0.2),
                error: Some(0.05),
                fatal: false,
                judges: true,
                reason: "One number for all distortions, 1 for the regular tet. A flat element \
                         falls to 0.2 near a smallest angle of 6°, to 0.05 below 1°.",
            },
            Measure::ScaledJacobian => Limit {
                warning: Some(0.2),
                error: Some(2.0 * SCALED_JACOBIAN_TOLERANCE),
                fatal: true,
                judges: true,
                reason: "Gradients are divided by it, so at 0.2 local errors are 5 times larger. \
                         At zero the element folds over itself and its integrals are wrong; the \
                         error limit is above zero by more than the accuracy of the measure.",
            },
            Measure::Volume => Limit {
                warning: None,
                error: Some(0.0),
                fatal: true,
                judges: true,
                reason: "An element without volume, or turned inside out, has no valid \
                         equations. Any positive volume is allowed: small elements are wanted \
                         at small details.",
            },
            Measure::EdgeRatio => Limit {
                warning: Some(10.0),
                error: None,
                fatal: false,
                judges: true,
                reason: "Long elements are fine along a slow change and poor across it, so they \
                         are worth a look; without bad angles they are no error.",
            },
            Measure::Condition => told(
                3.0,
                "How unevenly the regular tet is stretched into this one. Up to 3 is the usual \
                 good range; elements between 10° and 20° are beyond it and still sound, so it \
                 is told only.",
            ),
            Measure::EdgeToVolume => told(
                3.0,
                "How long the edges are for the volume they hold. Up to 3 is the usual good \
                 range; it says much the same as the shape.",
            ),
            Measure::CornerJacobian => told(
                0.5,
                "The volume over what the edges at the narrowest corner could span. From 0.5 is \
                 the usual good range; long elements are below it on purpose.",
            ),
            Measure::SizeJump => told(
                8.0,
                "Eight times the volume is twice the edge. Stresses jump where small elements \
                 meet large ones; a thin element beside a full one does it too.",
            ),
            Measure::MiddleOffset => told(
                0.15,
                "An edge that turns by 60° has its middle 0.13 of its length off the chord. More \
                 says that the elements are too large for the curve.",
            ),
        });
        QualityLimits {
            limits,
            warning_share: 0.05,
            error_share: 0.01,
        }
    }
}

impl QualityLimits {
    pub fn get(&self, m: Measure) -> &Limit {
        &self.limits[m as usize]
    }

    /// Change the limits of a measure, which then counts for the verdict. Refused if a value is not finite or
    /// the error limit is on the good side of the warning.
    pub fn set(
        &mut self,
        m: Measure,
        warning: Option<f64>,
        error: Option<f64>,
    ) -> Result<(), QualityError> {
        if [warning, error].iter().flatten().any(|v| !v.is_finite()) {
            return Err(QualityError::BadLimits(format!(
                "{}: not a number",
                m.name()
            )));
        }
        if let (Some(w), Some(e)) = (warning, error) {
            if beyond(m, w, e) && w != e {
                return Err(QualityError::BadLimits(format!(
                    "{}: the warning {w} is worse than the error {e}",
                    m.name()
                )));
            }
        }
        let l = &mut self.limits[m as usize];
        l.warning = warning;
        l.error = error;
        l.judges = true;
        Ok(())
    }

    pub(crate) fn check_shares(&self) -> Result<(), QualityError> {
        for s in [self.warning_share, self.error_share] {
            if !(0.0..=1.0).contains(&s) {
                return Err(QualityError::BadLimits(format!(
                    "a share must be between 0 and 1, not {s}"
                )));
            }
        }
        Ok(())
    }

    /// The grade of one value.
    pub fn grade(&self, m: Measure, value: f64) -> Grade {
        let l = self.get(m);
        if l.error.is_some_and(|e| beyond(m, value, e)) {
            Grade::Error
        } else if l.warning.is_some_and(|w| beyond(m, value, w)) {
            Grade::Warning
        } else {
            Grade::Good
        }
    }

    /// The worst grade of an element over all measures that count.
    pub fn element_grade(&self, q: &ElementQuality) -> Grade {
        Measure::ALL
            .iter()
            .filter(|&&m| self.get(m).judges)
            .filter_map(|&m| m.of(q).map(|v| self.grade(m, v)))
            .max()
            .unwrap_or_default()
    }

    /// How bad a value is, comparable between measures: a fatal error first,
    /// then 1 at the warning limit, 2 at the error limit, linear between and
    /// past them.
    pub(crate) fn severity(&self, m: Measure, value: f64) -> (bool, f64) {
        let l = self.get(m);
        let fatal = l.fatal && self.grade(m, value) == Grade::Error;
        // Turned so that larger is worse.
        let sign = match m.bad_side() {
            BadSide::Low => -1.0,
            BadSide::High => 1.0,
        };
        let score = match (l.warning.map(|w| w * sign), l.error.map(|e| e * sign)) {
            (Some(w), Some(e)) if e > w => 1.0 + (value * sign - w) / (e - w),
            (_, Some(e)) if value * sign >= e => f64::INFINITY,
            // Without an error limit nothing is as bad as an error.
            (Some(w), None) if value * sign >= w => 2.0 - 1.0 / (1.0 + value * sign - w),
            _ => f64::NEG_INFINITY,
        };
        (fatal, score)
    }
}

/// `value` is at the limit or on its bad side.
fn beyond(m: Measure, value: f64, limit: f64) -> bool {
    match m.bad_side() {
        BadSide::Low => value <= limit,
        BadSide::High => value >= limit,
    }
}
