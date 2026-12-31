// SPDX-License-Identifier: AGPL-3.0-or-later
//! Module `found_features`: Find Features of Part Design
//! (docs/design/found-features.md).

use crate::commands::found_features::FoundFeaturesCommand;
use crate::registry::icon::{Ink::*, Stroke};
use crate::registry::{Cmd, Registrar};
use crate::workbench::WorkbenchId::PartDesign as PD;

pub fn register(r: &mut Registrar) {
    r.command(
        Cmd::new("found_features")
            .on(PD)
            .create(|cx| Box::new(FoundFeaturesCommand::new(cx)))
            .order(949),
    );
    r.item("tb_surface_based", 47, "found_features");
    r.strings(TEXT);
    r.icons(&[("found_features", ICON)]);
    r.help(crate::help::found_features::ENTRIES);
}

/// A plate out of which a hole goes up into a list.
const ICON: &[Stroke] = &[
    Stroke::Line(
        Plain,
        &[
            (0.06, 0.92),
            (0.6, 0.92),
            (0.6, 0.6),
            (0.06, 0.6),
            (0.06, 0.92),
        ],
    ),
    Stroke::Line(Accent, &[(0.24, 0.6), (0.24, 0.92)]),
    Stroke::Line(Accent, &[(0.42, 0.6), (0.42, 0.92)]),
    Stroke::Line(Accent, &[(0.33, 0.5), (0.33, 0.14), (0.52, 0.14)]),
    Stroke::Line(Accent, &[(0.45, 0.07), (0.53, 0.14), (0.45, 0.21)]),
    Stroke::Line(Plain, &[(0.62, 0.14), (0.94, 0.14)]),
    Stroke::Line(Plain, &[(0.62, 0.28), (0.94, 0.28)]),
    Stroke::Line(Plain, &[(0.62, 0.42), (0.94, 0.42)]),
];

#[rustfmt::skip]
const TEXT: &[(&str, &str, &str)] = &[
    ("found_features", "Find Features", ""),
    ("prompt_found_find", "Click Find to look for features in the body in work", ""),
    ("prompt_found_features", "Click rows, or faces in the view, to choose what becomes a feature; then OK", ""),
    ("f_found_round", "Rounds and Chamfers Up to", ""),
    ("f_found_find", "Find", ""),
    ("f_found_holes", "Holes", ""),
    ("f_found_outlines", "Pockets and Bosses", ""),
    ("f_found_edges", "Rounds and Chamfers", ""),
    ("f_found_list", "Found (marked: becomes a feature)", ""),
    ("f_found_all", "All, or None", ""),
    ("f_found_state", "Become Features", ""),
    ("f_found_note", "Note", ""),
    ("found_state", "{} of {}", ""),
    ("found_hole", "Hole", ""),
    ("found_tapered", "Tapered hole", ""),
    ("found_counterbored", "Counterbored hole", ""),
    ("found_countersunk", "Countersunk hole", ""),
    ("found_counterdrilled", "Counterdrilled hole", ""),
    ("found_pocket", "Pocket", ""),
    ("found_opening", "Opening", ""),
    ("found_boss", "Boss", ""),
    ("found_round", "Round", ""),
    ("found_chamfer", "Chamfer", ""),
    ("found_diameter", "Ø {}", ""),
    ("found_deep", "{} deep", ""),
    ("found_through", "through", ""),
    ("found_head", "head Ø {}", ""),
    ("found_cone", "cone {}", ""),
    ("found_lean", "taper {}", ""),
    ("found_tip", "tip {}", ""),
    ("found_high", "{} high", ""),
    ("found_radius", "R {}", ""),
    ("found_length", "{}", ""),
    ("found_angle", "at {}", ""),
    ("found_wide", "{} wide", ""),
    ("found_left", "not chosen", ""),
    ("found_shape", "stays, a face of another form is among its faces", ""),
    ("found_steps", "stays, its steps are those of no hole, pocket or boss", ""),
    ("found_crossed", "stays, another opening passes through it", ""),
    ("found_leans", "stays, it leans to the face it starts on", ""),
    ("found_drafted", "stays, its walls lean", ""),
    ("found_round_face", "stays, its outline lies on a curved face", ""),
    ("found_outline", "stays, its outline has a free-form curve", ""),
    ("found_open", "stays, the faces around it do not close over it", ""),
    ("found_no_edge", "stays, the faces beside it leave no edge without it", ""),
    ("found_other", "stays, a feature of these sizes gives another solid", ""),
    ("err_found_no_body", "There is no solid to look at: open or import one first", ""),
    ("err_found_stopped", "Stopped: nothing was changed", ""),
    ("err_found_look", "Look at the list; OK again makes the marked rows features", ""),
    ("err_found_none", "Nothing is marked to become a feature", ""),
    ("err_found_stays", "This one stays faces of the solid; its row says why", ""),
    ("err_found_no_such", "This face belongs to no row of the list", ""),
    ("err_found_needs", "Some of these can only be made together with rows that are not marked: mark what stands on them too", ""),
    ("err_found_together", "One by one the features give this solid, together they do not: mark fewer rows", ""),
    ("err_found_store", "The plain solid cannot be stored", ""),
];
