// SPDX-License-Identifier: AGPL-3.0-or-later
//! Choices of rows and button families that tools of several workbenches show
//! alike.

use crate::workbench::Family;

/// The options of Part Design's Translation mode row, in list order
/// (`TranslationMode::ALL`).
pub const PART_TRANSLATION_MODES: &[&str] = &[
    "tr_mode_direction",
    "tr_mode_point_to_point",
    "tr_mode_coordinates",
];

/// The options of Rotation's mode row (`RotationMode::ALL`).
pub const ROTATION_MODES: &[&str] = &[
    "rot_mode_axis_angle",
    "rot_mode_two_elements",
    "rot_mode_three_points",
];

/// The Coupling list, in `SectionCoupling::ALL` order (i18n keys).
pub const MS_COUPLINGS: &[&str] = &[
    "ms_ratio",
    "ms_tangency",
    "ms_tangency_curvature",
    "ms_vertices",
];

/// Measure Between and Measure Item, one family in both INSPECT groups
/// and in Assembly Design's SPACE ANALYSIS.
pub const MEASURE: Family = Family {
    name: "fam_measure",
    commands: &["measure_between", "measure_item"],
};
