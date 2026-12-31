// SPDX-License-Identifier: AGPL-3.0-or-later
//! Puts the pieces of a new tool into the repository.

use super::command_code::command_rs;
use super::core_code::*;
use super::names::*;
use super::spec::*;
use super::texts::*;
use super::*;
use std::fmt::Write as _;

/// Every edit and new file of the tool.
pub(super) fn generate(repo: &mut Repo, s: &Spec) -> Result<()> {
    let id = &s.id;
    let kind = &s.kind;
    let file = &s.file;

    // ---- kangal-model: the document ----------------------------------------
    let data = repo.text("crates/kangal-model/src/doc/solid_edit.rs")?;
    edit::before_marker(data, "data", &data_struct(s))?;
    let kinds = repo.text("crates/kangal-model/src/doc/feature_kind.rs")?;
    edit::before_marker(
        kinds,
        "kind",
        &format!("/// {}.\n{kind}(super::{kind}),", s.name),
    )?;
    edit::before_marker(
        kinds,
        "tag",
        &format!("FeatureKind::{kind}(_) => \"{kind}\","),
    )?;
    let rules = repo.text("crates/kangal-model/src/doc/kind_rules.rs")?;
    edit::before_marker(
        rules,
        "tool feature",
        &format!("FeatureKind::{kind}(_) => true,"),
    )?;
    edit::before_marker(
        rules,
        "depends_on",
        &format!("FeatureKind::{kind}(x) => x.references().collect(),"),
    )?;

    let tree = repo.text("crates/kangal-model/src/tree_ops.rs")?;
    edit::before_marker(
        tree,
        "base_name",
        &format!("FeatureKind::{kind}(_) => \"{kind}\","),
    )?;
    edit::before_marker(
        repo.text("crates/kangal-model/src/links/mod.rs")?,
        "visit_links",
        &links_arm(s),
    )?;
    if !s.boxes.is_empty() {
        let links = repo.text("crates/kangal-model/src/links/part.rs")?;
        edit::before_marker(links, "links", &links_impl(s))?;
    }

    let summary = repo.text("crates/kangal-commands/tests/common/summary.rs")?;
    edit::before_marker(
        summary,
        "summary kind",
        &format!("FeatureKind::{kind}(_) => \"{kind}\","),
    )?;

    edit::before_marker(
        repo.text("crates/kangal-model/src/build/apply.rs")?,
        "apply",
        &format!("FeatureKind::{kind}(x) => return crate::{file}::{file}(doc, x, feature, input),"),
    )?;
    edit::before_marker(
        repo.text("crates/kangal-model/src/build/update_features.rs")?,
        "solid step",
        &format!("| FeatureKind::{kind}(_)"),
    )?;

    let lib = repo.text("crates/kangal-model/src/lib.rs")?;
    edit::sorted_line(lib, "pub mod ", &format!("pub mod {file};"))?;
    let commands = repo.text(&format!("crates/{}/src/commands/mod.rs", s.krate))?;
    edit::sorted_line(commands, "pub mod ", &format!("pub mod {file};"))?;
    edit::sorted_line(
        commands,
        "pub use ",
        &format!("pub use {file}::{};", s.command()),
    )?;

    edit::before_marker(
        repo.text(&format!("crates/{}/src/edit_feature.rs", s.krate))?,
        "activate",
        &format!(
            "FeatureKind::{kind}(data) => {{\n    cx.exit_sketch();\n    \
             let cmd = {}::edit(id, &data);\n    cmd.show_selection(cx);\n    \
             Some(Box::new(cmd))\n}}",
            s.command()
        ),
    )?;
    edit::before_marker(
        repo.text(&format!(
            "crates/kangal-commands/tests/{}/main.rs",
            s.area()
        ))?,
        "session tests",
        &format!("#[path = \"session_{file}_tests.rs\"]\nmod {file}_tests;"),
    )?;

    if !s.params.is_empty() {
        let keys: Vec<String> = s
            .params
            .iter()
            .map(|p| format!("\"{}\",", s.key(&p.field)))
            .collect();
        edit::before_marker(
            repo.text(PARAMETER_KEYS_RS)?,
            "parameter keys",
            &keys.join("\n"),
        )?;
    }
    let fields = repo.text("crates/kangal-model/src/params/fields.rs")?;
    if !s.params.is_empty() {
        let mut rows = format!("FeatureKind::{kind}(x) => vec![\n");
        for p in &s.params {
            let unit = match p.unit {
                Unit::Length => "Length",
                Unit::Angle => "Angle",
            };
            let _ = writeln!(
                rows,
                "    (d(\"{}\", {unit}, \"{}\"), r(&mut x.{})),",
                camel(&p.field),
                s.key(&p.field),
                p.field
            );
        }
        rows.push_str("],");
        edit::before_marker(fields, "parameters", &rows)?;
    }
    let references = repo.text(PARAMETER_TESTS_RS)?;
    for b in s.name_fields() {
        if !references.contains(&format!("        \"{}\",\n", b.field)) {
            edit::before_marker(references, "reference fields", &format!("\"{}\",", b.field))?;
        }
    }

    edit::before_marker(
        repo.text(FORMAT_KINDS_RS)?,
        "format kind",
        &format!(
            "value(\"{kind}\", Ty::Obj(\"{kind}\"), \"{}: TODO({id}) what it does to the solid of the body.\"),",
            s.name
        ),
    )?;
    edit::before_marker(repo.text(FORMAT_TYPES_RS)?, "format type", &format_type(s))?;
    edit::before_marker(
        repo.text(ALL_FEATURES_RS)?,
        "all features",
        &all_features(s),
    )?;

    // ---- the build (kangal-model), the command and its tests (kangal-commands) --
    repo.create(&format!("crates/kangal-model/src/{file}.rs"), build_rs(s))?;
    repo.create(
        &format!("crates/{}/src/commands/{file}.rs", s.krate),
        command_rs(s),
    )?;
    repo.create(
        &format!(
            "crates/kangal-commands/tests/{}/session_{file}_tests.rs",
            s.area()
        ),
        session_tests(s),
    )?;

    // ---- kangal-commands: registration, text, help -------------------------
    let module = repo.text(&module_rs(s))?;
    let order = max_after(module, ".order(").map_or(1000, |n| n + 1);
    let item = max_after(module, &format!("r.item(\"{}\", ", s.group)).map_or(10, |n| n + 10);
    edit::before_closing(
        module,
        "pub fn register(r: &mut Registrar)",
        "}",
        &registration(s, order, item),
    )?;
    edit::before_closing(
        module,
        "const TEXT: &[(&str, &str, &str)]",
        "];",
        &text_rows(s),
    )?;
    let help = repo.text(&help_rs(s))?;
    let en = if help.contains("use super::{") && help.contains(" en,") {
        "en"
    } else {
        "super::en"
    };
    let dev = if help.contains(" Dev,") {
        "Dev"
    } else {
        "super::Dev"
    };
    edit::before_closing(
        help,
        "pub const ENTRIES: &[ToolHelp]",
        "];",
        &help_entry(s, en, dev),
    )?;

    // ---- kangal-app ----------------------------------------------------------
    let icons = repo.text(&icons_rs(s))?;
    edit::before_closing(
        icons,
        "pub(super) fn register(r: &mut IconRegistrar)",
        "}",
        &format!("    r.icon(\"{id}\", {id});\n"),
    )?;
    icons.push_str(&icon_fn(s));
    let viewport = repo.text("crates/kangal-app/src/viewport/trap.rs")?;
    edit::before_marker(
        viewport,
        "solid edges",
        &format!("| FeatureKind::{kind}(_)"),
    )?;

    // ---- kangal-mcp ----------------------------------------------------------
    let labels = repo.text("crates/kangal-mcp/src/state/labels.rs")?;
    edit::before_marker(
        labels,
        "kind name",
        &format!("FeatureKind::{kind}(_) => \"{id}\","),
    )?;
    let rows = repo.text("crates/kangal-mcp/src/state/rows_other.rs")?;
    edit::before_marker(rows, "tree json", &tree_json(s))?;
    Ok(())
}
