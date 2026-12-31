// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tool library entry of Loaded Components (docs/design/large-products.md).

use super::{en, Dev, ToolHelp, NONE};

pub const ENTRIES: &[ToolHelp] = &[ToolHelp {
    id: "asm_loading",
    summary: en("Says which components of a large product are loaded. The others are a box in the view, a row in the lists and a mass; their files are not opened."),
    when: en("A product of hundreds of parts opens slowly or fills the memory, and you work on one corner of it."),
    steps: &[
        en("Choose what is to happen: unload or load the components you select, load all, or load by a rule."),
        en("For a rule, set the conditions: a name, a smallest size, near which components, how many at the most."),
        en("OK opens and closes the files. It is one undo step."),
    ],
    inputs: &[
        en("Components: any of this product; one that holds others stands for all below it."),
        en("Name has in it: of the instance or of its document; empty: any name."),
        en("Smallest size: the longest side of the box of the part, in its own axes, so that turning it changes nothing."),
        en("Near: how far the boxes may be apart from the boxes of the components chosen."),
        en("At the most: so many, the largest first."),
    ],
    creates: en("A mark on the components, and what is known of every document (its box, its mass, what lists say of it), both saved with the product. The rule is saved too and offered again."),
    shortcuts: NONE,
    tips: en("A double-click on the row of a component that is not loaded loads it. One that was changed and not saved, is the active document, is flexible or was never measured stays loaded, and the status line names it. Lists and masses show it as it was when the product was last saved with it open. A check that needs its faces names it as not included, and constraints on it rest. Parts inside a sub-product that is not loaded have no rows of their own."),
    dev: Dev {
        code: "commands::component_state::LoadedComponents; unloaded::{Card, LoadRule, Product::loading}; Workspace::apply_loading",
        files: &[
            "crates/kangal-cmd-assembly/src/commands/component_state/loading.rs",
            "crates/kangal-model/src/unloaded.rs",
            "crates/kangal-core/src/workspace_unloaded.rs",
        ],
        events: "run; click; set_field (f_asm_loading_how Choice; f_asm_loading_components, f_asm_loading_near Slots; f_asm_loading_by_size, f_asm_loading_by_near, f_asm_loading_by_most Bools; f_asm_loading_size, f_asm_loading_distance Lengths; f_asm_loading_most Integer); set_field_text (f_asm_loading_name); ok",
        data: "product::Component::unloaded; product::Product::{cards, load_rule}",
        kernel: "",
        tests: &["crates/kangal-commands/tests/assembly/session_loading_tests.rs::what_is_not_loaded_is_a_box_a_row_and_a_mass"],
        notes: &["docs/design/large-products.md", "docs/format/kproduct.md"],
    },
}];
