// SPDX-License-Identifier: AGPL-3.0-or-later
//! The part of module `assembly` that welds the parts of a product
//! (docs/design/welds.md).

use crate::commands::weld::{list::WeldList, Weld};
use crate::registry::{Cmd, Registrar};
use crate::workbench::WorkbenchId::Assembly as ASM;

pub(super) fn register(r: &mut Registrar) {
    r.command(
        Cmd::new("asm_weld")
            .on(ASM)
            .create(|_| Box::new(Weld::default())),
    );
    r.command(
        Cmd::new("asm_weld_list")
            .on(ASM)
            .create(|_| Box::new(WeldList::new())),
    );
    r.item("tb_product_structure", 79, "asm_weld");
    r.item("tb_product_structure", 80, "asm_weld_list");
    r.help(crate::help::weld::ENTRIES);
    r.strings(TEXT);
}

const TEXT: &[(&str, &str, &str)] = &[
    ("asm_weld", "Weld", ""),
    ("asm_weld_title", "Weld", ""),
    ("asm_weld_list", "Weld List", ""),
    ("asm_weld_list_title", "Weld List", ""),
    (
        "prompt_asm_weld",
        "Click a face of the first part and one of the second where the weld goes; a second click takes a face off",
        "",
    ),
    ("prompt_weld_edges", "Click the edges the weld runs along; a second click takes one off", ""),
    ("prompt_asm_weld_list", "The welds of the product; click a row to show its weld", ""),
    ("f_weld_first", "First part", ""),
    ("f_weld_second", "Second part", ""),
    ("f_weld_kind", "Weld", ""),
    ("weld_fillet", "Fillet weld", ""),
    ("weld_square", "Butt, square edges", ""),
    ("weld_v", "Butt, V", ""),
    ("weld_double_v", "Butt, V from both sides", ""),
    ("weld_half_v", "Butt, one plate bevelled", ""),
    ("weld_j", "Butt, one plate with a round root", ""),
    ("weld_u", "Butt, both plates with a round root", ""),
    ("f_weld_by", "Size given by", ""),
    ("weld_by_throat", "Throat a", ""),
    ("weld_by_leg", "Leg z", ""),
    ("weld_by_legs", "Two legs", ""),
    ("f_weld_throat", "Throat a", ""),
    ("f_weld_leg", "Leg z", ""),
    ("f_weld_leg_first", "Leg on the first part", ""),
    ("f_weld_leg_second", "Leg on the second part", ""),
    ("f_weld_gap", "Gap", ""),
    ("f_weld_land", "Blunt part of the edge", ""),
    ("f_weld_angle", "Angle", ""),
    ("f_weld_radius", "Radius of the root", ""),
    ("f_weld_partly", "Not through the plate", ""),
    ("f_weld_depth", "Holds this deep", ""),
    ("f_weld_raised", "Face raised by", ""),
    ("f_weld_broken", "In pieces", ""),
    ("f_weld_piece", "Length of a piece", ""),
    ("f_weld_clear", "Clear between two pieces", ""),
    (
        "f_weld_clear_help",
        "From the end of one piece to the start of the next, not from middle to middle",
        "",
    ),
    ("f_weld_found", "Takes", ""),
    ("weld_said", "{}; length {}; metal {}, {}", ""),
    ("f_weld_note", "Note", ""),
    ("f_weld_edges", "Along these edges (empty: found)", ""),
    (
        "f_weld_edges_help",
        "Found are the edges of one side that lie on the other. Choose edges for a part of them, or where the parts stand a little apart",
        "",
    ),
    ("f_weld_start", "Left free at the start", ""),
    ("f_weld_end", "Left free at the end", ""),
    ("f_weld_site", "Welded on site", ""),
    ("f_weld_process", "Process", ""),
    ("f_weld_process_help", "As it goes on the drawing, such as 135", ""),
    ("f_weld_quality", "Quality", ""),
    ("f_weld_density", "Density of the filler", ""),
    ("f_weld_list", "Welds", ""),
    ("f_weld_total", "Together", ""),
    ("weld_total", "Length {}, metal {}, wire {}, {} minutes", ""),
    ("weld_total_without", "Not counted, because they run nowhere: {}", ""),
    ("f_weld_save", "Save as a Table", ""),
    ("f_weld_yield", "Wire that ends up in the weld, %", ""),
    ("f_weld_rate", "Metal in an hour of burning, kg", ""),
    ("f_weld_share", "Time the arc burns, %", ""),
    ("weld_col_number", "Number", ""),
    ("weld_col_kind", "Weld", ""),
    ("weld_col_size", "Size", ""),
    ("weld_col_length", "Length", ""),
    ("weld_col_parts", "Parts", ""),
    ("weld_col_process", "Process", ""),
    ("weld_col_metal", "Metal", ""),
    ("weld_col_wire", "Wire", ""),
    ("weld_col_time", "Minutes", ""),
    ("weld_col_note", "Note", ""),
    ("weld_pick_lost", "A face or an edge of the weld is no longer there", ""),
    (
        "weld_no_line",
        "No edge of one part stands in a corner on the other, or the end of the first plate is no end: choose other faces",
        "",
    ),
    ("weld_in_air", "The parts stand so far apart that the weld holds nothing", ""),
    (
        "weld_gap",
        "The parts stand apart: the throat left is more than a tenth smaller",
        "",
    ),
    ("weld_other_gap", "The plates do not stand as far apart as the gap says", ""),
    ("weld_deeper", "The weld would hold deeper than the plate is thick", ""),
    ("weld_no_groove", "This groove cannot be made in a plate so thin", ""),
    ("weld_no_room", "Nothing is left between the free ends", ""),
    ("weld_no_piece", "Not one piece fits between the ends", ""),
    ("err_weld_pick", "Click a flat or round face of a part", ""),
    ("err_weld_edge", "Click an edge", ""),
    ("err_weld_third", "A weld joins two parts: make another one for the third", ""),
    ("err_weld_sides", "Click a face of each of the two parts", ""),
    ("err_weld_size", "A size is not usable: lengths must be more than zero", ""),
    ("err_weld_gone", "This weld is no longer in the product", ""),
    (
        "err_weld_work",
        "The shares must be over 0 and up to 100 %, the metal in an hour more than zero",
        "",
    ),
    ("chk_weld_id", "the id or the number of the weld {} is used twice or not below next_id", ""),
    ("chk_weld_values", "the weld {} lacks a side or has an impossible size", ""),
];
