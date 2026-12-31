// SPDX-License-Identifier: AGPL-3.0-or-later
//! The commands around a sheet order, their texts and icons (docs/design/
//! sheet-order.md): `(key, English, Turkish)`; English only for now.

use crate::commands::{bend_table::BendTable, sheet_files::SheetFiles};
use crate::registry::icon::{Icon, Ink::*, Stroke};
use crate::registry::{Cmd, Registrar};
use crate::workbench::WorkbenchId::{Assembly, PartDesign};

pub(super) fn register(r: &mut Registrar, group: &'static str) {
    r.command(
        Cmd::new("make_bend_table")
            .on(PartDesign)
            .create(|_| Box::<BendTable>::default())
            .order(1520),
    );
    r.command(
        Cmd::new("make_sheet_files")
            .on(PartDesign)
            .create(|_| Box::new(SheetFiles::new(false)))
            .order(1521),
    );
    r.command(
        Cmd::new("asm_sheet_files")
            .on(Assembly)
            .create(|_| Box::new(SheetFiles::new(true)))
            .order(1522),
    );
    r.item(group, 20, "make_bend_table");
    r.item(group, 30, "make_sheet_files");
    r.item("tb_space_analysis", 67, "asm_sheet_files");
    r.help(crate::help::sheet_order::ENTRIES);
    r.icons(ICONS);
    r.strings(TEXT);
}

#[rustfmt::skip]
const TEXT: &[(&str, &str, &str)] = &[
    ("make_sheet_files", "Files for the Cutter", ""),
    ("asm_sheet_files", "Files for the Cutter", ""),
    ("prompt_sheet_files", "Click a piece to leave it out or take it in, then write the files", ""),
    ("f_sho_pieces", "Pieces", ""),
    ("f_sho_pieces_help", "Every sheet metal body once, with how many of it are needed. Click one to leave it out or take it in again.", ""),
    ("f_sho_only", "Only", ""),
    ("sho_all", "All of them", ""),
    ("f_sho_left", "Not among them", ""),
    ("sho_not_open", "the part is not open", ""),
    ("sho_no_sheet", "no sheet metal", ""),
    ("sho_no_flat", "it cannot be laid flat", ""),
    ("f_sho_beside", "Not only to be cut", ""),
    ("f_sho_beside_help", "What your cutter does not make, or must not cut through. The same is said in the list beside the files.", ""),
    ("sho_stamps", "stamps to be pressed: {}", ""),
    ("sho_marks", "marks to be engraved, not cut: {}", ""),
    ("sho_below", "of them on the side that lies below: {}", ""),
    ("sho_rolled", "to be rolled, there are no bend lines", ""),
    ("f_sho_products", "Products to be made", ""),
    ("f_sho_folds", "Bend lines", ""),
    ("f_sho_folds_help", "On layers of their own, up and down apart. Their ends are enough for the press and show less on the piece.", ""),
    ("sho_whole", "Whole", ""),
    ("sho_ends", "Only their ends", ""),
    ("sho_none", "None", ""),
    ("f_sho_end", "Length of an end", ""),
    ("f_sho_text", "Written on the piece", ""),
    ("f_sho_height", "Its height", ""),
    ("f_sho_name", "Name of a file", ""),
    ("f_sho_name_help", "In braces stands what is put in for each piece: {name}, {number}, {revision}, {material}, {thickness}, {count}.", ""),
    ("f_sho_packed", "All in one archive", ""),
    ("f_sho_said", "Order", ""),
    ("sho_said", "{} files, {} pieces, {} of sheet without what falls away", ""),
    ("f_sho_write", "Write the files", ""),
    ("f_sho_result", "Written", ""),
    ("f_sho_lay", "How a piece lies", ""),
    ("f_sho_lay_help", "Turned in its file. As drawn keeps the direction of rolling you drew it in.", ""),
    ("sho_as_drawn", "As drawn", ""),
    ("sho_long_side", "Its longest side along X", ""),
    ("sho_least_box", "In the least box", ""),
    ("f_sho_notes", "What to bend beside each line", ""),
    ("f_sho_turned", "Seen from the other side", ""),
    ("f_sho_inches", "In inches", ""),
    ("f_sho_layer_outer", "Layer of the outline", ""),
    ("f_sho_layer_inner", "Layer of openings", ""),
    ("f_sho_layer_up", "Layer of bends up", ""),
    ("f_sho_layer_down", "Layer of bends down", ""),
    ("f_sho_layer_text", "Layer of texts", ""),
    ("f_sho_layer_mark", "Layer of marks", ""),
    ("f_sho_layer_stamp", "Layer of signs of stamps", ""),
    ("f_sho_layer_help", "As your cutter wants it. Two may have the same. Empty it for the usual name.", ""),
    ("err_sho_layer", "The name of a layer has letters, digits, - and _ only", ""),
    ("sho_in", "Yes", ""),
    ("sho_out", "No", ""),
    ("sho_col_length", "Length", ""),
    ("sho_col_width", "Width", ""),
    ("sho_col_file", "File", ""),
    ("sho_col_note", "Look at", ""),
    ("sho_col_since", "Since the last order", ""),
    ("sho_changed", "changed", ""),
    ("sho_new", "new", ""),
    ("sho_same", "the same", ""),
    ("f_sho_changed", "Take only what is new or changed", ""),
    ("sho_lacks", "features made after the sheet are not in it", ""),
    ("sho_no_room", "no room for the text", ""),
    ("make_bend_table", "Bend Table", ""),
    ("prompt_make_bend_table", "Select a sheet metal body; click a bend to see the part after it", ""),
    ("f_bent_body", "Sheet metal", ""),
    ("f_bent_rows", "Bends in the order they are made", ""),
    ("f_bent_rows_help", "Before and behind is how far the part reaches from the bend line when it is made: the place of the back stop on either side. A part already bent there may stand above the stop.", ""),
    ("f_bent_earlier", "Earlier", ""),
    ("f_bent_later", "Later", ""),
    ("f_bent_propose", "Propose an order", ""),
    ("f_bent_propose_help", "Looks for an order in which no wall meets a punch, the beam, the die or another wall on its way up, with the fewest turns of the part. Punches, beam and dies are those of your shop; the check Sheet Metal gives the same order.", ""),
    ("f_bent_said", "Said", ""),
    ("f_bent_step", "Bends made", ""),
    ("f_bent_step_help", "1.5: the first is made, the second is half open.", ""),
    ("f_bent_picture", "The part then", ""),
    ("f_bent_save", "Save the table", ""),
    ("f_bent_told", "Angles", ""),
    ("bent_turn", "Turn", ""),
    ("bent_inside", "Inside angle", ""),
    ("f_bent_spring", "Springback", ""),
    ("f_bent_spring_help", "By the metal: a strip bent evenly, without hardening. Expect the right size, not the right tenth of a degree: bend one piece and measure it.", ""),
    ("bent_by_metal", "By yield strength and stiffness", ""),
    ("bent_by_shop", "As the shop knows it", ""),
    ("bent_not", "Not told", ""),
    ("f_bent_percent", "Opens by %", ""),
    ("f_bent_wide", "Much wider than thick", ""),
    ("f_bent_wide_help", "A wide bend cannot become narrower: it springs back about 5 percent more.", ""),
    ("bent_meets", "After {} bends, bend {} goes up to {} and then meets {}", ""),
    ("bent_punch", "the punch", ""),
    ("bent_beam", "the beam of the press", ""),
    ("bent_die", "the die", ""),
    ("bent_wall", "another wall", ""),
    ("bent_not_looked", "Whether it can be made could not be looked at", ""),
    ("bent_col_step", "Step", ""),
    ("bent_col_bend", "Bend", ""),
    ("bent_col_way", "Way", ""),
    ("bent_col_to", "Bend to", ""),
    ("bent_col_radius", "Inner radius", ""),
    ("bent_col_length", "Length", ""),
    ("bent_col_deduction", "Deduction", ""),
    ("bent_col_before", "Before", ""),
    ("bent_col_behind", "Behind", ""),
    ("bent_col_note", "First", ""),
    ("bent_up", "Up", ""),
    ("bent_down", "Down", ""),
    ("bent_over", "turn it over", ""),
    ("bent_walls", "Walls", ""),
    ("bent_file", "bends", ""),
    ("bent_found", "This order can be made, and none takes fewer turns or changes of the punch", ""),
    ("bent_found_some", "This order can be made; not every other one was looked at", ""),
    ("bent_stuck", "No order can be made with the press and the punches of your shop", ""),
    ("bent_stuck_some", "No order was found; there are too many to look at them all", ""),
    ("bent_many", "An order is looked for up to {} bends", ""),
    ("bent_kept", "The order kept with the part", ""),
    ("bent_changed", "Changed since the order was kept: bend {}. Look at the order again; OK keeps it for the bends of now", ""),
    ("bent_other", "The part has more or fewer bends than when its order was kept: this is the order as drawn", ""),
    ("bent_folds", "Folds of a transition, from its seam on. The order is not checked, and Before and Behind are those of the flat sheet", ""),
    ("bent_by_hand", "Order by hand: it cannot be made like this", ""),
    ("bent_by_hand_good", "Order by hand: it can be made", ""),
    ("err_bent_none", "This sheet has no bends", ""),
    ("err_bent_stopped", "Stopped before an order was found", ""),
];

