// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tool library: Part Design's BODIES group (Insert Body, Add, Remove,
//! Intersect, Assemble) and Define In Work Object.

use super::{en, Dev, ToolHelp};

const FILES: &[&str] = &[
    "crates/kangal-cmd-base/src/commands/body.rs",
    "crates/kangal-cmd-part/src/commands/boolean.rs",
    "crates/kangal-model/src/build/apply.rs",
    "crates/kangal-model/src/doc/containers.rs",
];

const NOTES: &[&str] = &["docs/design/features.md"];

/// The steps, inputs and tips the four boolean features share.
macro_rules! boolean_entry {
    ($id:expr, $summary:expr, $when:expr, $creates:expr, $box_key:expr, $target_key:expr, $kind:expr, $tests:expr) => {
        ToolHelp {
            id: $id,
            summary: en($summary),
            when: en($when),
            steps: &[
                en("Click the tool (BODIES group, Boolean Operations); the dialog opens at once. Selection first works too: with a body, a feature of one or a face of its solid selected, that body fills the first box."),
                en("First box: click the body to operate, in the tree or in the view (a click on a face takes the body that shows it)."),
                en("Second box: the target body. It shows the In Work Object's body (or PartBody when that is the body operated); click the box, then another body, to change it."),
                en("The translucent preview shows the operated body. Press OK (Enter) or Cancel (Esc). After OK the new feature is the In Work Object, in the target body, so the next features (a fillet on the result) go after it; undo gives the previous In Work Object back."),
            ],
            inputs: &[
                en("The operated body: a selection box (`SelFilter::BodyNode`)."),
                en("The target body (To, or From for Remove): a selection box."),
                en("More > More bodies: further bodies operated on the same target, each by a feature of its own after the first, in one undo step. A new boolean only."),
                en("Operation (when the feature is redefined): changes it to Add, Remove, Intersect or Assemble of the same bodies."),
                en("Note: why the bodies cannot be combined (the same body twice, PartBody operated, a body already operated, a cycle, a body without material)."),
            ],
            creates: en($creates),
            shortcuts: en("Double-click the feature in the tree, or Definition... in its context menu, to change the bodies. Delete removes the feature and gives the body back as a standalone body."),
            tips: en("A body can be operated once, never into itself or into a body that depends on it. Faces from the operated body keep their names, so later features on the result follow rebuilds. A kernel refusal (near-tangent faces) shows in the tree, red, with the faces involved."),
            dev: Dev {
                code: "commands::boolean::BooleanCommand; build::combine_bodies; Document::{add_to, move_to_end, update_order}",
                files: FILES,
                events: concat!("run; click / click_sub (SelFilter::BodyNode); set_field ", $box_key, ", ", $target_key, " (Slot); ok / cancel; activate to redefine"),
                data: $kind,
                kernel: "kangal_kernel::boolean::boolean (Unite, Subtract, Intersect)",
                tests: $tests,
                notes: NOTES,
            },
        }
    };
}

