// SPDX-License-Identifier: AGPL-3.0-or-later
//! Data of the pattern and mirror features (docs/design/features.md §13).

use super::pattern_steps::{self, Stagger};
use super::{AxialRows, CopyRules, FeatureId, Places, Reference, Stretch};
use serde::{Deserialize, Serialize};

/// The most instances a pattern makes, the original included
/// (docs/design/features.md §13).
pub const MAX_INSTANCES: u32 = 1000;

/// How one direction of a rectangular pattern gives its instances (the
/// Parameters list).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum SpacingMode {
    /// The count and the spacing; the length follows.
    #[default]
    InstancesSpacing,
    /// The count and the length from the first to the last; the spacing
    /// follows.
    InstancesLength,
    /// The spacing and the length; the count is as many as fit.
    SpacingLength,
    /// The count and a spacing of its own between every two (the
    /// Instance(s) & Unequal Spacing mode).
    Unequal,
    /// The count, spread evenly over the whole curve that leads the
    /// direction.
    WholeCurve,
}

impl SpacingMode {
    /// In the dialog's order; the default stays `InstancesSpacing`.
    pub const ALL: [SpacingMode; 5] = [
        SpacingMode::InstancesLength,
        SpacingMode::InstancesSpacing,
        SpacingMode::SpacingLength,
        SpacingMode::Unequal,
        SpacingMode::WholeCurve,
    ];
}

/// One direction of a rectangular pattern (the First / Second Direction
/// tab).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PatternDirection {
    pub mode: SpacingMode,
    /// The count, the original included (`InstancesSpacing`,
    /// `InstancesLength`; kept in the other mode).
    pub instances: u32,
    /// mm between two instances (`InstancesSpacing`, `SpacingLength`).
    pub spacing: f64,
    /// mm from the first instance to the last (`InstancesLength`,
    /// `SpacingLength`).
    pub length: f64,
    /// What gives the direction, as for a Translation: a plane or planar
    /// face (its normal), a straight edge or a sketch line (start to end),
    /// a cylindrical or conical face (its axis); or the curve the copies
    /// go along: a sketch, a curve, a curved edge. Needed when the direction
    /// has more than one instance.
    pub reference: Option<Reference>,
    /// Reverse: the instances go the other way.
    pub reversed: bool,
    /// Position of Object in Pattern: the row of this direction the original
    /// lies in, 1 (the first, the default) to the count; the other instances
    /// are laid on both sides of it.
    #[serde(default = "first_row", skip_serializing_if = "is_first_row")]
    pub row: u32,
    /// `Unequal`: mm from each instance to the next; one that
    /// is not in the list is `spacing`. Kept in the other modes.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub steps: Vec<f64>,
    /// Along a curve: the copies turn with it. Without, they only move.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub follow: bool,
    /// `InstancesSpacing`: `spacing` is the first one, and each one after it
    /// is longer or shorter by a rule.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stretch: Option<Stretch>,
}

/// The default row of the object in a pattern: the first.
fn first_row() -> u32 {
    1
}

fn is_first_row(row: &u32) -> bool {
    *row == 1
}

/// The offset, in steps, of instance `i` (0-based) of a row of `n` whose
/// original lies in `row` (1-based), or the i18n key of why `row` is not
/// one of the row's instances.
pub fn row_offset(i: u32, n: u32, row: u32) -> Result<f64, &'static str> {
    if row == 0 || row > n.max(1) {
        return Err("err_pattern_row");
    }
    Ok(f64::from(i) - f64::from(row - 1))
}

impl PatternDirection {
    /// The defaults: `instances` instances 20 mm apart, no reference.
    pub fn new(instances: u32) -> PatternDirection {
        PatternDirection {
            mode: SpacingMode::InstancesSpacing,
            instances,
            spacing: 20.0,
            length: 20.0 * f64::from(instances.max(2) - 1),
            reference: None,
            reversed: false,
            row: 1,
            steps: Vec::new(),
            follow: false,
            stretch: None,
        }
    }

