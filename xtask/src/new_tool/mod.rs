// SPDX-License-Identifier: AGPL-3.0-or-later
//! `cargo xtask new-tool`: the skeleton of a Part Design feature tool. It
//! writes everything that is the same for every tool (docs/AGENT_BRIEF.md,
//! Adding a command) so the work left is the tool itself: the geometry, the
//! dialog's checks, the Turkish text, the icon drawing, the tests.

use crate::edit::{self, Repo, Result};
use crate::format_bump::{self, Bump};
use crate::{cargo, fmt, Args};
use std::path::Path;

mod command_code;
mod command_trait;
mod core_code;
mod generate;
mod names;
mod spec;
mod texts;

use generate::generate;
use spec::{spec, Spec};

/// The Turkish column of a generated text row: a test refuses empty
/// Turkish cells beyond a fixed number, so new rows carry this marker
/// until they are translated (`grep -rn TODO-TR crates`).
pub const TODO_TR: &str = "TODO-TR";

/// The format description: the feature kinds, the file new types go to, and
/// the document that uses every one of them.
const FORMAT_TYPES_DIR: &str = "crates/kangal-model/src/format/types";
const FORMAT_KINDS_RS: &str = "crates/kangal-model/src/format/types/document.rs";
const FORMAT_TYPES_RS: &str = "crates/kangal-model/src/format/types/surface_ops.rs";
const ALL_FEATURES_RS: &str = "crates/kangal-model/src/test_support/all_features/shape_edits.rs";

/// Which fields are references and no values; only the test asks.
const PARAMETER_TESTS_RS: &str = "crates/kangal-model/src/params/fields/tests.rs";
const PARAMETER_KEYS_RS: &str = "crates/kangal-model/src/params/fields/keys.rs";

/// Every marker of a shared file, by file.
const MARKERS: &[(&str, &[&str])] = &[
    ("crates/kangal-model/src/doc/solid_edit.rs", &["data"]),
    (
        "crates/kangal-model/src/doc/feature_kind.rs",
        &["kind", "tag"],
    ),
    (
        "crates/kangal-model/src/doc/kind_rules.rs",
        &["tool feature", "depends_on"],
    ),
    ("crates/kangal-model/src/tree_ops.rs", &["base_name"]),
    ("crates/kangal-model/src/links/mod.rs", &["visit_links"]),
    ("crates/kangal-model/src/links/part.rs", &["links"]),
    (
        "crates/kangal-commands/tests/common/summary.rs",
        &["summary kind"],
    ),
    ("crates/kangal-model/src/build/apply.rs", &["apply"]),
    (
        "crates/kangal-model/src/build/update_features.rs",
        &["solid step"],
    ),
    ("crates/kangal-cmd-part/src/edit_feature.rs", &["activate"]),
    (
        "crates/kangal-commands/tests/part/main.rs",
        &["session tests"],
    ),
    ("crates/kangal-model/src/params/fields.rs", &["parameters"]),
    (PARAMETER_TESTS_RS, &["reference fields"]),
    (PARAMETER_KEYS_RS, &["parameter keys"]),
    (FORMAT_KINDS_RS, &["format kind"]),
    (FORMAT_TYPES_RS, &["format type"]),
    (ALL_FEATURES_RS, &["all features"]),
    ("crates/kangal-app/src/viewport/trap.rs", &["solid edges"]),
    ("crates/kangal-mcp/src/state/labels.rs", &["kind name"]),
    ("crates/kangal-mcp/src/state/rows_other.rs", &["tree json"]),
];

pub fn run(root: &Path, args: &[String]) -> Result<()> {
    let a = Args::parse(args, &["no-format-bump", "no-run", "dry-run"])?;
    a.only(&[
        "name", "title", "kind", "file", "module", "group", "length", "angle", "faces", "edges",
        "element",
    ])?;
    let spec = spec(root, &a)?;
    let mut repo = Repo::new(root.to_path_buf());
    check_markers(&mut repo)?;
    refuse_existing(&mut repo, &spec)?;
    let version = if a.flag("no-format-bump") {
        None
    } else {
        let names: Vec<_> = spec
            .params
            .iter()
            .map(|p| p.field.as_str())
            .chain(spec.boxes.iter().map(|b| b.field.as_str()))
            .map(|f| format!("`{f}`"))
            .collect();
        let change = format!(
            "New feature kind `{}` ({}): TODO({}) what it does.",
            spec.kind,
            names.join(", "),
            spec.id
        );
        Some(format_bump::stage(
            &mut repo,
            &Bump {
                title: &spec.name,
                change: &change,
            },
        )?)
    };
    generate(&mut repo, &spec)?;
    let dry = a.flag("dry-run");
    println!("New tool `{}` ({}):", spec.id, spec.kind);
    repo.write(dry)?;
    if !dry && !a.flag("no-run") {
        fmt::run(root, &[])?;
        // The new type is in format/types/ with or without a version bump, so the
        // field reference and the schema are regenerated either way.
        format_bump::regenerate(root)?;
        cargo(
            root,
            &["test", "-p", "kangal-commands", "--lib", "tools_md"],
            &[("UPDATE_TOOLS_MD", "1")],
        )?;
    }
    print_todo(&spec);
    if let Some(v) = version {
        format_bump::print_todo(v);
    } else {
        println!(
            "\nNo format bump: the new kind is stored, so run `cargo xtask format-bump` before \
             merging."
        );
    }
    Ok(())
}

