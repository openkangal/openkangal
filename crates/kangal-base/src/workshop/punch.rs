// SPDX-License-Identifier: AGPL-3.0-or-later
//! The punches of a workshop that press a shape into a sheet
//! (docs/design/sheetmetal-stamps.md, "The punches of the shop").

use serde::{Deserialize, Serialize};

/// What a punch makes in a sheet.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum StampForm {
    /// Round and flat on top.
    #[default]
    Dimple,
    /// An area raised as a whole.
    Field,
    /// Along a line.
    Bead,
    /// Cut along one long side.
    Louvre,
    /// A strip cut on both sides.
    Bridge,
    /// Cut on three sides and bent out.
    Tab,
    /// The rim of a hole drawn out.
    Collar,
    /// Pressed on by less than the thickness of the sheet.
    PartWay,
}

impl StampForm {
    pub const ALL: [StampForm; 8] = [
        StampForm::Dimple,
        StampForm::Field,
        StampForm::Bead,
        StampForm::Louvre,
        StampForm::Bridge,
        StampForm::Tab,
        StampForm::Collar,
        StampForm::PartWay,
    ];

    /// Has it a length beside its width?
    pub fn is_long(self) -> bool {
        !self.is_round()
    }

    /// Does its diameter say how wide it is?
    pub fn is_round(self) -> bool {
        matches!(
            self,
            StampForm::Dimple | StampForm::Collar | StampForm::PartWay
        )
    }

    /// Has it an angle, of its side or of a bend?
    pub fn has_angle(self) -> bool {
        !matches!(self, StampForm::Collar | StampForm::PartWay)
    }

    /// Has it a round at its foot?
    pub fn has_foot(self) -> bool {
        self != StampForm::PartWay
    }

    /// Has it a side with an angle and a round at its top?
    pub fn is_raised(self) -> bool {
        !matches!(
            self,
            StampForm::Tab | StampForm::Collar | StampForm::PartWay
        )
    }

    /// Is something of it cut open, so that a gap stays?
    pub fn is_cut(self) -> bool {
        matches!(self, StampForm::Louvre | StampForm::Bridge | StampForm::Tab)
    }
}

/// A punch with its die. Lengths in mm, the angle in degrees; what a form does
/// not have is 0.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Punch {
    pub id: String,
    pub form: StampForm,
    /// Across it; the diameter of a round one, the inner one of a collar.
    pub width: f64,
    #[serde(default)]
    pub length: f64,
    /// How far it presses; the height of a collar from the far face.
    #[serde(default)]
    pub depth: f64,
    /// Of its side, or how far a tab is bent.
    #[serde(default)]
    pub angle: f64,
    /// The inner radius at the foot.
    #[serde(default)]
    pub foot: f64,
    /// The inner radius at the top.
    #[serde(default)]
    pub top: f64,
}

impl Punch {
    pub fn is_sound(&self) -> bool {
        let good = |v: f64| v.is_finite() && v > 0.0;
        let form = self.form;
        let most = if form == StampForm::Tab { 180.0 } else { 90.0 };
        let angle = !form.has_angle() || (good(self.angle) && self.angle <= most);
        good(self.width)
            && (!form.is_long() || good(self.length))
            && (form == StampForm::Tab || good(self.depth))
            && angle
            && (!form.has_foot() || good(self.foot))
            && (!form.is_raised() || good(self.top))
    }
}