    /// Where instance `i` (0-based) of the `n` is from the original, in mm
    /// along the direction, whatever the mode.
    pub fn offset(&self, i: u32, n: u32, spacing: f64) -> Result<f64, &'static str> {
        let steps = row_offset(i, n, self.row)?;
        Ok(match self.mode {
            SpacingMode::Unequal => pattern_steps::offset(&self.steps, self.spacing, i, self.row),
            SpacingMode::InstancesSpacing => match self.stretch {
                Some(s) => {
                    s.place(self.spacing, i) - s.place(self.spacing, self.row.saturating_sub(1))
                }
                None => steps * spacing,
            },
            _ => steps * spacing,
        })
    }

    /// The count and the spacing (of unequal ones the mean) the values give, or the i18n key of why
    /// they give none.
    pub fn layout(&self) -> Result<(u32, f64), &'static str> {
        let positive = |v: f64| v.is_finite() && v > 0.0;
        match self.mode {
            _ if self.instances == 0 && self.mode != SpacingMode::SpacingLength => {
                Err("err_pattern_instances")
            }
            _ if self.instances > MAX_INSTANCES && self.mode != SpacingMode::SpacingLength => {
                Err("err_pattern_too_many")
            }
            SpacingMode::InstancesSpacing => {
                if self.instances > 1 && !positive(self.spacing) {
                    return Err("err_pattern_spacing");
                }
                if let Some(s) = self.stretch.filter(|_| self.instances > 1) {
                    if !s.positive(self.spacing, self.instances) {
                        return Err("err_pattern_stretch");
                    }
                    let gaps = self.instances - 1;
                    let mean = s.place(self.spacing, gaps) / f64::from(gaps);
                    return Ok((self.instances, mean));
                }
                Ok((self.instances, self.spacing))
            }
            // The curve gives the spacing.
            SpacingMode::WholeCurve => Ok((self.instances, 0.0)),
            SpacingMode::InstancesLength => {
                if self.instances == 1 {
                    return Ok((1, 0.0));
                }
                if !positive(self.length) {
                    return Err("err_pattern_spacing");
                }
                Ok((self.instances, self.length / f64::from(self.instances - 1)))
            }
            SpacingMode::Unequal => {
                let n = self.instances;
                if !pattern_steps::positive_steps(&self.steps, n, self.spacing) {
                    return Err("err_pattern_spacing");
                }
                let total = pattern_steps::total(&self.steps, n, self.spacing);
                Ok((n, total / f64::from(n.max(2) - 1)))
            }
            SpacingMode::SpacingLength => {
                if !positive(self.spacing) || !(self.length.is_finite() && self.length >= 0.0) {
                    return Err("err_pattern_spacing");
                }
                let n = (self.length / self.spacing + 1e-9).floor() + 1.0;
                if n > f64::from(MAX_INSTANCES) {
                    return Err("err_pattern_too_many");
                }
                Ok((n as u32, self.spacing))
            }
        }
    }

    /// Does the direction make copies (more than one instance)?
    pub fn is_used(&self) -> bool {
        self.layout().is_ok_and(|(n, _)| n > 1)
    }
}

/// How a circular pattern gives its instances (the Parameters list).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum AngularMode {
    /// The count and the angle between two instances.
    #[default]
    InstancesAngle,
    /// The count and the angle from the first to the last.
    InstancesTotal,
    /// The count, evenly spread over a full turn.
    CompleteCrown,
    /// The angle between two instances and the total angle; the count is as
    /// many as fit.
    AngleTotal,
    /// The count and an angle of its own between every two (Instance(s)
    /// & unequal angular spacing).
    Unequal,
}

impl AngularMode {
    /// In the dialog's order; the default stays `InstancesAngle`.
    pub const ALL: [AngularMode; 5] = [
        AngularMode::InstancesTotal,
        AngularMode::InstancesAngle,
        AngularMode::AngleTotal,
        AngularMode::CompleteCrown,
        AngularMode::Unequal,
    ];
}

