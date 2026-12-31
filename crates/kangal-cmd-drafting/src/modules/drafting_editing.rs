// SPDX-License-Identifier: AGPL-3.0-or-later
//! The part of module `drafting` that works on what is placed already
//! (docs/design/drafting.md, sections 15 and 16): dimensions interrupted and
//! moved to other edges, notes made again, points listed in a table.

use crate::commands::dim_interrupt::InterruptDim;
use crate::commands::dim_reroute::Reroute;
use crate::commands::note_copies::ReplicateNote;
use crate::commands::point_table::PointTableTool;
use crate::registry::{Cmd, Registrar};
use crate::workbench::WorkbenchId::Drafting as DRW;

pub fn register(r: &mut Registrar) {
    r.command(
        Cmd::new("drw_dim_interrupt")
            .on(DRW)
            .create(|_| Box::<InterruptDim>::default()),
    );
    r.command(
        Cmd::new("drw_dim_reroute")
            .on(DRW)
            .create(|_| Box::<Reroute>::default()),
    );
    r.command(
        Cmd::new("drw_note_replicate")
            .on(DRW)
            .create(|_| Box::<ReplicateNote>::default()),
    );
    r.command(
        Cmd::new("drw_point_table")
            .on(DRW)
            .create(|_| Box::<PointTableTool>::default()),
    );
    r.item("tb_drw_tolerancing", 36, "drw_dim_interrupt");
    r.item("tb_drw_tolerancing", 38, "drw_dim_reroute");
    r.item("tb_drw_annotations", 110, "drw_note_replicate");
    r.item("tb_drw_tables", 55, "drw_point_table");
    r.help(crate::help::drafting_editing::ENTRIES);
    r.strings(TEXT);
}

const TEXT: &[(&str, &str, &str)] = &[
    ("drw_dim_interrupt", "Interrupt Extension Line", ""),
    (
        "prompt_drw_interrupt",
        "Click an extension line where the interruption begins",
        "",
    ),
    (
        "prompt_drw_interrupt_end",
        "Click where the interruption ends",
        "",
    ),
    ("f_drw_interrupted", "Dimension", ""),
    ("f_drw_dim_gaps", "Interruptions", ""),
    ("drw_dim_reroute", "Re-route Dimension", ""),
    ("prompt_drw_reroute", "Click the dimension", ""),
    ("prompt_drw_reroute_to", "Click what it is to measure", ""),
    (
        "prompt_drw_reroute_ok",
        "Click a second edge or point, or OK",
        "",
    ),
    ("f_drw_rerouted", "Dimension", ""),
    (
        "err_drw_slanted",
        "This view looks at the part aslant: lengths and angles are not true in it. Measure in a front, projection or auxiliary view, or type the value",
        "",
    ),
    (
        "drw_dims_slanted",
        "{} dimensions or coordinates are not true: the view looks at the part aslant",
        "",
    ),
    (
        "err_drw_reroute_kind",
        "This would be another kind of dimension: pick edges or points as the first ones were",
        "",
    ),
    ("drw_note_replicate", "Replicate Note", ""),
    (
        "prompt_drw_replicate",
        "Click the text, balloon or symbol to repeat",
        "",
    ),
    (
        "prompt_drw_replicate_to",
        "Click each edge that gets the same; OK ends",
        "",
    ),
    ("f_drw_replicate", "Note", ""),
    ("f_drw_replicate_made", "Made", ""),
    (
        "err_drw_replicate_kind",
        "This cannot be repeated: choose a text, a balloon or a symbol",
        "",
    ),
    ("err_drw_replicate_none", "Choose the note first", ""),
    (
        "err_drw_replicate_edge",
        "No edge here: click an edge of a view",
        "",
    ),
    ("drw_point_table", "Point Table", ""),
    (
        "prompt_drw_point_table",
        "Click the points of one view, in their order; OK makes the table",
        "",
    ),
    ("f_drw_point_count", "Points", ""),
    (
        "err_drw_no_points",
        "Click at least one point of a view",
        "",
    ),
    ("f_drw_line_type", "Line type", ""),
    ("f_drw_line_width", "Line width", ""),
    ("f_drw_line_colour", "Colour", ""),
    ("drw_line_continuous", "Continuous", ""),
    ("drw_line_dashed", "Dashed", ""),
    ("drw_line_chain", "Chain", ""),
    ("drw_line_phantom", "Chain with two dashes", ""),
    ("drw_colour_black", "Black", ""),
    ("drw_colour_grey", "Grey", ""),
    ("drw_colour_red", "Red", ""),
    ("drw_colour_blue", "Blue", ""),
    ("drw_colour_green", "Green", ""),
    ("drw_colour_orange", "Orange", ""),
    ("drw_colour_other", "Another", ""),
];
