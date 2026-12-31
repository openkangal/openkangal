// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a hole has beside its everyday values (docs/design/hole-extras.md): a
//! head at its far end, a head that lies under the face, ground cleared flat
//! round its mouth; and what all holes of a part share: the play of printed
//! holes and the threads of the part's own table.

use serde::{Deserialize, Serialize};

/// The choices about a hole that most leave alone.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct HoleMore {
    /// The recess where the hole leaves the material.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub far: Option<FarHead>,
    /// How far the head of the screw lies under the face: the recess is
    /// deeper by this (mm).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub under: Option<f64>,
    /// The diameter of the flat cleared round the mouth, square to the axis
    /// (mm). The depths count from the flat.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub flat: Option<f64>,
    /// The row of the part's own thread table the thread was taken from; it
    /// holds only while the thread has the row's values.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub own_thread: Option<String>,
}

impl HoleMore {
    pub fn is_plain(&self) -> bool {
        *self == HoleMore::default()
    }
}

/// The recess at the far end of a hole through the material.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum FarHead {
    /// A wider cylinder of this diameter and depth (mm).
    Bore { diameter: f64, depth: f64 },
    /// A cone of this diameter at the face (mm) and full angle (radians).
    Sink { diameter: f64, angle: f64 },
}

impl FarHead {
    pub fn diameter(&self) -> f64 {
        match self {
            FarHead::Bore { diameter, .. } | FarHead::Sink { diameter, .. } => *diameter,
        }
    }

    pub fn diameter_mut(&mut self) -> &mut f64 {
        match self {
            FarHead::Bore { diameter, .. } | FarHead::Sink { diameter, .. } => diameter,
        }
    }
}

/// What all holes of a part share.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct HoleRules {
    /// What a printer makes holes too small by: added to the diameter of every
    /// hole without a thread and without a tolerance, and to every recess (mm).
    /// The values of the holes stay as typed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub play: Option<f64>,
    /// The part's own threads.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub threads: Vec<OwnThread>,
}

impl HoleRules {
    pub fn is_empty(&self) -> bool {
        *self == HoleRules::default()
    }
}

/// A thread that is in no table of the program.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct OwnThread {
    pub name: String,
    /// The major diameter (mm).
    pub diameter: f64,
    pub pitch: f64,
    /// The diameter drilled before tapping; absent: major diameter less the
    /// pitch.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub drill: Option<f64>,
    /// The flanks stand at 55 degrees, not at 60. Absent when false.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub fifty_five: bool,
}
