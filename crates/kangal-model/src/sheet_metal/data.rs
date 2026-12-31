// SPDX-License-Identifier: AGPL-3.0-or-later
//! The stored data of Cutout, Flange, Hem, Tear Drop and Bend From Flat
//! (docs/design/sheetmetal-flanges.md), and the file format step that
//! added them.

use crate::doc::{is_default, FeatureId, SmHeightType, SmKFactor};
use crate::naming::Meet;
use serde::{Deserialize, Serialize};

/// Cutout (Sheet Metal's Cut Out): the closed areas
/// of a sketch cut through the wall they face, normal to it
/// (sheetmetal-flanges.md).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct SmCutout {
    /// The profile's sketch; `None` until one is picked.
    pub sketch: Option<FeatureId>,
    /// The profile is laid out in the flat sheet: it goes on over the bends
    /// into the walls behind them.
    #[serde(default, skip_serializing_if = "is_default")]
    pub over_bends: bool,
    /// The sketch lies on the flat sheet, on the plane of the first wall: the
    /// opening goes where it is drawn there, over bends too, and is folded with
    /// the sheet.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub flat: Option<super::SmFlatHome>,
}

impl SmCutout {
    pub fn references(&self) -> impl Iterator<Item = FeatureId> + '_ {
        let home = self.flat.iter().map(|h| h.face.feature);
        self.sketch.into_iter().chain(home)
    }
}

/// What a swept wall on an edge is (Flange, Hem and Tear Drop).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum SmFlangeShape {
    /// A bend of the given angle and a straight part, from the edge on.
    #[default]
    Flange,
    /// Folded back by 180 degrees.
    Hem,
    /// Folded past 180 degrees until the end comes down to the sheet.
    TearDrop,
}

/// Flange, Hem or Tear Drop (sheetmetal-flanges.md): a bend and a straight part
/// swept along edges of walls; the wall it stands on keeps its length.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SmFlange {
    pub shape: SmFlangeShape,
    /// The edges, by name in the body before the feature.
    pub edges: Vec<Meet>,
    /// The length, mm (parameter `Length`): as `length_type` says for a
    /// flange, the straight part for a hem and a tear drop.
    pub length: f64,
    /// Where a flange's length is measured from.
    #[serde(default, skip_serializing_if = "is_default")]
    pub length_type: SmHeightType,
    /// A flange's angle between its two walls, radians in `(0, pi)`, as a
    /// Wall On Edge's (parameter `Angle`). `None` for a hem and a tear drop,
    /// whose turn follows from their shape.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub angle: Option<f64>,
    /// Reverse Direction: the bend turns to the other side.
    #[serde(default)]
    pub reverse: bool,
    /// The bend's own inner radius, mm (parameter `BendRadius`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub radius: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub k_factor: Option<SmKFactor>,
    /// The part of each edge it stands on; `None` takes the whole edge.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limits: Option<super::SmLimits>,
    /// How far its ends lean; `None`: square to the edge.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ends: Option<super::SmEnds>,
    /// A flange goes up to this face; its length does not count then.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub up_to: Option<super::SmUpTo>,
    /// How a hem is folded.
    #[serde(default, skip_serializing_if = "is_default")]
    pub hem: super::SmHemForm,
    /// The gap of an open hem or the diameter of the wire in a rolled one, mm
    /// (parameter `Gap`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gap: Option<f64>,
    /// How far a rolled hem turns, radians (parameter `Roll`); `None`: 270
    /// degrees.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub roll: Option<f64>,
    /// The length the bend of a hem adds to the flat sheet, measured in the
    /// shop, mm (parameter `FlatLength`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub flat_length: Option<f64>,
}

/// A hem that is pressed shut is drawn with this radius, a share of the
/// thickness: the model needs one.
const SHUT: f64 = 0.01;

impl SmFlange {
    /// The values a new dialog starts with.
    pub fn new(shape: SmFlangeShape) -> SmFlange {
        SmFlange {
            shape,
            edges: Vec::new(),
            length: 10.0,
            length_type: SmHeightType::Straight,
            angle: (shape == SmFlangeShape::Flange).then_some(std::f64::consts::FRAC_PI_2),
            reverse: false,
            radius: None,
            k_factor: None,
            limits: None,
            ends: None,
            up_to: None,
            hem: super::SmHemForm::Radius,
            gap: None,
            roll: None,
            flat_length: None,
        }
    }

