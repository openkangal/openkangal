// SPDX-License-Identifier: AGPL-3.0-or-later
//! The page of Tools > Options of the Drafting workbench
//! (docs/design/options.md): what a new drawing starts with, what a new view
//! shows and where a dimension goes when it is placed with OK. What a
//! drawing already holds never changes by them.

use crate::drawing::{Orientation, Paper, Projection};
use crate::drawing_dim::Spacing;
use crate::drawing_view_look::ViewDress;
use kangal_core::options::table::DRAWING;
use kangal_core::options::{Effect, Options, Row, RowKind};

const fn sheet(
    key: &'static str,
    stored: &'static str,
    default: usize,
    names: &'static [&'static str],
    labels: &'static [&'static str],
) -> Row {
    let kind = RowKind::Choice {
        names,
        labels,
        default,
    };
    Row::new(key, stored, &DRAWING, "og_new_drawing", kind).effect(Effect::NewDocuments)
}

const fn on_sheet(key: &'static str, stored: &'static str) -> Row {
    Row::new(key, stored, &DRAWING, "og_new_drawing", RowKind::Flag(true))
        .effect(Effect::NewDocuments)
        .advanced()
}

pub static FRAME: Row = on_sheet("o_drw_frame", "drawing_frame");
pub static TITLE_BLOCK: Row = on_sheet("o_drw_block", "drawing_title_block");
/// Line widths and letters by the paper, instead of the same on every one.
pub static STYLE: Row = Row::new(
    "o_drw_style",
    "drawing_style_by_paper",
    &DRAWING,
    "og_new_drawing",
    RowKind::Flag(false),
)
.effect(Effect::NewDocuments);

const fn view(key: &'static str, stored: &'static str) -> Row {
    Row::new(key, stored, &DRAWING, "og_new_view", RowKind::Flag(false))
}

const fn distance(key: &'static str, stored: &'static str, default: f64) -> Row {
    let kind = RowKind::Length {
        default,
        min: 1.0,
        max: 100.0,
    };
    Row::new(key, stored, &DRAWING, "og_dimensions", kind).advanced()
}

pub static PAPER: Row = sheet(
    "o_drw_paper",
    "drawing_paper",
    0,
    &[
        "a0", "a1", "a2", "a3", "a4", "ansi_a", "ansi_b", "ansi_c", "ansi_d", "ansi_e",
    ],
    Paper::KEYS,
);
pub static ORIENTATION: Row = sheet(
    "o_drw_orientation",
    "drawing_orientation",
    0,
    &["landscape", "portrait"],
    Orientation::KEYS,
);
pub static PROJECTION: Row = sheet(
    "o_drw_projection",
    "drawing_projection",
    0,
    &["first_angle", "third_angle"],
    Projection::KEYS,
);

pub static HIDDEN_LINES: Row = view("o_drw_hidden_lines", "new_view_hidden_lines");
pub static AXES: Row = view("o_drw_axes", "new_view_axes");
pub static CENTER_MARKS: Row = view("o_drw_center_marks", "new_view_center_marks");
pub static THREADS: Row = view("o_drw_threads", "new_view_threads");

pub static DIMENSION_OFFSET: Row = distance("o_drw_dim_offset", "dimension_offset", 10.0);
pub static DIMENSION_SPACING: Row = distance("o_drw_dim_spacing", "dimension_spacing", 7.0);

pub const ROWS: &[Row] = &[
    PAPER,
    ORIENTATION,
    PROJECTION,
    FRAME,
    TITLE_BLOCK,
    STYLE,
    HIDDEN_LINES,
    AXES,
    CENTER_MARKS,
    THREADS,
    DIMENSION_OFFSET,
    DIMENSION_SPACING,
];

/// What a new view shows.
pub fn view_dress(o: &Options) -> ViewDress {
    ViewDress {
        hidden_lines: o.flag(&HIDDEN_LINES),
        axes: o.flag(&AXES),
        center_marks: o.flag(&CENTER_MARKS),
        threads: o.flag(&THREADS),
        ..ViewDress::default()
    }
}

/// Where dimensions go that nobody placed by hand: as the style of the drawing
/// has it, else as the options say.
pub fn spacing(cx: &kangal_core::command::Cx) -> Spacing {
    let style = cx.doc.drawing().and_then(|d| d.style.as_ref());
    let usual = Spacing {
        offset: cx.options.length(&DIMENSION_OFFSET),
        between: cx.options.length(&DIMENSION_SPACING),
    };
    crate::drawing_style::spacing(style, usual)
}

pub const TEXTS: &[(&str, &str, &str)] = &[
    ("og_new_drawing", "New drawings", ""),
    ("og_new_view", "New views", ""),
    ("og_dimensions", "Dimensions", ""),
    ("o_drw_paper", "Paper", ""),
    ("o_drw_orientation", "Orientation", ""),
    ("o_drw_projection", "Projection method", ""),
    ("o_drw_frame", "Frame", ""),
    ("o_drw_block", "Title block", ""),
    ("o_drw_style", "Lines and letters by the paper", ""),
    (
        "o_drw_style_help",
        "A0 and A1: visible edges 0.7 mm, letters 5 mm; smaller paper: 0.5 mm and 3.5 mm. Off: 0.5 mm and 3.5 mm on every paper.",
        "",
    ),
    ("o_drw_hidden_lines", "Hidden lines", ""),
    ("o_drw_axes", "Axis lines", ""),
    ("o_drw_center_marks", "Centre marks", ""),
    ("o_drw_threads", "Threads", ""),
    ("o_drw_dim_offset", "First dimension line at", ""),
    ("o_drw_dim_spacing", "Next dimension lines after", ""),
    (
        "o_drw_paper_help",
        "What the New Drawing window starts with.",
        "",
    ),
    (
        "o_drw_hidden_lines_help",
        "What a new view starts with, until a view window is left with another choice.",
        "",
    ),
    (
        "o_drw_dim_offset_help",
        "Distance on paper from the view to a dimension placed with OK or generated.",
        "",
    ),
    (
        "o_drw_dim_spacing_help",
        "Distance on paper between generated dimension lines.",
        "",
    ),
];
