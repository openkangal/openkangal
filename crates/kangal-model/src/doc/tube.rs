// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a rib or slot has beside its everyday values (docs/design/tubes.md):
//! corners, a path typed as points, a section without a sketch, a size that
//! changes on the way, longer ends, and a hollow that stays open where it meets
//! the body.

use super::Reference;
use serde::{Deserialize, Serialize};

/// The choices about a sweep that most leave alone. The default is a sweep
/// along a tangent-continuous curve with a drawn profile.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct RibMore {
    /// What becomes of corners between lines; `None`: they are refused.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub corner: Option<PathCorner>,
    /// The path as points (mm), used while there is no center curve.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub points: Vec<[f64; 3]>,
    /// The points go back to the first.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub closed: bool,
    /// The section in place of a drawn profile.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub section: Option<BarSection>,
    /// The turn of that section about the path (radians): at 0 its height
    /// points up, on a vertical path along y.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub turn: Option<f64>,
    /// The size at the end against that at the start.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub end_size: Option<f64>,
    /// The line that leads the size and the turn.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub guide: Option<Reference>,
    /// How much longer (below 0: shorter) it is than its path at the start and
    /// at the end (mm).
    #[serde(default, skip_serializing_if = "is_even")]
    pub longer: [f64; 2],
    /// Whether a hollow profile opens the body it meets.
    #[serde(default, skip_serializing_if = "Hollow::is_closed")]
    pub hollow: Hollow,
}

fn is_even(longer: &[f64; 2]) -> bool {
    *longer == [0.0; 2]
}

impl RibMore {
    pub fn is_plain(&self) -> bool {
        *self == RibMore::default()
    }
}

/// A corner of the path between two lines.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum PathCorner {
    /// Both legs are cut at half the angle.
    Mitre,
    /// Bent with this radius of the path (mm).
    Round { radius: f64 },
    /// Several cuts round an arc of this radius.
    Segments { radius: f64, cuts: u32 },
}

/// The section of a tube or bar (mm).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum BarSection {
    /// Round; `inner` 0: a full bar.
    Round { outer: f64, inner: f64 },
    /// Rectangular; `wall` 0: a full bar. `radius` rounds the outer corners.
    Rectangle {
        width: f64,
        height: f64,
        wall: f64,
        radius: f64,
    },
    /// A size of a family of steel profiles of the standard library.
    Stock { family: String, size: String },
}

/// Whether the hollow of the profile goes on through the body.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Hollow {
    /// It ends where the body begins.
    #[default]
    Closed,
    /// Through the first wall at each end.
    FirstWall,
    /// Through all that lies ahead.
    Through,
}

impl Hollow {
    pub const ALL: [Hollow; 3] = [Hollow::Closed, Hollow::FirstWall, Hollow::Through];

    fn is_closed(&self) -> bool {
        *self == Hollow::Closed
    }
}
