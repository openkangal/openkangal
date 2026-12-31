// SPDX-License-Identifier: AGPL-3.0-or-later
//! Where the cells of a flow are, and how small they get by themselves
//! (docs/design/flow-following.md, docs/design/flow-sections.md).

use serde::{Deserialize, Serialize};

/// What a flow is computed on.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub enum FlowSection {
    /// The whole room.
    #[default]
    Whole,
    /// A section square to `axis` (0 to 2 for x, y, z) at `at` on it, mm: what goes on alike
    /// along the axis.
    Flat { axis: u8, at: f64 },
    /// A slice around `axis` through `through`, mm: what is round.
    Round { axis: u8, through: [f64; 3] },
}

impl FlowSection {
    pub const KEYS: &'static [&'static str] = &[
        "ana_flow_section_whole",
        "ana_flow_section_flat",
        "ana_flow_section_round",
    ];
    pub const AXES: &'static [&'static str] =
        &["ana_flow_axis_x", "ana_flow_axis_y", "ana_flow_axis_z"];

    pub fn index(self) -> usize {
        match self {
            FlowSection::Whole => 0,
            FlowSection::Flat { .. } => 1,
            FlowSection::Round { .. } => 2,
        }
    }

    /// The usual one of each kind.
    pub fn of_index(index: usize) -> FlowSection {
        match index {
            1 => FlowSection::Flat { axis: 2, at: 0.0 },
            2 => FlowSection::Round {
                axis: 2,
                through: [0.0; 3],
            },
            _ => FlowSection::Whole,
        }
    }

    pub fn axis(self) -> Option<u8> {
        match self {
            FlowSection::Whole => None,
            FlowSection::Flat { axis, .. } | FlowSection::Round { axis, .. } => Some(axis),
        }
    }

    pub(super) fn is_usable(&self) -> bool {
        match self {
            FlowSection::Whole => true,
            FlowSection::Flat { axis, at } => *axis < 3 && at.is_finite(),
            FlowSection::Round { axis, through } => {
                *axis < 3 && through.iter().all(|v| v.is_finite())
            }
        }
    }
}

/// Cells get smaller where a steady flow wants it, until its numbers stand.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct FlowRefine {
    /// How often at most.
    pub rounds: u32,
    /// It ends when no number moves by more than this part, twice running.
    pub within: f64,
    /// For forces and losses, not for the picture as a whole.
    pub numbers: bool,
}

impl FlowRefine {
    pub const USUAL: FlowRefine = FlowRefine {
        rounds: 4,
        within: 0.01,
        numbers: true,
    };
    pub const ROUNDS: [u32; 2] = [1, 8];

    pub(super) fn is_usable(&self) -> bool {
        let [least, most] = FlowRefine::ROUNDS;
        (least..=most).contains(&self.rounds) && self.within > 0.0 && self.within < 1.0
    }
}

/// Cells at a face that bends are so small that it turns by no more than an angle in one.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct FlowBending {
    /// Degrees.
    pub angle: f64,
    /// None is made smaller than this for it, mm.
    pub least: f64,
}

impl FlowBending {
    pub const USUAL: FlowBending = FlowBending {
        angle: 15.0,
        least: 0.1,
    };

    pub(super) fn is_usable(&self) -> bool {
        self.angle > 0.0 && self.angle <= 90.0 && self.least > 0.0 && self.least.is_finite()
    }
}

/// Gaps in the bodies up to a width are closed, so that the flow does not run out.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct FlowClosing {
    /// mm.
    pub gap: f64,
    /// A place in the room the fluid has, mm.
    pub inner: [f64; 3],
}

impl FlowClosing {
    pub const USUAL: FlowClosing = FlowClosing {
        gap: 0.5,
        inner: [0.0; 3],
    };

    pub(super) fn is_usable(&self) -> bool {
        self.gap > 0.0 && self.gap.is_finite() && self.inner.iter().all(|v| v.is_finite())
    }
}
