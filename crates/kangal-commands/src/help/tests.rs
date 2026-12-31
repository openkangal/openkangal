// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tests of the tool library (`kangal_core::help`) with the built-in modules installed.

use crate::help::*;
use crate::i18n::{tr, Lang};
use crate::workbench::{command_info, commands, tool_options};

#[test]
fn every_command_has_exactly_one_entry_and_every_entry_a_command() {
    for c in commands() {
        let n = entries().filter(|e| e.id == c.id).count();
        assert!(
            n == 1,
            "command '{}' has {n} entries in the tool library: add one `ToolHelp` for it to \
             the table of its module in crates/kangal-cmd-*/src/help/*.rs (see kangal_core::help)",
            c.id
        );
    }
    for e in entries() {
        assert!(
            command_info(e.id).is_some(),
            "the tool library has an entry for '{}', which is not a command in \
             the registry: remove it or fix its id",
            e.id
        );
    }
    for id in tool_options() {
        assert!(entry(id).is_some(), "the option {id} has no entry");
    }
}

#[test]
fn every_entry_says_what_it_does_and_how_in_english() {
    for e in entries() {
        assert!(!e.summary.is_empty(), "{}: no summary", e.id);
        assert!(!e.steps.is_empty(), "{}: no steps", e.id);
        assert!(!e.dev.code.is_empty(), "{}: no code", e.id);
        let texts = [e.summary, e.when, e.creates, e.shortcuts, e.tips]
            .into_iter()
            .chain(e.steps.iter().copied())
            .chain(e.inputs.iter().copied());
        // English is required; a translation without it is a mistake.
        for text in texts {
            assert!(
                !text.en.is_empty() || text.tr.is_empty(),
                "{}: '{}' has no English",
                e.id,
                text.tr
            );
        }
    }
}

/// Files, tests and notes the library names exist, so it cannot rot.
#[cfg(not(target_arch = "wasm32"))]
#[test]
fn every_file_and_test_the_library_names_exists() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    for e in entries() {
        let d = &e.dev;
        for path in d.files.iter().chain(d.notes) {
            assert!(
                root.join(path).is_file(),
                "{}: the tool library names '{path}', which does not exist",
                e.id
            );
        }
        for test in d.tests {
            let (path, name) = test.split_once("::").unwrap_or_else(|| {
                panic!("{}: test '{test}' must be 'path/file.rs::test_name'", e.id)
            });
            // A module path before the name (`tests::name`) is allowed.
            let name = name.rsplit("::").next().unwrap_or(name);
            let text = std::fs::read_to_string(root.join(path)).unwrap_or_else(|_| {
                panic!(
                    "{}: the tool library names '{path}', which does not exist",
                    e.id
                )
            });
            assert!(
                text.contains(&format!("fn {name}(")),
                "{}: '{path}' has no test 'fn {name}'",
                e.id
            );
        }
    }
}

#[test]
fn every_command_is_listed_once_in_the_sections() {
    let all: Vec<_> = sections().into_iter().flat_map(|s| s.ids).collect();
    for c in commands() {
        assert_eq!(all.iter().filter(|id| **id == c.id).count(), 1, "{}", c.id);
    }
    assert_eq!(all.len(), commands().len());
    // Headings have text.
    for s in sections() {
        for key in &s.title {
            assert_ne!(tr(Lang::En, key), *key, "no text for {key}");
        }
    }
}

#[test]
fn search_finds_tools_by_name_and_summary() {
    assert!(matches("polygon", "hexagon"));
    assert!(matches("polygon", "HEXAGON"));
    assert!(matches("circle_3pt", "through three points"));
    assert!(matches("profile", ""));
    assert!(!matches("line", "hexagon"));
}

/// `docs/TOOLS.md` is the library as Markdown; `UPDATE_TOOLS_MD=1`
/// rewrites it.
#[cfg(not(target_arch = "wasm32"))]
#[test]
fn tools_md_is_up_to_date() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/TOOLS.md");
    let text = markdown();
    if std::env::var_os("UPDATE_TOOLS_MD").is_some() {
        std::fs::write(&path, &text).expect("docs/TOOLS.md can be written");
        return;
    }
    let stored = std::fs::read_to_string(&path).unwrap_or_default();
    assert!(
        stored.replace("\r\n", "\n") == text,
        "docs/TOOLS.md is not what the tool library generates; run \
         UPDATE_TOOLS_MD=1 cargo test -p kangal-commands tools_md and commit the file"
    );
}
