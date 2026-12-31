// SPDX-License-Identifier: AGPL-3.0-or-later
//! How the segment being drawn is to stand to another element of the
//! sketch, when the user asked for it in the contextual menu
//! (docs/design/sketch-inference.md, "Held and asked-for snaps").

use super::Hint;
use crate::sketch::Ref;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum AimKind {
    Parallel,
    Perpendicular,
    Tangent,
}

impl AimKind {
    /// The menu's entries: i18n key and what it asks for.
    pub const MENU: [(&'static str, AimKind); 3] = [
        ("snap_parallel", AimKind::Parallel),
        ("snap_perpendicular", AimKind::Perpendicular),
        ("snap_tangent", AimKind::Tangent),
    ];

    /// The symbol shown beside the cursor for it.
    pub fn hint(self) -> Hint {
        match self {
            AimKind::Parallel => Hint::Parallel,
            AimKind::Perpendicular => Hint::Perpendicular,
            AimKind::Tangent => Hint::Tangent,
        }
    }
}

/// A segment aimed at an element: parallel or perpendicular to a line or an
/// axis, or touching a curve.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Aim {
    pub kind: AimKind,
    pub to: Ref,
}
