// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tool library entries of Component State and Put into Product
//! (docs/design/component-state.md).

use super::{en, Dev, ToolHelp, NONE};

const NOTES: &[&str] = &["docs/design/component-state.md", "docs/format/kproduct.md"];

pub const ENTRIES: &[ToolHelp] = &[
    ToolHelp {
        id: "asm_component_state",
        summary: en("Says what counts of a component: switched off, not in lists, without weight, its parts one level up, or with a mass typed by hand."),
        when: en("A jig that is drawn and not delivered, a variant that is not built now, a kit nobody puts together as such, or a bought unit whose drawing is an empty shell but whose data sheet has a mass."),
        steps: &[
            en("Select one or more components."),
            en("Set the switches. With several components only what you touch changes."),
            en("OK writes them in one undo step."),
        ],
        inputs: &[
            en("Components: any of this product; one picked again goes out."),
            en("Switched off: it is not there for the view, clash, constraints, files, lists and masses. Its constraints rest and come back with it."),
            en("Not in lists: bills of material, balloons and costs leave it out; it is drawn and weighs."),
            en("Weighs nothing: masses leave it out."),
            en("Its parts count one level up (a sub-product): lists count its parts in its place. Its own number and row are not shown."),
            en("Mass typed by hand: in place of what its solids weigh, for a sub-product in place of all below it."),
            en("Colour in this product and See-through: how this instance looks here, over what its part says, to tell twins apart or to see through a housing. A named view that keeps the places keeps these looks too."),
        ],
        creates: en("Switches on the components, saved in the product. The documents of the parts stay as they are."),
        shortcuts: NONE,
        tips: en("What is switched for a sub-product counts for all below it. Hide is something else: a hidden component is counted, solved and weighed, and the bill of material says how many hidden rows it counts."),
        dev: Dev {
            code: "commands::component_state::ComponentState; component_state::State",
            files: &[
                "crates/kangal-cmd-assembly/src/commands/component_state/mod.rs",
                "crates/kangal-model/src/component_state.rs",
                "crates/kangal-core/src/workspace_mass.rs",
            ],
            events: "run; click; set_field (f_asm_state_components Slot; f_asm_state_off, f_asm_state_not_listed, f_asm_state_weightless, f_asm_state_lifted, f_asm_state_typed Bools; f_asm_state_mass Number, kg; f_asm_state_colour Colour; f_asm_state_clear Integer, %); ok",
            data: "product::Component::{off, not_listed, weightless, lifted, mass, color, opacity}",
            kernel: "",
            tests: &["crates/kangal-commands/tests/assembly/session_component_state_tests.rs::a_component_that_is_off_is_nowhere"],
            notes: NOTES,
        },
    },
    ToolHelp {
        id: "asm_move_into",
        summary: en("Puts components into another product of the tree; they stay where they are in space."),
        when: en("When a part belongs to a sub-assembly after all, or when loose parts become a sub-assembly made with New Component."),
        steps: &[
            en("Select the components."),
            en("Select the product they go into: a component that holds others, or the top row of the tree."),
            en("OK moves them in one undo step."),
        ],
        inputs: &[
            en("Components: what goes; one picked again goes out."),
            en("Into: the product itself or a component of its own. What is inside another product document is changed there."),
        ],
        creates: en("The same components below another product. An instance name the product has already gets the next number."),
        shortcuts: NONE,
        tips: en("A constraint goes to the product that holds all its components; the note names those that did. A component held by a joint of a mechanism is refused."),
        dev: Dev {
            code: "commands::component_state::MoveInto; product::Product::move_below",
            files: &[
                "crates/kangal-cmd-assembly/src/commands/component_state/move_into.rs",
                "crates/kangal-model/src/component_state.rs",
            ],
            events: "run; click; set_field (f_asm_move_components, f_asm_move_into Slots); ok",
            data: "product::Product::components, asm_constraint::Constraint::owner",
            kernel: "",
            tests: &["crates/kangal-commands/tests/assembly/session_component_state_tests.rs::a_bolt_goes_into_a_kit_and_stays_in_place"],
            notes: NOTES,
        },
    },
    ToolHelp {
        id: "asm_new_part_at",
        summary: en("Makes an empty part in the product whose origin and axes are where you click."),
        when: en("To model a part where it belongs: a cover on the face it closes, a bracket on the wall that holds it."),
        steps: &[
            en("Select a flat face where the origin is to be, or a point, an edge or an axis; or type the place."),
            en("Turn it about its Z if its X should go another way."),
            en("OK makes the part; open it, or edit it in the product."),
        ],
        inputs: &[
            en("At an element: on a flat face Z goes out of the material and X along the longest straight edge of the face; elsewhere the axes are those of the product."),
            en("X, Y, Z: the origin, in the product."),
            en("Turned about its Z: an angle."),
        ],
        creates: en("A part document and its instance, in one undo step. No constraint: Fix or constrain it if it has to follow."),
        shortcuts: NONE,
        tips: en("New Part is the short way: at the origin of the product, no dialog."),
        dev: Dev {
            code: "commands::asm_new_part_at::NewPartAt; asm_place::frame_on; Workspace::apply_new_part",
            files: &[
                "crates/kangal-cmd-assembly/src/commands/asm_new_part_at.rs",
                "crates/kangal-model/src/asm_place.rs",
                "crates/kangal-core/src/workspace_new_part_at.rs",
            ],
            events: "run; click; set_field (f_asm_at_element Slot; f_asm_at_x, f_asm_at_y, f_asm_at_z Lengths; f_asm_at_turn Angle); ok",
            data: "asm_constraint::Live::new_part, asm_journal::ProductStep::Insert",
            kernel: "",
            tests: &["crates/kangal-commands/tests/assembly/session_component_state_tests.rs::a_new_part_begins_on_the_face_clicked"],
            notes: NOTES,
        },
    },
];
