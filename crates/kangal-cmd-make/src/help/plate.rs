// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tool library: Print Plate (docs/design/additive.md).

use super::{en, Dev, ToolHelp, NONE};

pub const ENTRIES: &[ToolHelp] = &[PLATE];

const PLATE: ToolHelp = ToolHelp {
    id: "make_plate",
    summary: en("Lays bodies of the part with their supports on the plate of the printer, as many of each as asked, on as few plates as they need, and writes a file for each plate."),
    when: en("When the parts are ready to be printed: to see how many go on a plate, how long it takes, and whether each one stands."),
    steps: &[
        en("Click Print Plate. Every body is there once; supports go with the body they were made for."),
        en("Type how many of each, and the way up of those without supports."),
        en("Choose the printer and what lies under the parts; look at the plates and the messages."),
        en("Choose a plate in the list and save it as 3MF or STL."),
    ],
    inputs: &[
        en("Printed by: the room, speed and time of a layer from the values of the shop."),
        en("Gap and rim: between two parts, and to the edge of the plate."),
        en("Brim or raft: how wide, and for a raft its layers and the gap to the part."),
        en("Shrinkage and outlines moved inwards: the part is written in the sizes that come out as drawn."),
    ],
    creates: en("Nothing in the part: files. The settings are kept for the next part."),
    shortcuts: NONE,
    tips: en("Parts of like height share a plate where that needs no plate more, because the height of a plate costs its time once. Nothing is laid over or inside another part."),
    dev: Dev {
        code: "commands::plate (Plate)",
        files: &[
            "crates/kangal-cmd-make/src/commands/plate.rs",
            "crates/kangal-cmd-make/src/commands/plate_piece.rs",
            "crates/kangal-make/src/printing/plate/mod.rs",
            "crates/kangal-exchange/src/export/threemf/plate.rs",
        ],
        events: "run; set_cell f_plate_parts (row, 1: count, 2: way up); press f_plate_best; set_field f_make_way / f_nest_turns / f_plate_foot (Choice), f_nest_gap / f_nest_border / f_plate_brim / f_plate_raft_out / _gap / f_make_up_layer / f_plate_inwards (Length), f_plate_raft_layers / f_nest_tries (Integer), f_plate_shrink / _up (Number); f_plate_plates (List: a row); press f_plate_save / f_plate_save_stl; ok / cancel",
        data: "none; Cx::memory (kept rows)",
        kernel: "kangal_make::printing::plate, kangal_make::nest",
        tests: &[
            "crates/kangal-commands/tests/making/session_plate_tests.rs::copies_go_on_as_few_plates_as_they_need",
            "crates/kangal-make/src/tests/plate.rs::a_convex_shadow_is_exact_and_an_angle_keeps_its_notch",
        ],
        notes: &["docs/design/additive.md"],
    },
};
