// SPDX-License-Identifier: AGPL-3.0-or-later
//! The stored data of Stamp and Sheet Mark (docs/design/sheetmetal-stamps.md).

use crate::doc::{is_default, FeatureId, SheetMetalParameters};
use crate::workshop::{Punch, StampForm};
use serde::{Deserialize, Serialize};
use std::f64::consts::{FRAC_PI_2, FRAC_PI_4};

/// Stamp: a shape pressed out of a wall at the points of a sketch, along its
/// line or over its closed areas.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SmStamp {
    /// Where; `None` until one is picked.
    pub sketch: Option<FeatureId>,
    pub form: StampForm,
    /// Across it, mm (parameter `Width`): the diameter of a dimple at its rim,
    /// the inner one of a collar, the strip of a bridge.
    pub width: f64,
    /// Along it, mm (parameter `Length`): the cut of a louvre, the span of a
    /// bridge, the straight part of a tab.
    pub length: f64,
    /// How far it stands out, mm (parameter `Depth`); a collar's height from the
    /// far face of the sheet.
    pub depth: f64,
    /// Of its side against the sheet, radians, or how far a tab is bent
    /// (parameter `Angle`).
    pub angle: f64,
    /// The inner radius at the foot, mm (parameter `FootRadius`); `None`: the
    /// thickness, and half of it for a collar.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub foot: Option<f64>,
    /// The inner radius at the top, mm (parameter `TopRadius`); `None`: the
    /// thickness.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub top: Option<f64>,
    /// The round of its corners seen from above, mm (parameter
    /// `CornerRadius`); `None`: a louvre takes the tightest there can be, and
    /// a drawn outline stays as it is.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub corner: Option<f64>,
    /// What stays open beside a cut in the drawn solid, mm (parameter `Gap`);
    /// `None`: a tenth of the thickness.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gap: Option<f64>,
    /// Turned about its own axis, radians (parameter `Turn`).
    #[serde(default, skip_serializing_if = "is_default")]
    pub turn: f64,
    /// Pressed against the sketch normal.
    #[serde(default, skip_serializing_if = "is_default")]
    pub reverse: bool,
    /// The number of the shop's punch whose sizes these are.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub punch: Option<String>,
}

impl SmStamp {
    /// The values a new dialog starts with in a sheet of `thickness`: plain
    /// ones that fit each other.
    pub fn new(thickness: f64) -> SmStamp {
        let width = (12.0 * thickness).max(20.0);
        SmStamp {
            sketch: None,
            form: StampForm::Dimple,
            width,
            length: 3.0 * width,
            depth: 2.0 * thickness,
            angle: FRAC_PI_4,
            foot: None,
            top: None,
            corner: None,
            gap: None,
            turn: 0.0,
            reverse: false,
            punch: None,
        }
    }

    /// Another form in a sheet of `thickness`, with an angle and a height it
    /// can have.
    pub fn change_form(&mut self, form: StampForm, thickness: f64) {
        if form == self.form {
            return;
        }
        let start = SmStamp::new(thickness);
        if self.form == StampForm::PartWay {
            self.depth = start.depth;
        }
        let either = |f: StampForm| form == f || self.form == f;
        if either(StampForm::Tab) {
            let tab = form == StampForm::Tab;
            self.angle = if tab { FRAC_PI_2 } else { start.angle };
            self.length = if tab { self.width } else { 3.0 * self.width };
        }
        if either(StampForm::Collar) {
            let collar = form == StampForm::Collar;
            self.depth = if collar { 2.5 * thickness } else { start.depth };
        }
        if form == StampForm::PartWay {
            self.depth = 0.5 * thickness;
        }
        self.foot = None;
        self.top = None;
        self.form = form;
        self.punch = None;
    }