pub const ENTRIES: &[ToolHelp] = &[
    ToolHelp {
        id: "insert_body",
        summary: en("Adds a new, empty body to the part and makes it the In Work Object."),
        when: en("To model a piece of the part on its own (a boss, a tool body to remove) before combining it with PartBody by Add, Remove, Intersect or Assemble."),
        steps: &[
            en("Click Body (BODIES group). Body.2 (Body.3, ...) appears in the tree after the other bodies, underlined: it is in work."),
            en("Sketches and features made now go into it. Its solid is shown on its own until a boolean feature operates it."),
        ],
        inputs: &[],
        creates: en("A Body feature, in work. One undo step."),
        shortcuts: en("Define In Work Object in a body's context menu goes back to another body."),
        tips: en("A removing feature (Pocket, Groove, Hole, Slot, Removed Multi-sections) cannot start an empty body: OK is refused, as there is no material to remove from. Start the body with a Pad or Shaft."),
        dev: Dev {
            code: "commands::body::InsertBody; Document::{add_body, set_in_work}",
            files: FILES,
            events: "run",
            data: "FeatureKind::Body; DocState::in_work",
            kernel: "",
            tests: &[
                "crates/kangal-commands/tests/part/session_bodies_tests.rs::insert_body_adds_an_empty_body_in_work_and_new_features_go_into_it",
                "crates/kangal-commands/tests/part/session_bodies_tests.rs::insert_body_and_define_in_work_object_are_one_undo_step_each",
                "crates/kangal-app/src/app_bodies_tests.rs::insert_body_from_the_ribbon_underlines_the_new_body_in_the_tree",
            ],
            notes: NOTES,
        },
    },
    ToolHelp {
        id: "define_in_work_object",
        summary: en("Makes a body, or a feature of one, the In Work Object: new sketches and features go after it."),
        when: en("To go back to PartBody, or to another body, after Insert Body; to insert features in the middle of a body's history."),
        steps: &[
            en("Right-click a body (or the last feature of a body) in the tree and choose Define In Work Object. The body is underlined."),
            en("On a feature in the middle of a body: it is underlined, the features after it are drawn greyed and not applied (the body shows its state at that feature), and new features go right after it."),
        ],
        inputs: &[],
        creates: en("Nothing new: the In Work Object changes (saved with the part). One undo step."),
        shortcuts: en(""),
        tips: en("Define In Work Object on the body (or its last feature) applies the whole body again; what the update already made is not made again. A body consumed by a boolean (Add, Remove, Intersect, Assemble) may be made the In Work Object to change it before the boolean; a dress-up then takes only faces and edges that body has itself: one of the boolean's result alone is refused with a note naming the body and the boolean."),
        dev: Dev {
            code: "commands::body::DefineInWork; Document::set_in_work",
            files: FILES,
            events: "click (a body or feature); run",
            data: "DocState::in_work",
            kernel: "",
            tests: &[
                "crates/kangal-commands/tests/part/session_bodies_tests.rs::define_in_work_object_takes_a_body_or_a_feature_of_one",
                "crates/kangal-commands/tests/part/session_bodies_tests.rs::a_consumed_body_in_work_refuses_result_edges_with_a_reason",
                "crates/kangal-commands/tests/general/session_tree_tests.rs::in_work_on_a_feature_leaves_the_rest_of_the_body_out_and_new_features_go_after_it",
                "crates/kangal-commands/tests/general/session_tree_tests.rs::moving_the_in_work_object_back_to_the_end_runs_nothing",
                "crates/kangal-commands/tests/part/session_bodies_tests.rs::insert_body_and_define_in_work_object_are_one_undo_step_each",
            ],
            notes: NOTES,
        },
    },
    boolean_entry!(
        "boolean_add",
        "Unites a body with another one (by default PartBody): the result is the material of both.",
        "To join a piece modelled in its own body to the part.",
        "An Add feature at the end of the target body, in work; the operated body moves under it in the tree and is no longer drawn on its own. One undo step.",
        "f_bool_add",
        "f_bool_to",
        "FeatureKind::Add(BodyOperation { body })",
        &[
            "crates/kangal-commands/tests/part/session_bodies_tests.rs::add_unites_the_body_into_partbody_and_moves_it_under_the_feature",
            "crates/kangal-commands/tests/part/session_bodies_tests.rs::the_dialog_opens_empty_and_says_what_is_missing_on_ok_only",
            "crates/kangal-commands/tests/part/session_bodies_tests.rs::each_ok_is_one_undo_step_and_redo_brings_it_back",
            "crates/kangal-commands/tests/part/session_bodies_tests.rs::double_click_redefines_a_boolean_and_a_new_target_moves_it",
            "crates/kangal-commands/tests/part/session_bodies_tests.rs::deleting_a_boolean_gives_the_body_back_and_deleting_a_body_takes_its_features",
            "crates/kangal-commands/tests/part/session_bodies_tests.rs::a_chamfer_on_an_edge_between_two_bodies_survives_a_rebuild",
            "crates/kangal-app/src/app_bodies_tests.rs::add_from_the_ribbon_takes_the_bodies_clicked_in_the_tree",
        ]
    ),
    boolean_entry!(
        "boolean_remove",
        "Removes a body from another one (by default PartBody): the result is the target's material outside the operated body.",
        "To cut a shape modelled as its own body out of the part.",
        "A Remove feature at the end of the target body, in work; the operated body moves under it. One undo step.",
        "f_bool_remove",
        "f_bool_from",
        "FeatureKind::Remove(BodyOperation { body })",
        &[
            "crates/kangal-commands/tests/part/session_bodies_tests.rs::remove_and_intersect_give_the_difference_and_the_common_part",
            "crates/kangal-commands/tests/part/session_bodies_tests.rs::a_selected_feature_of_a_body_fills_the_operated_box",
            "crates/kangal-commands/tests/part/session_bodies_tests.rs::a_boolean_made_while_another_body_is_in_work_puts_its_target_in_work",
            "crates/kangal-commands/tests/part/session_bodies_tests.rs::save_then_open_keeps_the_bodies_tree_in_work_object_and_volumes",
        ]
    ),
    boolean_entry!(
        "boolean_intersect",
        "Keeps only the material a body and the target body have in common.",
        "To trim the part to the shape of another body (a profile seen from two sides).",
        "An Intersect feature at the end of the target body, in work; the operated body moves under it. One undo step.",
        "f_bool_intersect",
        "f_bool_to",
        "FeatureKind::Intersect(BodyOperation { body })",
        &[
            "crates/kangal-commands/tests/part/session_bodies_tests.rs::remove_and_intersect_give_the_difference_and_the_common_part",
            "crates/kangal-commands/tests/part/session_bodies_tests.rs::the_same_body_twice_the_main_body_a_used_body_and_cycles_are_refused",
            "crates/kangal-commands/tests/part/session_bodies_tests.rs::a_boolean_puts_its_result_in_work_and_undo_gives_the_body_back",
        ]
    ),
    boolean_entry!(
        "boolean_assemble",
        "Assembles a body into the target body by the sign of its material: a body of positive material is united, a body of negative material (one that begins with a pocket, groove or hole) is removed.",
        "To keep the cuts of a part in a body of their own (a body that begins with a pocket holds the removed material) and apply them in one step. Remove also removes a negative body; Add of one changes nothing.",
        "An Assemble feature at the end of the target body, in work; the operated body moves under it. One undo step.",
        "f_bool_assemble",
        "f_bool_to",
        "FeatureKind::Assemble(BodyOperation { body })",
        &[
            "crates/kangal-commands/tests/part/session_bodies_tests.rs::remove_and_intersect_give_the_difference_and_the_common_part",
            "crates/kangal-commands/tests/part/session_bodies_tests.rs::a_boolean_that_would_make_a_cycle_is_refused_in_the_dialog",
            "crates/kangal-commands/tests/part/session_bodies_tests.rs::a_pocket_begins_a_body_of_negative_material",
        ]
    ),
    ToolHelp {
        id: "union_trim",
        summary: en("Unites a body with the target body and leaves out chosen pieces that stand out of the other body."),
        when: en("When two shapes cross and only some of the ends are wanted: a pipe branch that must not reach through the main pipe, a rib that ends at a wall, two profiles that make a corner."),
        steps: &[
            en("Click Union Trim (BODIES group, Boolean Operations), or select the body first. Trim: click the body to unite. With: the target body, the In Work Object's body by default."),
            en("Faces to remove: click a face of each piece that must go, on either body. The translucent preview shows the pieces that go."),
            en("Or click Faces to keep and then a face of each piece that stays: the other pieces of that body go."),
            en("Press OK (Enter) or Cancel (Esc)."),
        ],
        inputs: &[
            en("Trim: the operated body. With: the target body, where the feature goes."),
            en("Faces to remove: faces of either body. A piece is what is left of a body, in one part, outside the other body."),
            en("Faces to keep: faces of either body. A body without a face here loses no piece by this box."),
            en("The piece both share goes: takes away what the two bodies have in common as well; alone it needs no face."),
            en("Note: why the result cannot be made."),
        ],
        creates: en("A Union Trim feature at the end of the target body, in work; the operated body moves under it. One undo step."),
        shortcuts: en("Double-click it in the tree to change it. A second click on a face takes it out of the box; a click on the active box empties it."),
        tips: en("A face that runs along several pieces stands for all of them; click an end face to take one. A face that lies wholly inside the other body bounds no piece and is refused. Faces keep their names, so later features follow."),
        dev: Dev {
            code: "commands::union_trim::UnionTrimCommand; union_trim::trim; commands::boolean::{refusal, commit}",
            files: &[
                "crates/kangal-cmd-part/src/commands/union_trim.rs",
                "crates/kangal-model/src/union_trim.rs",
                "crates/kangal-model/src/doc/union_trim.rs",
            ],
            events: "run; click / click_sub (a body, then faces into the active box); set_field f_union_trim_body / f_union_trim_with / f_union_trim_remove / f_union_trim_keep / f_union_trim_middle; ok / cancel; activate to redefine",
            data: "FeatureKind::UnionTrim(UnionTrim { body, remove, keep, without_middle })",
            kernel: "kangal_kernel::boolean::boolean (Subtract, Unite, Intersect); kangal_kernel::defeature::remove_lumps",
            tests: &[
                "crates/kangal-commands/tests/part/session_union_trim_tests.rs::a_bar_through_a_plate_loses_its_lower_end",
                "crates/kangal-commands/tests/part/session_union_trim_tests.rs::two_crossing_bars_make_an_elbow",
            ],
            notes: &["docs/design/union-trim.md"],
        },
    },
    ToolHelp {
        id: "insert_in_new_body",
        summary: en("Takes selected features of a body into a body of their own, which is assembled back in their place."),
        when: en("To handle a group of features (a boss with its holes) as one thing afterwards: another boolean, a pattern of the body, another material or colour."),
        steps: &[
            en("Select the features in the tree, or click Insert in New Body (BODIES group, Bodies) and click them, in the tree or by a face."),
            en("Press OK (Enter). The new body stands under an Assemble at the place of the last feature."),
        ],
        inputs: &[
            en("Features: features of one body. Their own sketches go with them."),
            en("Note: what stands in the way, with the feature it is about."),
        ],
        creates: en("A Body and an Assemble feature. One undo step."),
        shortcuts: en("Also in the context menu of the tree. A second click on an object takes it out of the box."),
        tips: en("The part looks the same when the group only adds material, or only removes it. In a group of both, a pocket cuts the group's own material only. A fillet or a pattern needs the features it works on in the group."),
        dev: Dev {
            code: "commands::regroup::RegroupCommand; Document::insert_in_new_body",
            files: &[
                "crates/kangal-cmd-part/src/commands/regroup.rs",
                "crates/kangal-model/src/regroup.rs",
            ],
            events: "run; click / click_sub; set_field (Slot); ok / cancel",
            data: "FeatureKind::Body; FeatureKind::Assemble",
            kernel: "",
            tests: &[
                "crates/kangal-commands/tests/part/session_regroup_tests.rs::a_boss_with_its_fillet_goes_into_a_body_of_its_own",
                "crates/kangal-commands/tests/part/session_regroup_tests.rs::a_pocket_goes_into_a_body_that_removes",
            ],
            notes: NOTES,
        },
    },
    ToolHelp {
        id: "change_main_body",
        summary: en("Makes another body the main body of the part."),
        when: en("When the part grew in a second body and that one is now the part itself: the main body is the one the others are operated into."),
        steps: &[
            en("Select the body, or click Change Main Body (BODIES group, Bodies) and click it."),
            en("Press OK (Enter)."),
        ],
        inputs: &[
            en("Main body: a body that no boolean operates."),
            en("Note: why the body cannot be the main body."),
        ],
        creates: en("Nothing new: the bodies change their order in the tree; names, features and results stay. One undo step."),
        shortcuts: en("Also in the context menu of the tree. A second click on an object takes it out of the box."),
        tips: en("The former main body can then be operated into the new one."),
        dev: Dev {
            code: "commands::regroup::RegroupCommand; Document::set_main_body",
            files: &[
                "crates/kangal-cmd-part/src/commands/regroup.rs",
                "crates/kangal-model/src/regroup.rs",
            ],
            events: "run; click / click_sub; set_field (Slot); ok / cancel",
            data: "DocState::features (the order of the bodies)",
            kernel: "",
            tests: &[
                "crates/kangal-commands/tests/part/session_regroup_tests.rs::another_body_becomes_the_main_body",
            ],
            notes: NOTES,
        },
    },
    ToolHelp {
        id: "outline_dxf",
        summary: en("Writes a flat face or a sketch true size as a DXF file."),
        when: en("To have a plate, a gasket or a panel cut by laser, water jet, plasma or router."),
        steps: &[
            en("Right-click the flat face in the view, or the sketch in the tree, and choose Outline as DXF. File > Outline as DXF does the same for what is selected."),
            en("Read the size, press OK (Enter) and choose where to save the file."),
        ],
        inputs: &[
            en("Face or Sketch: a flat face of a body, or a sketch. While a sketch is open it is that one."),
            en("Unit of the File: millimetre or inch; inch is proposed in a document in inches. The file says its unit."),
            en("Construction Elements (a sketch): they go along on a layer of their own."),
            en("More, Lower Left Corner at the Origin: off, the outline stays where the axes of the face or the sketch have it."),
            en("More, Curves as Short Lines: for a machine that knows no splines and ellipses. Arcs and circles always stay what they are."),
        ],
        creates: en("A DXF file (release 2000) at 1:1. Layers: OUTLINE round the material, HOLES round openings, OPEN for lines that close nothing, CONSTRUCTION. A face is seen from outside the body. Nothing in the document."),
        shortcuts: en("None."),
        tips: en("The blank of a bent sheet comes from Flat Pattern as DXF. The outline is the finished size: the width of the cut is set at the machine."),
        dev: Dev {
            code: "commands::outline_dxf (OutlineDxf); kangal_model::flat_outline; export::dxf::write_outline; Session::outline_of",
            files: &[
                "crates/kangal-cmd-part/src/commands/outline_dxf.rs",
                "crates/kangal-model/src/flat_outline.rs",
                "crates/kangal-exchange/src/export/dxf/outline.rs",
                "crates/kangal-core/src/session/outline.rs",
            ],
            events: "run; click / click_sub (a planar face, a sketch); set_field f_outline_*; ok / cancel. MCP: export_file to a .dxf path writes the selected face or sketch",
            data: "Cx::file_request (FileRequest::Export)",
            kernel: "",
            tests: &["crates/kangal-commands/tests/sketch/session_drawn_files_tests.rs::a_face_with_a_hole_goes_to_the_cutter_and_comes_back"],
            notes: &["docs/design/drawn-files.md"],
        },
    },
];
