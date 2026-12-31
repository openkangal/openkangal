// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tool library entries of Weld and Weld List (docs/design/welds.md).

use super::{en, Dev, ToolHelp};

const TESTS: &[&str] = &[
    "crates/kangal-standard/src/weld/tests.rs::grooves_take_their_metal",
    "crates/kangal-model/src/welds/tests.rs::a_fillet_of_throat_5_over_100",
    "crates/kangal-commands/tests/assembly/session_weld_tests.rs::a_weld_is_made_listed_and_weighed",
];

pub const ENTRIES: &[ToolHelp] = &[
    ToolHelp {
        id: "asm_weld",
        summary: en("Welds two parts of a product: a fillet in a corner or a butt weld between two plates, kept as a thing with a number."),
        when: en("A frame, a bracket, a tank: say once where a weld runs and how large it is. The list, the mass, the drawing and the study then take it from there."),
        steps: &[
            en("Click a face of the first part, then one of the second. For a fillet: the face that stands up and the one it stands on, on the side of the weld. All faces around a tube or box: click each. For a butt weld: the end faces of the two plates."),
            en("Choose the kind and the size. The throat to start from is 0.7 of the thinner plate, at least 3 mm: a proposal, no proof of strength."),
            en("Read below what it takes, and press OK (Enter) or Cancel (Esc)."),
        ],
        inputs: &[
            en("First part, Second part: faces, each side of one part. A click goes to the part it belongs to; a second click takes the face off."),
            en("Size given by: throat a, the height of the triangle, or leg z, along the plates. They are not the same: in a right corner a throat of 5 mm has legs of 7.1 mm. Two legs for an uneven one."),
            en("Butt welds: Gap, Blunt part of the edge, Angle (of a V the whole one, else that of one plate), Radius of the root. Not through the plate: how deep it holds."),
            en("In pieces: length of a piece and the clear way between two. What does not fit is left at both ends alike; along a closed line the gaps grow a little."),
            en("Under More: the edges it runs along, for a part of what is found or for parts that stand apart; ends left free; a raised face; welded on site; process and quality as they go on the drawing; density of the filler."),
        ],
        creates: en("A Weld.n in the tree of the product, one undo step. No part changes and no body is made: the metal counts in the mass of the product. When the parts move, the weld is laid again; the tree says when it no longer fits."),
        shortcuts: en("Double-click it in the tree to change it; Delete takes it off."),
        tips: en("Its number never changes and is not used again. Welding Symbol on a drawing and Weld in a study take that number and follow the weld. A gap between the chosen edges and the other part makes the throat smaller; the note says when it is more than a tenth. A study does not take a weld in pieces or with free ends, because it would count it as whole. Bodies inside one part cannot be welded yet, nor free-form faces."),
        dev: Dev {
            code: "commands::weld::Weld; welds; welds::lines; kangal_standard::weld",
            files: &[
                "crates/kangal-cmd-assembly/src/commands/weld/mod.rs",
                "crates/kangal-cmd-assembly/src/commands/weld/form.rs",
                "crates/kangal-cmd-assembly/src/commands/weld/drawn.rs",
                "crates/kangal-model/src/welds/mod.rs",
                "crates/kangal-model/src/welds/run.rs",
                "crates/kangal-model/src/welds/words.rs",
                "crates/kangal-model/src/welds/lines.rs",
                "crates/kangal-standard/src/weld/mod.rs",
                "crates/kangal-standard/src/weld/groove.rs",
                "crates/kangal-standard/src/weld/pieces.rs",
                "crates/kangal-core/src/product_weld_rows.rs",
            ],
            events: "run; click / click_sub_at; set_field f_weld_first, f_weld_second, f_weld_edges (Slot), f_weld_kind, f_weld_by (Choice), f_weld_throat, f_weld_leg, f_weld_leg_first, f_weld_leg_second, f_weld_gap, f_weld_land, f_weld_radius, f_weld_depth, f_weld_piece, f_weld_clear, f_weld_start, f_weld_end, f_weld_raised (Length), f_weld_angle (Angle), f_weld_partly, f_weld_broken, f_weld_site (Bool), f_weld_density (Number); set_field_text f_weld_process, f_weld_quality; ok / cancel; activate a Weld to change it",
            data: "Product::welds: Seam { id, number, name, sides, edges, bead: Fillet { size, raised } | Butt { groove, gap, land, angle, radius, depth }, start, end, pieces, on_site, process, quality, density }; Live::seams",
            kernel: "none",
            tests: TESTS,
            notes: &["docs/design/welds.md"],
        },
    },
    ToolHelp {
        id: "asm_weld_list",
        summary: en("Lists the welds of a product with size, length, parts, process, metal, wire and time."),
        when: en("To order wire, to plan the work, or to look whether a weld no longer fits its parts."),
        steps: &[
            en("Click Weld List. A click on a row shows its weld."),
            en("Set under More how much of the wire ends up in the weld, how much metal burns down in an hour and which part of the time the arc burns."),
            en("Save as a Table writes the list as a file."),
        ],
        inputs: &[en("Welds of the product, made with Weld. The three numbers under More start with 90 %, 3 kg and 30 %: usual ones for wire under gas, to be replaced by those of the shop.")],
        creates: en("Nothing in the product; a table on request."),
        shortcuts: super::NONE,
        tips: en("The minutes are the time the arc burns divided by its share of the whole time; fitting, turning and grinding of the parts are not in them."),
        dev: Dev {
            code: "commands::weld::list::WeldList; kangal_standard::weld::Work",
            files: &[
                "crates/kangal-cmd-assembly/src/commands/weld/list.rs",
                "crates/kangal-model/src/welds/words.rs",
            ],
            events: "run; set_field f_weld_list (Table), f_weld_yield, f_weld_rate, f_weld_share (Number); press f_weld_save; ok",
            data: "reads Product::welds and Live::seams",
            kernel: "none",
            tests: TESTS,
            notes: &["docs/design/welds.md"],
        },
    },
];