    /// What a feature of its form is called.
    pub fn base_name(&self) -> &'static str {
        match self.form {
            StampForm::Dimple => "Dimple",
            StampForm::Field => "Embossed Field",
            StampForm::Bead => "Bead",
            StampForm::Louvre => "Louvre",
            StampForm::Bridge => "Bridge",
            StampForm::Tab => "Bent Tab",
            StampForm::Collar => "Drawn Collar",
            StampForm::PartWay => "Part-Way Press",
        }
    }

    /// Takes the sizes of a punch.
    pub fn take(&mut self, p: &Punch) {
        self.form = p.form;
        self.width = p.width;
        if p.form.is_long() {
            self.length = p.length;
        }
        if p.form != StampForm::Tab {
            self.depth = p.depth;
        }
        if p.form.has_angle() {
            self.angle = p.angle.to_radians();
        }
        self.foot = p.form.has_foot().then_some(p.foot);
        self.top = p.form.is_raised().then_some(p.top);
        self.punch = Some(p.id.clone());
    }

    /// Has it the sizes of `p`?
    pub fn is_of(&self, p: &Punch) -> bool {
        let mut other = self.clone();
        other.take(p);
        let same = |a: f64, b: f64| (a - b).abs() < 1e-9;
        let round = |a: Option<f64>, b: Option<f64>| match (a, b) {
            (Some(a), Some(b)) => same(a, b),
            (None, None) => true,
            _ => false,
        };
        other.form == self.form
            && same(other.width, self.width)
            && same(other.length, self.length)
            && same(other.depth, self.depth)
            && same(other.angle, self.angle)
            && round(other.foot, self.foot)
            && round(other.top, self.top)
    }

    pub fn foot(&self, p: &SheetMetalParameters) -> f64 {
        let usual = match self.form {
            StampForm::Collar => 0.5 * p.thickness,
            StampForm::Tab => p.bend_radius,
            _ => p.thickness,
        };
        self.foot.unwrap_or(usual)
    }

    pub fn top(&self, p: &SheetMetalParameters) -> f64 {
        self.top.unwrap_or(p.thickness)
    }

    pub fn gap(&self, p: &SheetMetalParameters) -> f64 {
        self.gap.unwrap_or(0.1 * p.thickness)
    }

    pub fn references(&self) -> impl Iterator<Item = FeatureId> + '_ {
        self.sketch.into_iter()
    }
}

/// Sheet Mark: the lines of a sketch, its closed areas or a line of text put on
/// one face of a wall. The cutter does not go along them.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SmMark {
    /// The lines, and the points the text stands at; `None` until one is
    /// picked.
    pub sketch: Option<FeatureId>,
    /// How deep, mm (parameter `Depth`); 0: only drawn on the flat pattern.
    pub depth: f64,
    /// Of a line, mm (parameter `Width`).
    pub width: f64,
    /// The closed areas of the sketch are taken out, not its lines.
    #[serde(default, skip_serializing_if = "is_default")]
    pub areas: bool,
    /// Letters at every point of the sketch, in the flat pattern only.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<SmMarkText>,
    /// On the other face.
    #[serde(default, skip_serializing_if = "is_default")]
    pub reverse: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SmMarkText {
    pub text: String,
    /// Of the letters, mm (parameter `Height`).
    pub height: f64,
    /// Against the first axis of the sketch, radians (parameter `Turn`).
    #[serde(default, skip_serializing_if = "is_default")]
    pub turn: f64,
}

impl Default for SmMarkText {
    fn default() -> Self {
        SmMarkText {
            text: String::new(),
            height: 5.0,
            turn: 0.0,
        }
    }
}

impl SmMark {
    pub fn new() -> SmMark {
        SmMark {
            sketch: None,
            depth: 0.0,
            width: 0.5,
            areas: false,
            text: None,
            reverse: false,
        }
    }

    pub fn references(&self) -> impl Iterator<Item = FeatureId> + '_ {
        self.sketch.into_iter()
    }
}

impl Default for SmMark {
    fn default() -> Self {
        SmMark::new()
    }
}
