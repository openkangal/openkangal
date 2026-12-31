// SPDX-License-Identifier: AGPL-3.0-or-later
//! The part of module `part_design` that prepares the edge of a plate for its
//! weld (docs/design/welds.md, "The prepared edge").

use crate::commands::weld_edge::WeldEdge;
use crate::registry::icon::{Icon, Ink::*, Stroke};
use crate::registry::{Cmd, Registrar};
use crate::workbench::WorkbenchId::PartDesign as PD;

pub(super) fn register(r: &mut Registrar) {
    r.command(
        Cmd::new("weld_edge")
            .on(PD)
            .create(|_| Box::<WeldEdge>::default())
            .order(945),
    );
    r.item("tb_dress_up", 90, "weld_edge");
    r.help(crate::help::weld_edge::ENTRIES);
    r.icons(ICONS);
    r.strings(TEXT);
}

const ICONS: &[Icon] = &[("weld_edge", ICON)];

/// Two plates with their edges bevelled to each other.
const ICON: &[Stroke] = &[
    Stroke::Closed(
        Plain,
        &[
            (0.06, 0.3),
            (0.28, 0.3),
            (0.46, 0.62),
            (0.46, 0.7),
            (0.06, 0.7),
        ],
    ),
    Stroke::Closed(
        Plain,
        &[
            (0.94, 0.3),
            (0.72, 0.3),
            (0.54, 0.62),
            (0.54, 0.7),
            (0.94, 0.7),
        ],
    ),
    Stroke::Line(Accent, &[(0.28, 0.3), (0.46, 0.62), (0.46, 0.7)]),
];

#[rustfmt::skip]
const TEXT: &[(&str, &str, &str)] = &[
    ("weld_edge", "Weld Edge", ""),
    ("prompt_weld_edge", "Select the narrow side of the plate that is welded; then OK", ""),
    ("f_weld_edge_face", "Side of the Plate", ""),
    ("f_weld_edge_sides", "Bevelled", ""),
    ("weld_edge_one", "From one side", ""),
    ("weld_edge_both", "From both sides", ""),
    ("f_weld_edge_other", "From the Other Side", ""),
    ("f_weld_edge_angle", "Angle of This Plate", ""),
    ("f_weld_edge_land", "Land Left Blunt", ""),
    ("f_weld_edge_said", "Taken Off", ""),
    ("weld_edge_said", "Plate {} thick, bevel {} deep and {} wide, {} taken off", ""),
    ("err_weld_edge_none", "Select the narrow side of the plate that is welded", ""),
    ("err_weld_edge_flat", "Only straight edges can be prepared: select a flat side", ""),
    ("err_weld_edge_narrow", "This face is not the narrow side of a plate: it needs two long, straight edges beside each other", ""),
    ("err_weld_edge_square", "The faces of the plate do not stand square on this side: use Chamfer", ""),
    ("err_weld_edge_value", "The land has to be less than the thickness of the plate, and the angle between 0 and 80 degrees", ""),
];