/// A rectangular pattern: copies along one or two directions.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RectPattern {
    pub first: PatternDirection,
    /// One instance (the default) leaves it off.
    pub second: PatternDirection,
    /// The features to pattern, of the pattern's body; empty: the current
    /// solid of the body.
    pub objects: Vec<FeatureId>,
    /// Instance numbers (2 or more) that are not made.
    pub skipped: Vec<u32>,
    /// Keep specifications (features.md §13): every instance of a pad or pocket
    /// is built again at its place with the feature's limits, instead of
    /// copying its shape.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub keep_specs: bool,
    /// Every other row of the second direction moved along the first, counted
    /// from the grid's first row.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stagger: Option<Stagger>,
    /// Rotation angle: both directions turned in their plane by this many
    /// radians, right-handed from the first to the second. Absent when 0.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub rotation: f64,
    /// Sizes that change from copy to copy, and what a copy that misses does.
    #[serde(default, skip_serializing_if = "CopyRules::is_default")]
    pub rules: CopyRules,
}

fn is_zero(v: &f64) -> bool {
    *v == 0.0
}

impl RectPattern {
    /// How far row `j` (0-based) of the second direction is moved along the
    /// first, from the original's own row. `spacing`: of the first direction.
    pub fn stagger_of(&self, j: u32, spacing: f64) -> f64 {
        let Some(stagger) = self.stagger else {
            return 0.0;
        };
        let by = match stagger {
            Stagger::Half => spacing / 2.0,
            Stagger::Step(v) => v,
        };
        let odd = |row: u32| f64::from(row % 2);
        by * (odd(j) - odd(self.second.row.saturating_sub(1)))
    }

    pub fn new() -> RectPattern {
        RectPattern {
            first: PatternDirection::new(3),
            second: PatternDirection::new(1),
            objects: Vec::new(),
            skipped: Vec::new(),
            keep_specs: false,
            stagger: None,
            rotation: 0.0,
            rules: CopyRules::default(),
        }
    }
}

impl Default for RectPattern {
    fn default() -> Self {
        Self::new()
    }
}

/// How the crowns of a circular pattern are spaced (the Crown
/// Definition parameters).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum CrownMode {
    /// The count of circles and the spacing between two.
    #[default]
    CircleSpacing,
    /// The count of circles and the crown thickness (from the first circle
    /// to the last).
    CrownThickness,
    /// The spacing between two circles and the crown thickness: as many circles
    /// as fit.
    SpacingThickness,
}

impl CrownMode {
    pub const ALL: [CrownMode; 3] = [
        CrownMode::CircleSpacing,
        CrownMode::CrownThickness,
        CrownMode::SpacingThickness,
    ];
}

/// The Crown Definition tab of a circular pattern: the angular instances
/// repeated on further circles, outward from the axis along the radial
/// direction through the object.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Crown {
    /// The number of circles, the original's included (1: no crowns).
    pub circles: u32,
    pub mode: CrownMode,
    /// mm between two circles (`CircleSpacing`, `SpacingThickness`; may be
    /// negative: inward).
    pub spacing: f64,
    /// mm from the first circle to the last (`CrownThickness`,
    /// `SpacingThickness`).
    pub thickness: f64,
    /// Radial alignment of instances: each instance turns with its place
    /// (the default); off, every instance keeps the original's
    /// orientation and is only moved.
    pub radial_alignment: bool,
    /// Position of Object in Pattern, Row in radial direction:
    /// the circle the original lies on, 1 (the innermost, the default) to
    /// `circles`.
    #[serde(default = "first_row", skip_serializing_if = "is_first_row")]
    pub row: u32,
}

impl Default for Crown {
    fn default() -> Self {
        Crown {
            circles: 1,
            mode: CrownMode::CircleSpacing,
            spacing: 20.0,
            thickness: 20.0,
            radial_alignment: true,
            row: 1,
        }
    }
}

impl Crown {
    pub fn is_default(&self) -> bool {
        *self == Crown::default()
    }

