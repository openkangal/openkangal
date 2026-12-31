// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tool library entries of Versions and Size of a Component
//! (docs/design/product-versions.md).

use super::{en, Dev, ToolHelp, NONE};

const NOTES: &[&str] = &[
    "docs/design/product-versions.md",
    "docs/design/design-table.md",
    "docs/format/kproduct.md",
];

pub const ENTRIES: &[ToolHelp] = &[
    ToolHelp {
        id: "asm_versions",
        summary: en("One product in several versions: which components are there, in which size, with which values and where they stand, in one table."),
        when: en("A family of machines, a product open and closed, a short and a long one: one file instead of a copy for each."),
        steps: &[
            en("Press New Version. The product as it stands becomes the first line, the new version comes from the one shown."),
            en("Select a component and press Whether It Is There or Its Size, or choose a value or a constraint: it becomes a column."),
            en("Type what each version says. A cell in brackets is taken from the version it comes from; an emptied one goes back to that."),
            en("Select a line and press Show This One."),
        ],
        inputs: &[
            en("From: the version whose cells count where this one says nothing."),
            en("Part number, Description: of the version, for lists and drawings. Left empty, the number is that of the product with the name of the version."),
            en("Its Size: a row of the design table of the part, or a version of the sub-product."),
            en("Changes of the product count for the version shown only: off, a change made outside this window counts for every version that says nothing else."),
            en("The table takes a whole table pasted as text, its heads in the first line; versions it does not name stay."),
        ],
        creates: en("A table of versions in the product, in the same file. Each version keeps where its components stood when it was last shown. A drawing offers every version as a source of its own."),
        shortcuts: NONE,
        tips: en("The product stands as the version shown for everything else: lists, masses, STEP and clash are of that one. A version not shown yet has no places of its own: its components start where they are and the constraints move them."),
        dev: Dev {
            code: "commands::versions::VersionsCommand; product_versions::{Versions, Document::choose_version}",
            files: &[
                "crates/kangal-cmd-assembly/src/commands/versions/mod.rs",
                "crates/kangal-cmd-assembly/src/commands/versions/grid.rs",
                "crates/kangal-model/src/product_versions.rs",
                "crates/kangal-core/src/workspace_variants.rs",
            ],
            events: "run; click; press (f_ver_new, f_ver_use, f_ver_delete, f_ver_add_on, f_ver_add_size, f_ver_add_value, f_ver_add_holds, f_ver_drop); set_field_text (f_ver_table[Version, head], or f_ver_table with a whole table); set_field (f_ver_table, f_ver_values, f_ver_constraints, f_ver_columns Lists; f_ver_component Slot; f_ver_alone Bool); ok",
            data: "product::Product::versions (Versions { active, list: Version { parent, cells, places } })",
            kernel: "",
            tests: &["crates/kangal-commands/tests/assembly/session_versions_tests.rs::three_versions_have_three_masses_and_three_lists"],
            notes: NOTES,
        },
    },
    ToolHelp {
        id: "asm_component_size",
        summary: en("Shows a component as one row of the design table of its part, or as one version of its product."),
        when: en("A long and a short bolt of one part side by side, without a copy of the file."),
        steps: &[
            en("Select one or more components of one document."),
            en("Select the size."),
            en("OK writes it in one undo step."),
        ],
        inputs: &[
            en("Components: instances of one document; one picked again goes out, one of another document starts anew."),
            en("Size: the rows of the design tables of the part by their names, or the versions of the product. As the document stands: it follows the row chosen in the part."),
        ],
        creates: en("The row on the component, saved in the product. The document of the part stays as it is. Lists count each size in a row of its own, with the part number the table says, else that of the part with the name of the row."),
        shortcuts: NONE,
        tips: en("A row keeps its number when the table is sorted or gets new rows, so the component keeps its size. When the row is deleted, the component is not shown and says so; no other row is taken for it."),
        dev: Dev {
            code: "commands::versions::ComponentSize; variant::Which",
            files: &[
                "crates/kangal-cmd-assembly/src/commands/versions/size.rs",
                "crates/kangal-model/src/variant.rs",
                "crates/kangal-model/src/params/table_rows.rs",
                "crates/kangal-core/src/workspace_variants.rs",
            ],
            events: "run; click; set_field (f_size_components Slot; f_size_rows List); ok",
            data: "product::Component::which (variant::Which)",
            kernel: "",
            tests: &["crates/kangal-commands/tests/assembly/session_versions_tests.rs::two_sizes_of_one_part_stand_side_by_side"],
            notes: NOTES,
        },
    },
];
