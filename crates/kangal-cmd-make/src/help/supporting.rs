// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tool library: Best Way Up and Supports (docs/design/additive.md).

use super::{en, Dev, ToolHelp, NONE};

pub const ENTRIES: &[ToolHelp] = &[WAY_UP, SUPPORTS];

const NOTES: &[&str] = &["docs/design/additive.md"];

const WAY_UP: ToolHelp = ToolHelp {
    id: "make_way_up",
    summary: en("Looks for the best way up in the printer: directions all round the part, weighed by support, height, steps on the skin and hanging area."),
    when: en("Before a part is printed, when 3D Printing's list of its flat faces and axes does not have a good one, or when a smooth skin matters more than time."),
    steps: &[
        en("Click Best Way Up. The body in work is taken; click another one to look at that."),
        en("Say how much each of the four counts. The list follows, the best way first."),
        en("Click a row: the arrow shows which side is up."),
        en("Click OK: Supports opens standing so. 3D Printing takes the way over too."),
    ],
    inputs: &[
        en("Made by: which overhangs need support, and the size and speed of the machine, from the values of the shop."),
        en("Height of a layer: the steps on the skin grow with it."),
        en("Must lie on the plate, Kept clean, Kept smooth: faces of the body. Clean faces rule a way out when a support touches them, stands on them or they lie on the plate; the column on the right says what speaks against a way."),
        en("Pulled along (More): the way the part is loaded; layers part easily along it."),
        en("Directions tried all round: 0 leaves the flat faces and axes; more takes longer. Around the three best ones smaller turns are tried as well."),
    ],
    creates: en("Nothing in the part. The way up is remembered while the part is open."),
    shortcuts: NONE,
    tips: en("Each thing is measured against the part itself before it is weighed: support against its volume, height against its longest way, steps against the height of a layer, hanging area against its skin."),
    dev: Dev {
        code: "commands::way_up (WayUp)",
        files: &["crates/kangal-cmd-make/src/commands/way_up.rs", "crates/kangal-make/src/printing/search.rs", "crates/kangal-make/src/printing/wishes.rs"],
        events: "run; click (SelFilter::Body, Face or Direction); set_field f_make_up_down / _clean / _fine / _pull (Slot), f_make_up_fine_weight / _pull_weight (Number), f_make_way (Choice), f_make_up_layer (Length), f_make_up_support / _height / _steps / _hanging (Number), f_make_up_more (Integer), f_make_up_found (List: a row), f_make_up_next (Bool); ok / cancel",
        data: "none; Cx::memory (kept_up)",
        kernel: "kangal_make::printing::search",
        tests: &[
            "crates/kangal-commands/tests/making/session_supports_tests.rs::the_best_way_up_goes_on_to_the_supports",
            "crates/kangal-commands/tests/making/session_supports_tests.rs::a_clean_face_turns_the_part_on_its_side",
            "crates/kangal-make/src/tests/printing.rs::the_search_weighs_what_it_is_told_to",
        ],
        notes: NOTES,
    },
};

const SUPPORTS: ToolHelp = ToolHelp {
    id: "make_supports",
    summary: en("Makes supports below what hangs, as a body of its own that touches the part with thin necks only."),
    when: en("When the printer's own supports are too many, too firm or in the wrong place, and for metal, where supports also carry heat and hold the part down."),
    steps: &[
        en("Click Supports and choose the way up in the list; the one of Best Way Up is taken over."),
        en("Choose the form: crossing walls hold most, trees take the least material, a lattice lets powder out."),
        en("Show them, look at the material and the area that touches, change the values, and click OK."),
        en("Double-click the supports to change them, or to make them again after the part has changed."),
    ],
    inputs: &[
        en("Under what is flatter than: the angle from the horizontal; taken from the values of the shop the first time."),
        en("From one to the next: between the walls, the places a tree holds, or the struts."),
        en("Width and length of a neck: how it is cut off."),
        en("Gap beside the part: the supports pass walls of the part at this distance."),
        en("Stand on the plate only, and faces kept free: what is then not held is told with its area and drawn red."),
        en("More: gaps above and below in whole layers, and supports put on faces, or taken away, by hand. The last row on a place decides."),
    ],
    creates: en("Supports.n, an implicit body in the part; one undo step. It is measured, turned into a mesh and exported like any other, and keeps how it was made. When the part changes it says so; making it again takes a double-click and OK."),
    shortcuts: NONE,
    tips: en("A place that hangs above another part of the piece is held from there, with necks at both ends. Branches of trees that are thin for their length are counted; whether they hold is not computed."),
    dev: Dev {
        code: "commands::supports (Supports)",
        files: &["crates/kangal-cmd-make/src/commands/supports.rs", "crates/kangal-cmd-make/src/commands/support_marks.rs", "crates/kangal-cmd-make/src/edit_feature.rs", "crates/kangal-additive/src/support/mod.rs"],
        events: "run; click (SelFilter::Body or Face); set_field f_make_sup_free / _mark (Slot), f_make_sup_plate (Bool), f_make_sup_mark_kind / _where (Choice), f_make_sup_marks (List: a row), f_make_sup_above / _below / _mark_radius / f_make_up_layer (Length), f_make_ups (List: a row), f_make_sup_form (Choice), f_make_sup_angle (Angle), f_make_sup_pitch / _thick / _neck / _long / _gap (Length); press f_make_sup_show / _mark_remove; ok / cancel",
        data: "FeatureKind::Implicit (a kept grid of distances, SupportRecipe)",
        kernel: "kangal_additive::support, kangal_voxel::{distance, parts}",
        tests: &[
            "crates/kangal-commands/tests/making/session_supports_tests.rs::a_ledge_gets_supports_as_a_body_of_its_own",
            "crates/kangal-commands/tests/making/session_supports_tests.rs::supports_open_again_and_know_an_older_part",
            "crates/kangal-additive/src/tests/props.rs::each_form_holds_a_table_and_touches_it_little",
        ],
        notes: NOTES,
    },
};
