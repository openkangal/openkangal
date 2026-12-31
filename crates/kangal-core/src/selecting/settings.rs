// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a user may set for selecting (docs/design/selection.md §6). The
//! values are kept in the options and read there; the commands that switch
//! one write it there. The defaults are how picking behaved before.

use super::going_on::CHAIN_TURN;
use super::Scope;
use crate::command::TrapMode;
use crate::options::table::{SELECTION, SKETCHER};
use crate::options::{Options, Row, RowKind};

/// How near an edge the cursor picks it, in screen points. A corner is
/// picked one point farther.
pub static PICK_RADIUS: Row = Row::new(
    "o_sel_radius",
    "pick_radius",
    &SELECTION,
    "og_picking",
    RowKind::Number {
        default: 6.0,
        min: 3.0,
        max: 20.0,
    },
);

/// What a click would pick is highlighted under the cursor.
pub static PRESELECTION: Row = Row::new(
    "o_sel_preselection",
    "preselection",
    &SELECTION,
    "og_picking",
    RowKind::Flag(true),
);

/// A trap also catches what a face hides.
pub static TRAP_THROUGH: Row = Row::new(
    "o_sel_through",
    "trap_through",
    &SELECTION,
    "og_trap",
    RowKind::Flag(true),
);

/// What the trap catches when the program starts.
pub static TRAP_RULE: Row = Row::new(
    "o_sel_rule",
    "trap_rule",
    &SELECTION,
    "og_trap",
    RowKind::Choice {
        names: &["inside", "touching", "outside", "outside_touching"],
        labels: &[
            "opt_trap_inside",
            "opt_trap_touching",
            "opt_trap_outside",
            "opt_trap_outside_touching",
        ],
        default: 0,
    },
);

/// Where picking reaches when the program starts.
pub static SCOPE: Row = Row::new(
    "o_sel_scope",
    "pick_scope",
    &SELECTION,
    "og_picking",
    RowKind::Choice {
        names: &["everywhere", "part", "body"],
        labels: &["scope_all", "scope_part", "scope_body"],
        default: 0,
    },
)
.advanced();

/// In the Sketcher a drag that begins on geometry draws the trap instead of
/// moving the geometry.
pub static ABOVE_GEOMETRY: Row = Row::new(
    "o_sel_above",
    "trap_above_geometry",
    &SKETCHER,
    "og_trap",
    RowKind::Flag(false),
)
.advanced();

pub const ROWS: &[Row] = &[
    PICK_RADIUS,
    PRESELECTION,
    CHAIN_TURN,
    TRAP_THROUGH,
    TRAP_RULE,
    SCOPE,
    ABOVE_GEOMETRY,
];

/// The setting command `id` switches, and whether the command is on when
/// the setting is.
pub fn switched_by(id: &str) -> Option<(&'static Row, bool)> {
    Some(match id {
        "trap_above_geometry" => (&ABOVE_GEOMETRY, true),
        "trap_visible_only" => (&TRAP_THROUGH, false),
        "select_preselection" => (&PRESELECTION, true),
        _ => return None,
    })
}

/// The scope of the options.
pub fn scope(o: &Options) -> Scope {
    [Scope::All, Scope::Part, Scope::Body][o.choice(&SCOPE)]
}

/// The trap of the options.
pub fn trap_mode(o: &Options) -> TrapMode {
    [
        TrapMode::Inside,
        TrapMode::Intersecting,
        TrapMode::Outside,
        TrapMode::OutsideIntersecting,
    ][o.choice(&TRAP_RULE)]
}
