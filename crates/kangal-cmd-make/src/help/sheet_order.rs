// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tool library: files for the cutter and the table of bends
//! (docs/design/sheet-order.md).

use super::{en, Dev, Text, ToolHelp, NONE};

const NOTES: &[&str] = &["docs/design/sheet-order.md"];

const STEPS: &[Text] = &[
    en("Click Files for the Cutter. Every sheet metal body is listed once, with how many are needed; what cannot be laid flat is named."),
    en("Click pieces you do not want, or choose one material and thickness."),
    en("Say how bends are marked and what is written on the pieces."),
    en("Write the files. Each piece gets a DXF at 1:1; a list with counts, sizes and masses lies beside them."),
];

const INPUTS: &[Text] = &[
    en("Name of a file and Written on the piece take {name}, {number}, {revision}, {material}, {thickness} and {count}."),
    en("All in one archive: one zip in place of single files."),
    en("Under More: how a piece lies, inches, and the names of the layers your cutter wants."),
];

const FILES: ToolHelp = ToolHelp {
    id: "make_sheet_files",
    summary: en("Writes a cut file for each sheet metal piece, with how many of it are needed and a list."),
    when: en("To order the sheets of a part or, from its window, of a whole product."),
    steps: STEPS,
    inputs: INPUTS,
    creates: en("Files. How each piece looked is kept with the part or product in front, so that the next order tells what changed. Openings are in the file before the outline, so that a cutter that goes by the file does not lose the piece first."),
    shortcuts: NONE,
    tips: en("Outline, openings, bends up, bends down, texts, engraved marks and the signs of stamps are on layers of their own: let the cutter engrave the marks and leave the signs. Not only to be cut names the pieces with stamps, marks or a rolled form. A text goes to the widest place that no bend crosses and gets smaller to fit; below 2 mm it is left out and the piece is named. The features the flat pattern lacks are named too."),
    dev: Dev {
        code: "commands::sheet_files::SheetFiles, Workspace::{feed_sheet_order, apply_sheet_order}, sheet_metal::cut_piece, export::dxf::cut",
        files: &[
            "crates/kangal-cmd-make/src/commands/sheet_files.rs",
            "crates/kangal-core/src/sheet_order.rs",
            "crates/kangal-core/src/workspace_sheet_order.rs",
            "crates/kangal-model/src/sheet_metal/cut_file.rs",
            "crates/kangal-exchange/src/export/dxf/cut.rs",
        ],
        events: "run; select f_sho_pieces / f_sho_only (List); f_sho_beside (List, to read); press f_sho_changed; set_field f_sho_products (Integer), f_sho_folds / f_sho_lay (Choice), f_sho_end / f_sho_height (Length), f_sho_packed / f_sho_notes / f_sho_turned / f_sho_inches (Bool); set_text f_sho_text, f_sho_name, f_sho_layer_*; press f_sho_write -> FileRequest::ExportFiles or Export (zip); f_sho_result",
        data: "Cx::sheet_order (Bridge: pieces, left_out, order, result), DocState::shop (ShopNotes::ordered)",
        kernel: "FlatPattern",
        tests: &["crates/kangal-commands/tests/assembly/session_sheet_order_tests.rs::the_sheets_of_a_product_are_counted_and_written", "crates/kangal-commands/tests/sheet_metal/session_sheet_shop_floor_tests.rs::marks_and_stamps_go_to_the_cutter_on_their_layers"],
        notes: NOTES,
    },
};

pub const ENTRIES: &[ToolHelp] = &[
    FILES,
    ToolHelp {
        id: "asm_sheet_files",
        when: en("To order the sheets of a product: every part is counted in all its places, those of sub-products times how often the sub-product is there."),
        tips: en("What the part list leaves out or what is switched off is not counted. Parts whose files are not open are named. Outline, openings, bends up, bends down, texts, engraved marks and the signs of stamps are on layers of their own; pieces that are not only to be cut are named."),
        ..FILES
    },
    ToolHelp {
        id: "make_bend_table",
        summary: en("Lists the bends of a sheet metal body in the order they are made, with what the press needs, and looks for an order that can be made."),
        when: en("Before a part goes to the press brake."),
        steps: &[
            en("Select the body; the only one of the part is taken by itself."),
            en("Click Propose an order, or choose a row and move it with Earlier and Later."),
            en("Click a row to see the part after that bend; type 1.5 at Bends made to see the second one half open."),
            en("Save the table for the shop."),
        ],
        inputs: &[
            en("Springback: by the metal of the body, or by the percent your shop knows."),
            en("Punches, beam and dies are those of the Shop: a straight punch unless its table has others."),
        ],
        creates: en("OK keeps the order with the part. When a bend changes, the window names it the next time. The shape of the part does not change."),
        shortcuts: NONE,
        tips: en("The order is the one the check Sheet Metal gives; one you choose is held against the same press and is then told there, too. The frame of the press beside the beam is not looked at. Check the first piece. Bends in one line that are alike are made together. The folds of a transition are listed from its seam on, without a picture or a proposed order."),
        dev: Dev {
            code: "commands::bend_table::BendTable, kangal_make::sheet::{bend_rows, press, search, springback}, SheetPart::opened",
            files: &[
                "crates/kangal-cmd-make/src/commands/bend_table.rs",
                "crates/kangal-make/src/sheet/bend_rows.rs",
                "crates/kangal-make/src/sheet/press.rs",
                "crates/kangal-make/src/sheet/search.rs",
                "crates/kangal-make/src/sheet/springback.rs",
                "crates/kangal-kernel/src/sheet/opened.rs",
            ],
            events: "run; click (SelFilter::Body); select f_bent_rows (List); press f_bent_propose / f_bent_earlier / f_bent_later / f_bent_save; set_field f_bent_step / f_bent_percent (Number), f_bent_spring / f_bent_told (Choice), f_bent_wide (Bool); ok keeps the settings / cancel",
            data: "DocState::shop (ShopNotes::bends)",
            kernel: "SheetPart::opened, FlatPattern::bend_lines",
            tests: &[
                "crates/kangal-commands/tests/assembly/session_sheet_order_tests.rs::a_bracket_is_turned_over_between_its_bends",
                "crates/kangal-commands/tests/sheet_metal/session_sheet_shop_floor_tests.rs::the_folds_of_a_transition_are_in_the_table",
                "crates/kangal-make/src/tests/sheet.rs::the_lips_of_a_channel_come_before_its_walls",
            ],
            notes: NOTES,
        },
    },
];