const ICONS: &[Icon] = &[
    ("make_bend_table", BENDS),
    ("make_sheet_files", FILES),
    ("asm_sheet_files", FILES),
];

/// A channel over rows.
const BENDS: &[Stroke] = &[
    Stroke::Line(Accent, &[(0.2, 0.08), (0.2, 0.4), (0.8, 0.4), (0.8, 0.08)]),
    Stroke::Closed(
        Plain,
        &[(0.08, 0.52), (0.92, 0.52), (0.92, 0.92), (0.08, 0.92)],
    ),
    Stroke::Line(Plain, &[(0.08, 0.72), (0.92, 0.72)]),
    Stroke::Line(Plain, &[(0.36, 0.52), (0.36, 0.92)]),
];

/// A flat piece with a bend line on a leaf.
const FILES: &[Stroke] = &[
    Stroke::Closed(
        Plain,
        &[
            (0.12, 0.06),
            (0.66, 0.06),
            (0.88, 0.28),
            (0.88, 0.94),
            (0.12, 0.94),
        ],
    ),
    Stroke::Closed(
        Accent,
        &[
            (0.24, 0.44),
            (0.76, 0.44),
            (0.76, 0.66),
            (0.5, 0.66),
            (0.5, 0.82),
            (0.24, 0.82),
        ],
    ),
    Stroke::Line(Accent, &[(0.38, 0.44), (0.38, 0.82)]),
];