    /// The count of circles and the radial step between two, or the i18n
    /// key of why the values give none.
    pub fn layout(&self) -> Result<(u32, f64), &'static str> {
        if self.mode == CrownMode::SpacingThickness {
            // As many circles as fit in the thickness, the step the spacing
            // (as Spacing & Length of a rectangular pattern).
            let (s, t) = (self.spacing, self.thickness);
            if !s.is_finite() || s.abs() <= 1e-9 || !t.is_finite() {
                return Err("err_pattern_crown_spacing");
            }
            let ratio = t / s;
            if ratio < -1e-9 {
                return Err("err_pattern_crown_spacing");
            }
            let n = (ratio.max(0.0) + 1e-9).floor() + 1.0;
            if n > f64::from(MAX_INSTANCES) {
                return Err("err_pattern_too_many");
            }
            return Ok((n as u32, s));
        }
        if self.circles == 0 {
            return Err("err_pattern_instances");
        }
        if self.circles > MAX_INSTANCES {
            return Err("err_pattern_too_many");
        }
        if self.circles == 1 {
            return Ok((1, 0.0));
        }
        let step = match self.mode {
            CrownMode::CircleSpacing | CrownMode::SpacingThickness => self.spacing,
            CrownMode::CrownThickness => self.thickness / f64::from(self.circles - 1),
        };
        if !step.is_finite() || step.abs() <= 1e-9 {
            return Err("err_pattern_crown_spacing");
        }
        Ok((self.circles, step))
    }
}

/// A circular pattern: copies turned about an axis (the Axial
/// Reference tab), optionally on several circles (Crown Definition).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CircPattern {
    pub mode: AngularMode,
    /// The count, the original included (all modes but `AngleTotal`).
    pub instances: u32,
    /// Radians between two instances (`InstancesAngle`, `AngleTotal`).
    pub angle: f64,
    /// Radians from the first instance to the last (`InstancesTotal`,
    /// `AngleTotal`).
    pub total: f64,
    /// The axis, as for a Rotation: a straight edge, a sketch line, or a
    /// cylindrical or conical face.
    pub axis: Option<Reference>,
    /// Reverse: the instances turn the other way.
    pub reversed: bool,
    pub objects: Vec<FeatureId>,
    pub skipped: Vec<u32>,
    /// The crown definition; written only when not the default.
    #[serde(default, skip_serializing_if = "Crown::is_default")]
    pub crown: Crown,
    /// Keep specifications, as for a rectangular pattern.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub keep_specs: bool,
    /// Position of Object in Pattern, Row in angular direction: the instance
    /// the original is, 1 (the first, the default) to the count; the others
    /// turn both ways from it.
    #[serde(default = "first_row", skip_serializing_if = "is_first_row")]
    pub row: u32,
    /// `Unequal`: radians from each instance to the next; one
    /// that is not in the list is `angle`. Kept in the other modes.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub steps: Vec<f64>,
    /// All of it again in rows along the axis.
    #[serde(default, skip_serializing_if = "AxialRows::is_default")]
    pub axial: AxialRows,
    /// Sizes that change from copy to copy, and what a copy that misses does.
    #[serde(default, skip_serializing_if = "CopyRules::is_default")]
    pub rules: CopyRules,
}

impl CircPattern {
    /// The defaults: 4 instances 45 degrees apart.
    pub fn new() -> CircPattern {
        CircPattern {
            mode: AngularMode::InstancesAngle,
            instances: 4,
            angle: 45f64.to_radians(),
            total: 135f64.to_radians(),
            axis: None,
            reversed: false,
            objects: Vec::new(),
            skipped: Vec::new(),
            crown: Crown::default(),
            keep_specs: false,
            row: 1,
            steps: Vec::new(),
            axial: AxialRows::default(),
            rules: CopyRules::default(),
        }
    }

