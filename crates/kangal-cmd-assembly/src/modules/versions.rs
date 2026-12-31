// SPDX-License-Identifier: AGPL-3.0-or-later
//! The part of module `assembly` about versions of a product and sizes of a
//! component (docs/design/product-versions.md).

use crate::commands::versions::{ComponentSize, VersionsCommand};
use crate::registry::{Cmd, Registrar};
use crate::workbench::WorkbenchId::Assembly as ASM;

pub(super) fn register(r: &mut Registrar) {
    // In the order of the group: the size of one component, then the versions of all.
    r.command(
        Cmd::new("asm_component_size")
            .on(ASM)
            .create(|cx| Box::new(ComponentSize::new(cx.options.language))),
    );
    r.command(
        Cmd::new("asm_versions")
            .on(ASM)
            .create(|cx| Box::new(VersionsCommand::new(cx.options.language))),
    );
    r.item("tb_product_structure", 106, "asm_component_size");
    r.item("tb_product_structure", 107, "asm_versions");
    r.help(crate::help::versions::ENTRIES);
    r.strings(TEXT);
}

const TEXT: &[(&str, &str, &str)] = &[
    ("asm_versions", "Versions", ""),
    ("asm_versions_title", "Versions", ""),
    (
        "prompt_asm_versions",
        "Type into the table, or select a component to say what a version sets",
        "",
    ),
    ("f_ver_table", "Versions", ""),
    ("f_ver_col_name", "Version", ""),
    ("f_ver_col_from", "From", ""),
    ("f_ver_col_number", "Part number", ""),
    ("f_ver_col_description", "Description", ""),
    ("ver_shows", "{} size", ""),
    ("ver_as_it_stands", "as the document stands", ""),
    ("ver_new_name", "Version {}", ""),
    ("f_ver_use", "Show This One", ""),
    ("f_ver_new", "New Version", ""),
    ("f_ver_delete", "Delete", ""),
    (
        "f_ver_alone",
        "Changes of the product count for the version shown only",
        "",
    ),
    ("f_ver_sets", "What versions set", ""),
    ("f_ver_component", "Component", ""),
    ("f_ver_add_on", "Whether It Is There", ""),
    ("f_ver_add_size", "Its Size", ""),
    ("f_ver_values", "Values of the product", ""),
    ("f_ver_add_value", "Set This Value", ""),
    ("f_ver_constraints", "Constraints", ""),
    ("f_ver_add_holds", "Whether It Holds", ""),
    ("f_ver_columns", "Set so far", ""),
    ("f_ver_drop", "Same in All Versions", ""),
    ("err_version_gone", "This version is not there", ""),
    ("err_version_no_name", "A version needs a name", ""),
    (
        "err_version_taken",
        "Another version has this name already",
        "",
    ),
    (
        "err_version_first",
        "The others lean on the first version: it comes from none and stays",
        "",
    ),
    (
        "err_version_in_use",
        "The version is shown now, or another one comes from it",
        "",
    ),
    (
        "err_version_ring",
        "That version comes from this one itself",
        "",
    ),
    (
        "err_version_cell",
        "A formula, a table or a rule sets this, or it is not in the product",
        "",
    ),
    (
        "err_version_first_empty",
        "The first version says something of everything the others set",
        "",
    ),
    ("err_version_yes_no", "Type yes or no", ""),
    (
        "err_version_no_size",
        "The document of the component has no row or version of this name",
        "",
    ),
    ("err_version_value", "This is no value for it", ""),
    (
        "err_version_head",
        "The first head of a table of versions is Version",
        "",
    ),
    (
        "err_version_table",
        "This is no table: a line of heads, all different, and a line for each version",
        "",
    ),
    (
        "err_version_column",
        "A head names no component, constraint or value of the product",
        "",
    ),
    (
        "note_version_skipped",
        "Values that something else sets now, left as they are: {}",
        "",
    ),
    (
        "chk_product_versions",
        "The versions of the product do not fit together",
        "",
    ),
    (
        "asm_variant_gone",
        "{} is no row or version of its document any more: choose another one",
        "",
    ),
    (
        "asm_variant_driven",
        "A formula of the part chooses the row of its table, so {} cannot be chosen here",
        "",
    ),
    // Size of a Component.
    ("asm_component_size", "Size of a Component", ""),
    ("asm_component_size_title", "Size of a Component", ""),
    (
        "prompt_asm_component_size",
        "Select the components, then the row of the table of their part",
        "",
    ),
    ("f_size_components", "Components", ""),
    ("f_size_rows", "Size", ""),
    ("f_size_none", "Sizes", ""),
    (
        "size_none",
        "Its document has no design table and no versions",
        "",
    ),
    (
        "err_size_own",
        "This component has no document of its own",
        "",
    ),
    ("err_size_choose", "Select the size", ""),
];
