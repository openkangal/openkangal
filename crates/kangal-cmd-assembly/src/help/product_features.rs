// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tool library: patterns and mirrored components in the tree of a product
//! (docs/design/product-features.md).

use super::{en, Dev, ToolHelp, NONE};

const NOTES: &[&str] = &["docs/design/product-features.md"];
const FILES: &[&str] = &[
    "crates/kangal-model/src/asm_follow/mod.rs",
    "crates/kangal-model/src/asm_follow/places.rs",
    "crates/kangal-model/src/asm_follow/settle.rs",
    "crates/kangal-core/src/workspace_asm_follow.rs",
];

pub const ENTRIES: &[ToolHelp] = &[
    ToolHelp {
        id: "asm_row_edit",
        summary: en("Changes a pattern of components: number, pitch, direction and the places left out."),
        when: en("When a row, a grid or a ring of components needs another number or pitch, or a place without a copy."),
        steps: &[
            en("Double-click the pattern in the tree, or select it and click Edit Pattern."),
            en("Change the values; the copies show. Press OK."),
        ],
        inputs: &[
            en("The values of Define Multi Instantiation. A formula can give the number, the pitch and the angle."),
            en("Places left out: numbers with commas. The original is 1; in rows and columns 3/2 is the third of the second row. On the pattern of a part the numbers are those of its copies, and nothing else is set here."),
        ],
        creates: en("The copies there were stay the same components, with their colours and constraints; new ones come and those without a place go. One undo step."),
        shortcuts: NONE,
        tips: en("A copy that is deleted leaves its place out. Deleting the pattern in the tree leaves loose copies."),
        dev: Dev {
            code: "commands::asm_multi::MultiInstantiation::edit; asm_follow::settle::settle",
            files: FILES,
            events: "click (constraint_item of the row); run; set_field; set_field_text (f_asm_mi_left_out); ok",
            data: "product::Product::features, asm_follow::Row",
            kernel: "",
            tests: &["crates/kangal-commands/tests/assembly/session_product_features_tests.rs::a_row_changes_its_number_and_leaves_a_place_out"],
            notes: NOTES,
        },
    },
    ToolHelp {
        id: "asm_set_free",
        summary: en("Lets a copy of a pattern or a mirrored component go its own way."),
        when: en("When one bolt of a ring must stand elsewhere, or an image is to move by itself."),
        steps: &[en("Select the components and click Set Free, or click it and select one.")],
        inputs: &[en("Components: copies of patterns and images of symmetries.")],
        creates: en("Nothing new: the components stay where they are and the pattern leaves their places out. One undo step."),
        shortcuts: NONE,
        tips: en("In Edit Pattern take the place out of Places left out to have a copy there again."),
        dev: Dev {
            code: "commands::asm_free::SetFree; Product::set_free",
            files: FILES,
            events: "click; run",
            data: "asm_follow::{Row::left_out, Twin}",
            kernel: "",
            tests: &["crates/kangal-model/src/asm_follow/tests.rs::a_row_takes_its_pitch_and_goes_with_its_originals"],
            notes: NOTES,
        },
    },
];
