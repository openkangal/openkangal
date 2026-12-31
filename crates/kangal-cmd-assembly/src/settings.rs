// SPDX-License-Identifier: AGPL-3.0-or-later
//! The page of Tools > Options of the Assembly workbench
//! (docs/design/options.md): what the move tools start with.

use kangal_core::options::table::ASSEMBLY;
use kangal_core::options::{Row, RowKind};

/// Manipulation moves only as far as the constraints leave free.
pub static RESPECT: Row = Row::new(
    "o_asm_respect",
    "move_with_constraints",
    &ASSEMBLY,
    "og_moving",
    RowKind::Flag(false),
);

/// Smart Move leaves the constraint it snapped by.
pub static SMART_CREATE: Row = Row::new(
    "o_asm_smart_create",
    "smart_move_constraint",
    &ASSEMBLY,
    "og_moving",
    RowKind::Flag(true),
);

/// A constraint moves its components as soon as it is made.
pub static UPDATE_AT_ONCE: Row = Row::new(
    "o_asm_at_once",
    "constraint_updates_at_once",
    &ASSEMBLY,
    "og_constraints",
    RowKind::Flag(false),
);

pub const ROWS: &[Row] = &[RESPECT, SMART_CREATE, UPDATE_AT_ONCE];

pub const TEXTS: &[(&str, &str, &str)] = &[
    ("og_moving", "Moving components", ""),
    ("o_asm_respect", "Manipulation respects constraints", ""),
    ("o_asm_smart_create", "Smart Move makes the constraint", ""),
    ("o_asm_at_once", "Update at once", ""),
    (
        "o_asm_at_once_help",
        "What the constraint windows start with; a choice made there holds until the program ends.",
        "",
    ),
    (
        "o_asm_respect_help",
        "What the tool starts with; its own switch still changes it.",
        "",
    ),
    (
        "o_asm_smart_create_help",
        "What the tool starts with; its own switch still changes it.",
        "",
    ),
];
