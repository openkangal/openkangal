// SPDX-License-Identifier: AGPL-3.0-or-later
//! What of the solids is drawn, and how (docs/design/view-display.md,
//! "Styles"). A view mode is one of these; the custom style is the user's.

use crate::command::ViewMode;
use serde::{Deserialize, Serialize};

/// How faces are drawn.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Faces {
    Shaded,
    /// Not drawn, but what is behind them is hidden.
    Hiding,
    /// Not there: everything is seen.
    None,
}

/// A render style.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct RenderStyle {
    pub faces: Faces,
    /// Faces without a colour of their own in their material's.
    pub material: bool,
    /// Edges where two faces meet at an angle, and open edges.
    pub edges: bool,
    /// Edges where two faces run into each other.
    pub smooth_edges: bool,
    /// Edges behind faces, faintly.
    pub hidden_edges: bool,
    /// The vertices.
    pub points: bool,
    /// Curves of constant parameter on curved faces: how many in each
    /// direction, 0 for none.
    pub isos: u8,
    /// How far faces are seen through, percent.
    pub transparency: u8,
}

impl Default for RenderStyle {
    fn default() -> Self {
        Self::CUSTOM
    }
}

impl RenderStyle {
    const BARE: RenderStyle = RenderStyle {
        faces: Faces::Shaded,
        material: false,
        edges: false,
        smooth_edges: false,
        hidden_edges: false,
        points: false,
        isos: 0,
        transparency: 0,
    };

    /// What the custom style is until the user changes it: something no
    /// fixed mode gives, so that choosing it is seen to do something.
    pub const CUSTOM: RenderStyle = RenderStyle {
        edges: true,
        smooth_edges: true,
        points: true,
        ..Self::BARE
    };

    pub const MAX_ISOS: u8 = 20;

    /// The style of `mode`; `custom` is the user's.
    pub fn of(mode: ViewMode, custom: RenderStyle) -> RenderStyle {
        let edged = RenderStyle {
            edges: true,
            smooth_edges: true,
            ..Self::BARE
        };
        match mode {
            ViewMode::Shading => Self::BARE,
            ViewMode::ShadingWithEdges => edged,
            ViewMode::HiddenEdges => RenderStyle {
                hidden_edges: true,
                ..edged
            },
            ViewMode::Wireframe => RenderStyle {
                faces: Faces::None,
                ..edged
            },
            ViewMode::ShadingWithMaterial => RenderStyle {
                material: true,
                ..Self::BARE
            },
            ViewMode::ShadingSharpEdges => RenderStyle {
                smooth_edges: false,
                ..edged
            },
            ViewMode::HiddenLinesRemoved => RenderStyle {
                faces: Faces::Hiding,
                ..edged
            },
            ViewMode::MaterialWithEdges => RenderStyle {
                material: true,
                ..edged
            },
            ViewMode::Custom => custom,
        }
    }

    /// Do faces hide what is behind them, for the eye and the cursor?
    pub fn hides(&self) -> bool {
        self.faces != Faces::None
    }

    /// Is any edge drawn?
    pub fn any_edges(&self) -> bool {
        self.edges || self.smooth_edges
    }
}