/// `cargo xtask check`: every marker and count the tasks edit is in place.
pub fn check(root: &Path) -> Result<()> {
    let mut repo = Repo::new(root.to_path_buf());
    check_markers(&mut repo)?;
    format_bump::check(&mut repo)
}

fn check_markers(repo: &mut Repo) -> Result<()> {
    for (file, places) in MARKERS {
        let text = repo.text(file)?;
        for place in *places {
            edit::has_marker(text, place).map_err(|e| format!("{file}: {e}"))?;
        }
    }
    Ok(())
}

fn module_rs(s: &Spec) -> String {
    format!("crates/{}/src/modules/{}.rs", s.krate, s.module)
}

fn help_rs(s: &Spec) -> String {
    format!("crates/{}/src/help/{}.rs", s.krate, s.module)
}

fn icons_rs(s: &Spec) -> String {
    format!("crates/kangal-app/src/icons/{}.rs", s.module)
}

/// The text of every module of commands, of all their crates.
fn module_texts(root: &Path) -> Result<Vec<String>> {
    let dir = root.join("crates");
    let crates = std::fs::read_dir(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    Ok(crates
        .flatten()
        .filter(|c| c.file_name().to_string_lossy().starts_with("kangal-cmd-"))
        .filter_map(|c| std::fs::read_dir(c.path().join("src/modules")).ok())
        .flat_map(|files| files.flatten())
        .filter_map(|f| std::fs::read_to_string(f.path()).ok())
        .collect())
}

fn refuse_existing(repo: &mut Repo, s: &Spec) -> Result<()> {
    for rel in [module_rs(s), help_rs(s), icons_rs(s)] {
        if !repo.exists(&rel) {
            return Err(format!("{rel} does not exist: is `{}` a module?", s.module));
        }
    }
    for rel in [
        format!("crates/kangal-model/src/{}.rs", s.file),
        format!("crates/{}/src/commands/{}.rs", s.krate, s.file),
        format!(
            "crates/kangal-commands/tests/{}/session_{}_tests.rs",
            s.area(),
            s.file
        ),
    ] {
        if repo.exists(&rel) {
            return Err(format!("{rel} exists: choose another --file"));
        }
    }
    let mut group_found = false;
    for text in module_texts(&repo.root)? {
        if text.contains(&format!("Cmd::new(\"{}\")", s.id)) {
            return Err(format!("a command `{}` exists already", s.id));
        }
        if text.contains(&format!("(\"{}\",", s.id))
            || text.contains(&format!("(\n        \"{}\",", s.id))
        {
            return Err(format!("a text key `{}` exists already", s.id));
        }
        group_found |= text.contains(&format!("name: \"{}\"", s.group));
    }
    if !group_found {
        return Err(format!(
            "no ribbon group `{}` (r.group with that name)",
            s.group
        ));
    }
    if repo
        .text("crates/kangal-model/src/doc/feature_kind.rs")?
        .contains(&format!("FeatureKind::{}(", s.kind))
    {
        return Err(format!("a feature kind `{}` exists already", s.kind));
    }
    if format_type_exists(&repo.root, &s.kind)? {
        return Err(format!(
            "the file format has a type `{}` already: choose another --kind",
            s.kind
        ));
    }
    Ok(())
}

/// Does a file of the format description hold a type `name`?
fn format_type_exists(root: &Path, name: &str) -> Result<bool> {
    let dir = root.join(FORMAT_TYPES_DIR);
    let read = |e: std::io::Error| format!("cannot read {}: {e}", dir.display());
    for file in std::fs::read_dir(&dir).map_err(read)? {
        let text = std::fs::read_to_string(file.map_err(read)?.path()).map_err(read)?;
        if text.contains(&format!("name: \"{name}\",")) {
            return Ok(true);
        }
    }
    Ok(false)
}

fn print_todo(s: &Spec) {
    let id = &s.id;
    let file = &s.file;
    println!(
        "\nThe skeleton of `{id}` compiles; still to do (grep -rn \"TODO({id})\" crates docs):
- Geometry: crates/kangal-model/src/{file}.rs returns err_{id}_not_built until the kernel
  operation is called there (kangal-kernel, with its own tests).
- Dialog: crates/{krate}/src/commands/{file}.rs (value checks, pick filters).
- Kind: is_tool_feature in doc/kind_rules.rs holds it; move it to its group (dress-up, pattern ...)
  if it behaves like one (Delete keeps dress-ups, patterns copy features).
- Turkish: the text rows in {module} carry \"{TODO_TR}\" in the Turkish column; translate
  them before merging (grep -rn {TODO_TR} crates).
- Icon: crates/kangal-app/src/icons/{area}.rs has a placeholder drawing `{id}`.
- Help: crates/{krate}/src/help/{area}.rs, then
  UPDATE_TOOLS_MD=1 cargo test -p kangal-commands tools_md
- Tests: crates/kangal-commands/tests/{tests}/session_{file}_tests.rs, a GUI test, an MCP story.
- Design note docs/design/{file}.md.",
        krate = s.krate,
        tests = s.area(),
        module = module_rs(s),
        area = s.module
    );
}
