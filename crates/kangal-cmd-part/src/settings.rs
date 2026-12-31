// SPDX-License-Identifier: AGPL-3.0-or-later
//! The settings of the Part Design tools on the page Part of Tools >
//! Options (docs/design/options.md): what their windows start with. The
//! settings of a whole part are in `kangal_core::options::table`.

use kangal_core::options::table::PART;
use kangal_core::options::{Row, RowKind};

const fn length(key: &'static str, stored: &'static str, default: f64) -> Row {
    let kind = RowKind::Length {
        default,
        min: 0.001,
        max: 100_000.0,
    };
    Row::new(key, stored, &PART, "og_new_features", kind)
}

pub static PAD_LENGTH: Row = length("o_part_pad", "pad_length", 20.0);
pub static POCKET_DEPTH: Row = length("o_part_pocket", "pocket_depth", 10.0);

pub static FILLET_RADIUS: Row = length("o_part_fillet", "fillet_radius", 5.0);
pub static CHAMFER_LENGTH: Row = length("o_part_chamfer", "chamfer_length", 1.0);
pub static SHELL_THICKNESS: Row = length("o_part_shell", "shell_thickness", 1.0);
pub static ADDED_THICKNESS: Row = length("o_part_thickness", "added_thickness", 1.0);

pub static DRAFT_ANGLE: Row = Row::new(
    "o_part_draft",
    "draft_angle",
    &PART,
    "og_new_features",
    RowKind::Angle {
        default: 5.0,
        min: 0.0,
        max: 89.0,
    },
);

/// A new pattern keeps the specifications of what it repeats.
pub static KEEP_SPECS: Row = Row::new(
    "o_part_keep_specs",
    "pattern_keep_specifications",
    &PART,
    "og_new_features",
    RowKind::Flag(false),
)
.advanced();

pub const ROWS: &[Row] = &[
    PAD_LENGTH,
    POCKET_DEPTH,
    FILLET_RADIUS,
    CHAMFER_LENGTH,
    SHELL_THICKNESS,
    ADDED_THICKNESS,
    DRAFT_ANGLE,
    KEEP_SPECS,
];

pub const TEXTS: &[(&str, &str, &str)] = &[
    ("og_new_features", "New features", ""),
    ("o_part_pad", "Length of a pad", ""),
    ("o_part_pocket", "Depth of a pocket", ""),
    ("o_part_keep_specs", "Patterns keep specifications", ""),
    ("o_part_fillet", "Radius of a fillet", ""),
    (
        "o_part_fillet_help",
        "What the window starts with; type or drag another as always.",
        "",
    ),
    ("o_part_chamfer", "Length of a chamfer", ""),
    (
        "o_part_chamfer_help",
        "What the window starts with; type or drag another as always.",
        "",
    ),
    ("o_part_shell", "Thickness of a shell", ""),
    (
        "o_part_shell_help",
        "What the window starts with; type or drag another as always.",
        "",
    ),
    ("o_part_thickness", "Thickness added to a face", ""),
    (
        "o_part_thickness_help",
        "What the window starts with; type or drag another as always.",
        "",
    ),
    ("o_part_draft", "Angle of a draft", ""),
    (
        "o_part_draft_help",
        "What the window starts with; type or drag another as always.",
        "",
    ),
    (
        "o_part_pad_help",
        "What the window starts with; type or drag another as always.",
        "",
    ),
    (
        "o_part_pocket_help",
        "What the window starts with; type or drag another as always.",
        "",
    ),
    (
        "o_part_keep_specs_help",
        "Each copy is computed anew, for example up to the next face.",
        "",
    ),
];
