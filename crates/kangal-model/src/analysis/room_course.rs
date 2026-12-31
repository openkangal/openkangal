// SPDX-License-Identifier: AGPL-3.0-or-later
//! The pressure in a closed room over the run (docs/design/closed-rooms.md).

use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct RoomCourse {
    /// What the room is called.
    pub name: String,
    /// How far the run was, then the pressure above that outside, MPa.
    pub points: Vec<[f64; 2]>,
}
