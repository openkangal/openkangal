// SPDX-License-Identifier: AGPL-3.0-or-later
//! Data of Move Face (docs/design/move-face.md).

use super::{yes, FeatureId, Reference};
use crate::naming::FaceName;
use serde::{Deserialize, Serialize};

/// Faces of the body moved, turned or given another radius, whatever made
/// them; their neighbours are run on or cut back to meet them.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MoveFace {
    /// The faces, by name in the body before the feature, in the order they
    /// were selected.
    pub faces: Vec<FaceName>,
    pub way: MoveWay,
    /// Faces that run smoothly on from them move with them (on by default);
    /// off: they refuse the feature.
    #[serde(default = "yes")]
    pub smooth: bool,
}

/// How the faces move.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum MoveWay {
    Shift {
        /// mm, negative the other way.
        distance: f64,
        /// `None`: square to the first face, out of the material.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        direction: Option<Reference>,
    },
    Turn {
        /// Radians, right-handed about the axis.
        angle: f64,
        /// `None`: the line through the middle of the first face along its
        /// longer side.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        axis: Option<Reference>,
    },
    /// Bores, pins and rounds take another radius where they are.
    Size { radius: f64 },
}

impl MoveFace {
    /// A new dialog: no face, 5 mm outwards.
    pub fn new() -> MoveFace {
        MoveFace {
            faces: Vec::new(),
            way: MoveWay::Shift {
                distance: 5.0,
                direction: None,
            },
            smooth: true,
        }
    }

    /// The direction or the axis picked.
    pub fn along(&self) -> Option<&Reference> {
        match &self.way {
            MoveWay::Shift { direction, .. } => direction.as_ref(),
            MoveWay::Turn { axis, .. } => axis.as_ref(),
            MoveWay::Size { .. } => None,
        }
    }

    pub fn along_mut(&mut self) -> Option<&mut Reference> {
        match &mut self.way {
            MoveWay::Shift { direction, .. } => direction.as_mut(),
            MoveWay::Turn { axis, .. } => axis.as_mut(),
            MoveWay::Size { .. } => None,
        }
    }

    /// Features whose faces, edges or elements it names.
    pub fn references(&self) -> impl Iterator<Item = FeatureId> + '_ {
        let faces = self.faces.iter().map(|n| n.feature);
        faces.chain(self.along().into_iter().flat_map(|r| r.features()))
    }
}

impl Default for MoveFace {
    fn default() -> Self {
        MoveFace::new()
    }
}