    pub fn references(&self) -> impl Iterator<Item = FeatureId> + '_ {
        let edges = self.edges.iter().flat_map(|m| m.faces.iter());
        let up_to = self.up_to.iter().flat_map(|u| &u.face);
        edges
            .map(|n| n.feature)
            .chain(up_to.flat_map(|r| r.features()))
    }

    /// The inner radius of its bend in a sheet of the parameters `p`.
    pub fn bend_radius(&self, p: &crate::doc::SheetMetalParameters) -> f64 {
        use super::SmHemForm;
        let own = self.radius.unwrap_or(p.bend_radius);
        match (self.shape, self.hem) {
            (SmFlangeShape::Hem, SmHemForm::Open | SmHemForm::Rolled) => {
                self.gap.map_or(own, |g| g / 2.0)
            }
            (SmFlangeShape::Hem, SmHemForm::Closed) => SHUT * p.thickness,
            _ => own,
        }
    }

    /// The angle a rolled hem turns the sheet by.
    pub fn roll(&self) -> f64 {
        self.roll.unwrap_or(1.5 * std::f64::consts::PI)
    }
}

/// Bend From Flat (sheetmetal-flanges.md): every line of a sketch drawn on a
/// wall becomes the middle of a bend.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SmBendFromFlat {
    /// The sketch of bend lines; `None` until one is picked.
    pub sketch: Option<FeatureId>,
    /// The angle between the two walls after the bend, radians in
    /// `(0, pi)` (parameter `Angle`).
    pub angle: f64,
    /// Bend to the other side of the wall.
    #[serde(default)]
    pub reverse: bool,
    /// Keep the other side of the lines in place.
    #[serde(default)]
    pub flip_fixed: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub radius: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub k_factor: Option<SmKFactor>,
    /// Where the line lies in its bend.
    #[serde(default, skip_serializing_if = "is_default")]
    pub line: super::SmBendLine,
    /// Lines with an angle of their own.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub angles: Vec<super::SmLineAngle>,
    /// A joggle: every line becomes two bends, the second back by the angle of
    /// the first, and the sheet goes on this much higher, mm (parameter
    /// `StepHeight`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub step: Option<f64>,
}

impl SmBendFromFlat {
    pub fn new() -> SmBendFromFlat {
        SmBendFromFlat {
            sketch: None,
            angle: 90.0_f64.to_radians(),
            reverse: false,
            flip_fixed: false,
            radius: None,
            k_factor: None,
            line: super::SmBendLine::Middle,
            angles: Vec::new(),
            step: None,
        }
    }

    /// The values a new Joggle starts with in a sheet of `thickness`: a turn of
    /// 45 degrees, high enough to lie on another sheet of that thickness. With a
    /// large `radius` the bends alone would lift the sheet higher than that: the
    /// turn is then the steepest whole 5 degrees that fit.
    pub fn joggle(thickness: f64, radius: f64) -> SmBendFromFlat {
        let sum = 2.0 * radius + thickness;
        let most = kangal_kernel::sheet::steepest_joggle(thickness + 0.1, sum).to_degrees();
        let turn = (5.0 * ((most - 0.1) / 5.0).floor()).clamp(5.0, 45.0);
        SmBendFromFlat {
            angle: (180.0 - turn).to_radians(),
            line: super::SmBendLine::Start,
            step: Some(thickness + 0.1),
            ..SmBendFromFlat::new()
        }
    }

    /// The angle of the sketch line `line`.
    pub fn angle_of(&self, line: crate::sketch::ElementId) -> f64 {
        let own = self.angles.iter().find(|a| a.line == line);
        own.map_or(self.angle, |a| a.angle)
    }

    pub fn references(&self) -> impl Iterator<Item = FeatureId> + '_ {
        self.sketch.into_iter()
    }
}

impl Default for SmBendFromFlat {
    fn default() -> Self {
        SmBendFromFlat::new()
    }
}
