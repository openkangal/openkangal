// SPDX-License-Identifier: AGPL-3.0-or-later
//! Graphic properties (docs/design/graphic-properties.md): the colour and
//! opacity of bodies, features and single faces, and the line properties of
//! sketches. Stored in the part file in one table on the document, **outside**
//! the feature list: what a feature builds does not depend on it, so a change
//! here never rebuilds geometry.

use crate::doc::FeatureId;
use crate::naming::FaceName;
use serde::{Deserialize, Serialize};

/// The fill colour of a solid that nothing sets: the program's material colour.
pub const DEFAULT_FILL: [u8; 3] = [150, 170, 215];

/// The standard colours the colour picker offers in a row (i18n key, colour),
/// wherever a colour is chosen.
pub const STANDARD_COLOURS: &[(&str, [u8; 3])] = &[
    ("gp_black", [20, 20, 20]),
    ("gp_white", [245, 245, 245]),
    ("gp_grey", [128, 128, 128]),
    ("gp_red", [220, 40, 40]),
    ("gp_orange", [255, 140, 0]),
    ("gp_yellow", [240, 220, 40]),
    ("gp_green", [40, 170, 60]),
    ("gp_cyan", [40, 200, 220]),
    ("gp_blue", [40, 90, 220]),
    ("gp_purple", [150, 60, 200]),
];

/// The thickness of a line: three steps.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum LineWidth {
    Thin,
    Medium,
    Thick,
}

impl LineWidth {
    pub const ALL: [LineWidth; 3] = [LineWidth::Thin, LineWidth::Medium, LineWidth::Thick];
}

/// The type of a line.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum LineType {
    Solid,
    Dashed,
    Dotted,
}

impl LineType {
    pub const ALL: [LineType; 3] = [LineType::Solid, LineType::Dashed, LineType::Dotted];
}

/// The graphic properties of one owner. Every value is optional: absent means
/// inherited (the feature, the body, then the default).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Graphics {
    /// Fill colour, red, green, blue 0-255.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fill: Option<[u8; 3]>,
    /// Opacity in percent, 0 (invisible) to 100 (opaque).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub opacity: Option<u8>,
    /// Line colour of a sketch.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub line_color: Option<[u8; 3]>,
    /// Line thickness of a sketch.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub line_width: Option<LineWidth>,
    /// Line type of a sketch.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub line_type: Option<LineType>,
}

impl Graphics {
    /// Nothing set: everything is inherited.
    pub fn is_empty(&self) -> bool {
        *self == Graphics::default()
    }
}

/// The graphics of a feature or body (a sketch included).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FeatureGraphics {
    pub feature: FeatureId,
    pub graphics: Graphics,
}

/// The override of one face, by its stable name.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FaceGraphics {
    pub face: FaceName,
    pub graphics: Graphics,
}

/// Every graphic property of the document (`DocState::graphics`). Entries
/// whose feature or face no longer exists are kept and ignored at display.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct GraphicsTable {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub features: Vec<FeatureGraphics>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub faces: Vec<FaceGraphics>,
}

/// What a face is drawn with: `None` colour is the default colour.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FaceLook {
    pub color: Option<[u8; 3]>,
    /// Percent, 100 = opaque.
    pub opacity: u8,
    /// The colour of the face's material (its body's, else the part's;
    /// crate::material), which Shading with Material draws where `color`
    /// is `None` (`Session::visible` puts it into `color` in that mode).
    pub material: Option<[u8; 3]>,
}

impl FaceLook {
    pub const DEFAULT: FaceLook = FaceLook {
        color: None,
        opacity: 100,
        material: None,
    };

    /// The look Shading with Material draws: a graphic colour wins over the
    /// material's (docs/design/materials.md, "Precedence").
    pub fn with_material(self) -> FaceLook {
        FaceLook {
            color: self.color.or(self.material),
            ..self
        }
    }
}

/// What the lines of a sketch are drawn with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LineLook {
    pub color: Option<[u8; 3]>,
    pub width: LineWidth,
    pub line_type: LineType,
}

impl LineLook {
    pub const DEFAULT: LineLook = LineLook {
        color: None,
        width: LineWidth::Medium,
        line_type: LineType::Solid,
    };
}

impl GraphicsTable {
    pub fn is_empty(&self) -> bool {
        self.features.is_empty() && self.faces.is_empty()
    }

    /// The stored graphics of a feature or body (empty when none).
    pub fn of(&self, feature: FeatureId) -> Graphics {
        self.features
            .iter()
            .find(|e| e.feature == feature)
            .map_or_else(Graphics::default, |e| e.graphics)
    }

    /// The stored override of a face (empty when none).
    pub fn of_face(&self, face: &FaceName) -> Graphics {
        self.faces
            .iter()
            .find(|e| e.face == *face)
            .map_or_else(Graphics::default, |e| e.graphics)
    }

    /// Stores the graphics of a feature; empty graphics remove the entry.
    pub fn set(&mut self, feature: FeatureId, graphics: Graphics) {
        self.features.retain(|e| e.feature != feature);
        if !graphics.is_empty() {
            self.features.push(FeatureGraphics { feature, graphics });
            self.features.sort_by_key(|e| e.feature);
        }
    }

    /// Stores the override of a face; empty graphics remove the entry.
    pub fn set_face(&mut self, face: FaceName, graphics: Graphics) {
        self.faces.retain(|e| e.face != face);
        if !graphics.is_empty() {
            self.faces.push(FaceGraphics { face, graphics });
            self.faces.sort_by_key(|e| e.face);
        }
    }

    /// The look of a face with the override `own` that `maker` made in the
    /// body `body`: its own, else that of the feature that made it (for a
    /// pattern's copy the pattern, which is the `feature` of the name), else
    /// the body's, else the default. Colour and opacity are inherited
    /// independently. All faces of a body: [`GraphicsTable::looks`].
    pub fn look_over(&self, own: Graphics, body: FeatureId, maker: FeatureId) -> FaceLook {
        let chain = [own, self.of(maker), self.of(body)];
        FaceLook {
            color: chain.iter().find_map(|g| g.fill),
            opacity: chain.iter().find_map(|g| g.opacity).unwrap_or(100),
            material: None,
        }
    }

    /// `own` with fill and opacity such that a face or feature whose
    /// `inherited` look it has looks like `from`: what it inherits alike stays
    /// inherited.
    pub fn filled_like(own: Graphics, inherited: FaceLook, from: FaceLook) -> Graphics {
        let fill = (inherited.color != from.color).then(|| from.color.unwrap_or(DEFAULT_FILL));
        let opacity = (inherited.opacity != from.opacity).then_some(from.opacity);
        Graphics {
            fill,
            opacity,
            ..own
        }
    }

    /// The look of the lines of a sketch.
    pub fn line_look(&self, sketch: FeatureId) -> LineLook {
        let g = self.of(sketch);
        LineLook {
            color: g.line_color,
            width: g.line_width.unwrap_or(LineWidth::Medium),
            line_type: g.line_type.unwrap_or(LineType::Solid),
        }
    }
}
