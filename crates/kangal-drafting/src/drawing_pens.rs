// SPDX-License-Identifier: AGPL-3.0-or-later
//! The frame of a sheet and the pens its lines are drawn with.

use glam::DVec2;
use kangal_kernel::draw2d::{LineType, Pen};

/// The frame's distance from the paper's edge: the left (filing) margin.
pub const MARGIN_LEFT: f64 = 20.0;
/// The other margins.
pub const MARGIN: f64 = 10.0;
/// The title block's size.
pub const TITLE_BLOCK: DVec2 = DVec2::new(180.0, 36.0);

const BLACK: [u8; 3] = [0, 0, 0];

fn pen(line: LineType, width: f64) -> Pen {
    Pen {
        line,
        width,
        color: BLACK,
    }
}

/// The frame of the sheet: 0.7 continuous.
pub fn frame_pen() -> Pen {
    pen(LineType::Continuous, 0.7)
}
/// Visible edges: 0.5 continuous.
pub fn visible_pen() -> Pen {
    pen(LineType::Continuous, 0.5)
}
/// Hidden edges: 0.35 dashed.
pub fn hidden_pen() -> Pen {
    pen(LineType::Dashed, 0.35)
}
/// Axes and centre lines: 0.25 chain.
pub fn axis_pen() -> Pen {
    pen(LineType::Chain, 0.25)
}
/// Hatching, thin lines and text: 0.25 continuous.
pub fn thin_pen() -> Pen {
    pen(LineType::Continuous, 0.25)
}

/// The spacing and angle of section hatching (ISO 128-50: 45 degrees).
pub const HATCH: (f64, f64) = (std::f64::consts::FRAC_PI_4, 2.5);
