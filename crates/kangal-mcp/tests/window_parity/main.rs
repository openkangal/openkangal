// SPDX-License-Identifier: AGPL-3.0-or-later
//! Whatever a person can do in the window can be done over the agent
//! interface (docs/design/agent-parity.md). This test reads the sources, so
//! that a new way of the window without one for agents fails here:
//!
//! - what the window does goes through methods of the core that change
//!   something; each is called by the agent interface too, or stands in
//!   `ways::METHODS` with the tool or command that does the same, or with
//!   the reason why only a window needs it;
//! - every window and question the program opens stands in `ways::WINDOWS`;
//! - a command the window names is one that `list_commands` gives.
//!
//! The kinds of dialog rows and of file requests need no such list: the
//! agent interface matches on all of them, or does not compile.

use kangal_mcp::{tools, SCREENSHOT_TOOL};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

mod source;
mod ways;
use ways::Way;

kangal_commands::install_for_tests!();

fn crate_folder(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join(name)
}

/// The sources of crate `name` without its tests, by path below `src`.
fn sources(name: &str) -> BTreeMap<String, String> {
    let top = crate_folder(name).join("src");
    let mut all = BTreeMap::new();
    let mut folders = vec![top.clone()];
    while let Some(folder) = folders.pop() {
        for entry in std::fs::read_dir(&folder).expect("the sources are there") {
            let path = entry.unwrap().path();
            let below = path.strip_prefix(&top).unwrap().to_string_lossy();
            let below = below.replace('\\', "/");
            if below.contains("test") || below.contains("snapshots") {
                continue;
            }
            if path.is_dir() {
                folders.push(path);
            } else if below.ends_with(".rs") {
                all.insert(below, std::fs::read_to_string(&path).unwrap());
            }
        }
    }
    all
}

fn calls(sources: &BTreeMap<String, String>) -> BTreeSet<String> {
    let code = sources.values().map(|text| source::code(text));
    code.flat_map(|text| source::called(&text)).collect()
}

/// Whether `way` leads anywhere: the tool or the command is there.
fn leads(way: &Way) -> bool {
    match way {
        Way::Tool(name) => {
            *name == SCREENSHOT_TOOL || tools::definitions().iter().any(|t| t["name"] == **name)
        }
        Way::Command(id) => kangal_core::workbench::command_info(id).is_some(),
        Way::Window(reason) => !reason.is_empty(),
    }
}

#[test]
fn what_the_window_changes_an_agent_can_change() {
    let core = sources("kangal-core");
    let changing = core.values().map(|text| source::code(text));
    let changing: BTreeSet<String> = changing.flat_map(|t| source::changing(&t)).collect();
    assert!(changing.contains("set_field") && changing.contains("opened"));
    let window = calls(&sources("kangal-app"));
    let agent = calls(&sources("kangal-mcp"));
    assert!(window.contains("set_field") && agent.contains("set_field"));
    let known: BTreeMap<&str, &Way> = ways::METHODS.iter().map(|(n, w)| (*n, w)).collect();
    assert_eq!(known.len(), ways::METHODS.len(), "a method stands twice");
    let only_window = |name: &&String| window.contains(*name) && !agent.contains(*name);
    let missing: Vec<&String> = changing
        .iter()
        .filter(only_window)
        .filter(|name| !known.contains_key(name.as_str()))
        .collect();
    assert!(
        missing.is_empty(),
        "the window calls {missing:?} of the core, the agent interface does not: give agents a \
         way (docs/design/agent-parity.md), then call it in kangal-mcp or name the way in \
         tests/window_parity/ways.rs"
    );
    let stale: Vec<&&str> = known
        .keys()
        .filter(|name| !only_window(&&name.to_string()) || !changing.contains(**name))
        .collect();
    assert!(stale.is_empty(), "no longer needed in ways.rs: {stale:?}");
    for (name, way) in ways::METHODS {
        assert!(leads(way), "{name}: {way:?} is not there");
    }
}

#[test]
fn every_window_and_question_has_a_way() {
    let mut open = BTreeSet::new();
    for (file, text) in sources("kangal-app") {
        open.extend(source::windows(&file, &text));
    }
    assert!(open.contains("confirm"), "{open:?}");
    let known: BTreeSet<String> = ways::WINDOWS.iter().map(|(n, _)| n.to_string()).collect();
    let missing: Vec<_> = open.difference(&known).collect();
    assert!(
        missing.is_empty(),
        "new windows {missing:?}: how does an agent see and answer them? Name the way in \
         tests/window_parity/ways.rs"
    );
    let stale: Vec<_> = known.difference(&open).collect();
    assert!(stale.is_empty(), "no longer opened: {stale:?}");
    for (name, way) in ways::WINDOWS {
        assert!(leads(way), "{name}: {way:?} is not there");
    }
}

#[test]
fn every_command_the_window_names_is_listed() {
    let mut unknown = BTreeSet::new();
    let mut count = 0;
    for (file, text) in sources("kangal-app") {
        for id in source::commands_run(&text) {
            count += 1;
            if kangal_core::workbench::command_info(&id).is_none() {
                unknown.insert(format!("{file}: {id}"));
            }
        }
    }
    assert!(count > 15, "the search found only {count}");
    assert!(unknown.is_empty(), "no such command: {unknown:?}");
}
