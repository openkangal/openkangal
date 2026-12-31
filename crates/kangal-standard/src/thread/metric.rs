// SPDX-License-Identifier: AGPL-3.0-or-later
//! The ISO metric thread series, coarse and fine.

use super::{ThreadForm, ThreadSize};

const fn size(name: &'static str, diameter: f64, pitch: f64) -> ThreadSize {
    ThreadSize {
        name,
        diameter,
        pitch,
        form: ThreadForm::Sixty,
    }
}

/// ISO metric coarse series, ISO 261 (diameters) with the pitches of ISO 262,
/// M1.6 to M64.
pub const METRIC_COARSE: &[ThreadSize] = &[
    size("M1.6", 1.6, 0.35),
    size("M2", 2.0, 0.4),
    size("M2.5", 2.5, 0.45),
    size("M3", 3.0, 0.5),
    size("M3.5", 3.5, 0.6),
    size("M4", 4.0, 0.7),
    size("M5", 5.0, 0.8),
    size("M6", 6.0, 1.0),
    size("M8", 8.0, 1.25),
    size("M10", 10.0, 1.5),
    size("M12", 12.0, 1.75),
    size("M14", 14.0, 2.0),
    size("M16", 16.0, 2.0),
    size("M18", 18.0, 2.5),
    size("M20", 20.0, 2.5),
    size("M22", 22.0, 2.5),
    size("M24", 24.0, 3.0),
    size("M27", 27.0, 3.0),
    size("M30", 30.0, 3.5),
    size("M33", 33.0, 3.5),
    size("M36", 36.0, 4.0),
    size("M39", 39.0, 4.0),
    size("M42", 42.0, 4.5),
    size("M45", 45.0, 4.5),
    size("M48", 48.0, 5.0),
    size("M52", 52.0, 5.0),
    size("M56", 56.0, 5.5),
    size("M60", 60.0, 5.5),
    size("M64", 64.0, 6.0),
];

/// The designations of `METRIC_COARSE`, for a dialog Choice (index = row).
pub const METRIC_COARSE_NAMES: &[&str] = &[
    "M1.6", "M2", "M2.5", "M3", "M3.5", "M4", "M5", "M6", "M8", "M10", "M12", "M14", "M16", "M18",
    "M20", "M22", "M24", "M27", "M30", "M33", "M36", "M39", "M42", "M45", "M48", "M52", "M56",
    "M60", "M64",
];

/// ISO metric fine series, ISO 261 (diameters and fine pitches): the first
/// fine pitch of each size from M1.6 to M64, and the second one where it is
/// in common use (M10 x 1, M12 x 1.25). Sorted by diameter, then by
/// falling pitch.
pub const METRIC_FINE: &[ThreadSize] = &[
    size("M1.6x0.2", 1.6, 0.2),
    size("M2x0.25", 2.0, 0.25),
    size("M2.5x0.35", 2.5, 0.35),
    size("M3x0.35", 3.0, 0.35),
    size("M3.5x0.35", 3.5, 0.35),
    size("M4x0.5", 4.0, 0.5),
    size("M5x0.5", 5.0, 0.5),
    size("M6x0.75", 6.0, 0.75),
    size("M8x1", 8.0, 1.0),
    size("M10x1.25", 10.0, 1.25),
    size("M10x1", 10.0, 1.0),
    size("M12x1.5", 12.0, 1.5),
    size("M12x1.25", 12.0, 1.25),
    size("M14x1.5", 14.0, 1.5),
    size("M16x1.5", 16.0, 1.5),
    size("M18x1.5", 18.0, 1.5),
    size("M20x1.5", 20.0, 1.5),
    size("M22x1.5", 22.0, 1.5),
    size("M24x2", 24.0, 2.0),
    size("M27x2", 27.0, 2.0),
    size("M30x2", 30.0, 2.0),
    size("M33x2", 33.0, 2.0),
    size("M36x3", 36.0, 3.0),
    size("M39x3", 39.0, 3.0),
    size("M42x3", 42.0, 3.0),
    size("M45x3", 45.0, 3.0),
    size("M48x3", 48.0, 3.0),
    size("M52x4", 52.0, 4.0),
    size("M56x4", 56.0, 4.0),
    size("M60x4", 60.0, 4.0),
    size("M64x4", 64.0, 4.0),
];

/// The designations of `METRIC_FINE`, for a dialog Choice (index = row).
pub const METRIC_FINE_NAMES: &[&str] = &[
    "M1.6x0.2",
    "M2x0.25",
    "M2.5x0.35",
    "M3x0.35",
    "M3.5x0.35",
    "M4x0.5",
    "M5x0.5",
    "M6x0.75",
    "M8x1",
    "M10x1.25",
    "M10x1",
    "M12x1.5",
    "M12x1.25",
    "M14x1.5",
    "M16x1.5",
    "M18x1.5",
    "M20x1.5",
    "M22x1.5",
    "M24x2",
    "M27x2",
    "M30x2",
    "M33x2",
    "M36x3",
    "M39x3",
    "M42x3",
    "M45x3",
    "M48x3",
    "M52x4",
    "M56x4",
    "M60x4",
    "M64x4",
];