    /// The angle of instance `k` (0-based) of the `n` from the original,
    /// whatever the mode.
    pub fn offset(&self, k: u32, n: u32, step: f64) -> Result<f64, &'static str> {
        let steps = row_offset(k, n, self.row)?;
        Ok(match self.mode {
            AngularMode::Unequal => pattern_steps::offset(&self.steps, self.angle, k, self.row),
            _ => steps * step,
        })
    }

    /// The count of all instances (every circle and row), the original included.
    pub fn count(&self) -> Result<u32, &'static str> {
        let (n, _) = self.layout()?;
        let (c, _) = self.crown.layout()?;
        let total = u64::from(n) * u64::from(c) * u64::from(self.axial.layout()?);
        if total > u64::from(MAX_INSTANCES) {
            return Err("err_pattern_too_many");
        }
        Ok(total as u32)
    }

    /// The count and the angle between two instances (of unequal ones the
    /// mean) the values give, or
    /// the i18n key of why they give none.
    pub fn layout(&self) -> Result<(u32, f64), &'static str> {
        let positive = |v: f64| v.is_finite() && v > 0.0;
        let n = self.instances;
        match self.mode {
            AngularMode::AngleTotal => {
                if !positive(self.angle) || !(self.total.is_finite() && self.total >= 0.0) {
                    return Err("err_pattern_angle");
                }
                let n = (self.total / self.angle + 1e-9).floor() + 1.0;
                if n > f64::from(MAX_INSTANCES) {
                    return Err("err_pattern_too_many");
                }
                Ok((n as u32, self.angle))
            }
            _ if n == 0 => Err("err_pattern_instances"),
            _ if n > MAX_INSTANCES => Err("err_pattern_too_many"),
            _ if n == 1 => Ok((1, 0.0)),
            AngularMode::InstancesAngle if positive(self.angle) => Ok((n, self.angle)),
            AngularMode::InstancesTotal if positive(self.total) => {
                Ok((n, self.total / f64::from(n - 1)))
            }
            AngularMode::Unequal if pattern_steps::positive_steps(&self.steps, n, self.angle) => {
                let total = pattern_steps::total(&self.steps, n, self.angle);
                Ok((n, total / f64::from(n - 1)))
            }
            AngularMode::CompleteCrown => Ok((n, std::f64::consts::TAU / f64::from(n))),
            _ => Err("err_pattern_angle"),
        }
    }
}

impl Default for CircPattern {
    fn default() -> Self {
        Self::new()
    }
}

/// A user pattern: copies of the object at the points of
/// a sketch, relative to an anchor.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct UserPattern {
    /// The sketch whose point elements (construction points too) place the
    /// instances, in element order: instance `1 + k` at its `k`-th point.
    pub positions: Option<FeatureId>,
    /// The point of the object put on each position: a point, a vertex, a
    /// sketch point. `None`: the object's centre of gravity (the default),
    /// projected onto the positions' sketch plane.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub anchor: Option<Reference>,
    pub objects: Vec<FeatureId>,
    pub skipped: Vec<u32>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub keep_specs: bool,
    /// Places of its own instead of `positions`: a filled face or a table.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub places: Option<Places>,
    /// Sizes that change from copy to copy, and what a copy that misses does.
    #[serde(default, skip_serializing_if = "CopyRules::is_default")]
    pub rules: CopyRules,
}

impl UserPattern {
    pub fn new() -> UserPattern {
        UserPattern {
            positions: None,
            anchor: None,
            objects: Vec::new(),
            skipped: Vec::new(),
            keep_specs: false,
            places: None,
            rules: CopyRules::default(),
        }
    }
}

impl Default for UserPattern {
    fn default() -> Self {
        Self::new()
    }
}

/// A mirror: the object and its image in a plane (Mirror keeps the
/// original; Symmetry moves the body instead).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Mirror {
    /// The mirroring element: a plane or a planar face.
    pub element: Reference,
    /// The features to mirror, of the mirror's body; empty: the current
    /// solid of the body.
    pub objects: Vec<FeatureId>,
    /// Of a sheet without `objects`: the image is made of the sheet's walls and
    /// bends, so both halves are one sheet with one flat pattern. Off: the
    /// image of the solid.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub sheet: bool,
}
