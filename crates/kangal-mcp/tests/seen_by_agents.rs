// SPDX-License-Identifier: AGPL-3.0-or-later
//! The list of what agents see: every tool with its arguments, every command
//! with the keys of its dialog (docs/rules/agents-and-macros.md, "At every
//! update"). It is kept in `docs/seen-by-agents/now.txt`, so each change is
//! seen where the change is read. `public.txt` beside it is the list of the
//! last public version; without one nothing is compared.
//!
//! ```text
//! AGENTS_SEE=1 cargo test -p kangal-mcp --test seen_by_agents    write now.txt
//! cargo test -p kangal-mcp --test seen_by_agents since -- --nocapture    tell the difference
//! ```
#![cfg(feature = "all")]

use kangal_core::workbench::{commands, workbenches, CommandInfo};
use kangal_mcp::map::{opened, recipes};
use kangal_mcp::tools::{definitions, screenshot_definition};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

kangal_commands::install_for_tests!();

const HEAD: &str = "\
# What agents see. Written by AGENTS_SEE=1 cargo test -p kangal-mcp --test seen_by_agents
# (docs/rules/agents-and-macros.md); do not edit by hand.
# command <id>: its keys for set_field as the dialog opens on an empty document of its kind; more may come
#   as it is filled, and are not here. `-`: it acts at once. `clicks`: it opens without such keys.
# tool <name>: its arguments; `!`: it must be given.
";

fn in_repo(path: &str) -> PathBuf {
    let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../../");
    PathBuf::from(format!("{root}{path}"))
}

fn stored(path: &str) -> Option<String> {
    let text = std::fs::read_to_string(in_repo(path)).ok()?;
    Some(text.replace("\r\n", "\n"))
}

// ---- the list ----------------------------------------------------------------

fn list() -> String {
    let mut tools = definitions();
    tools.push(screenshot_definition());
    let mut lines: Vec<String> = commands().iter().map(command_line).collect();
    lines.extend(tools.iter().map(tool_line));
    lines.sort();
    format!("{HEAD}{}\n", lines.join("\n"))
}

fn command_line(info: &CommandInfo) -> String {
    let rows = match opened(info) {
        None => "-".to_owned(),
        Some(o) if o.rows.is_empty() => "clicks".to_owned(),
        Some(o) => sorted(o.rows.iter().map(key_of_dialog).collect()),
    };
    format!("command {}: {rows}", info.id)
}

/// By name: a row that only moves in its dialog changes nothing for an agent.
fn sorted(mut rows: Vec<String>) -> String {
    rows.sort();
    rows.join("; ")
}

/// Key, kind, unit and choices. Not its value, which may follow the settings.
fn key_of_dialog(row: &Value) -> String {
    let text = |name: &str| row[name].as_str().unwrap_or_default();
    let mut out = format!("{} {}", text("key"), text("type"));
    if !text("unit").is_empty() {
        out += &format!(" {}", text("unit"));
    }
    if let Some(options) = row["options"].as_array() {
        let names: Vec<&str> = options.iter().filter_map(Value::as_str).collect();
        // One line, and `;` parts the rows.
        let names = names.join(" | ").replace(';', ",").replace('\n', " ");
        out += &format!(" ({names})");
    }
    out
}

fn tool_line(tool: &Value) -> String {
    let schema = &tool["inputSchema"];
    let needed = schema["required"].as_array();
    let needed = |name: &str| needed.is_some_and(|all| all.iter().any(|n| n == name));
    let arguments = schema["properties"].as_object().into_iter().flatten();
    let rows = arguments.map(|(name, about)| {
        let must = if needed(name) { " !" } else { "" };
        format!("{name} {}{must}", shape(about))
    });
    let rows = sorted(rows.collect());
    let name = tool["name"].as_str().unwrap_or_default();
    format!("tool {name}: {}", if rows.is_empty() { "-" } else { &rows })
}

/// The kind of an argument, with its words and what it holds.
fn shape(about: &Value) -> String {
    let word = |v: &Value| v.as_str().map_or_else(|| v.to_string(), str::to_owned);
    if let Some(words) = about["enum"].as_array() {
        let words: Vec<String> = words.iter().map(word).collect();
        return format!("({})", words.join(" | "));
    }
    let mut out = match &about["type"] {
        Value::Array(kinds) => kinds.iter().map(word).collect::<Vec<_>>().join("/"),
        Value::String(kind) => kind.clone(),
        _ => "any".to_owned(),
    };
    if about["items"].is_object() {
        out += &format!(" of {}", shape(&about["items"]));
    }
    if let Some(inner) = about["properties"].as_object() {
        let inner = inner.iter().map(|(k, v)| format!("{k} {}", shape(v)));
        out += &format!(" {{{}}}", inner.collect::<Vec<_>>().join(", "));
    }
    out
}

#[test]
fn the_list_of_what_agents_see_is_up_to_date() {
    let (path, now) = ("docs/seen-by-agents/now.txt", list());
    if std::env::var_os("AGENTS_SEE").is_some() {
        let path = in_repo(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, now).unwrap();
        return;
    }
    let before = stored(path).unwrap_or_default();
    let changes = compared(&before, &now).told();
    assert!(
        before == now,
        "{path} is not what agents see now:\n{changes}\nIs each change meant? Then run \
         AGENTS_SEE=1 cargo test -p kangal-mcp --test seen_by_agents and commit the file"
    );
}

// ---- against the last public version ------------------------------------------

/// `command pad` to its rows, each by its name.
type Seen<'a> = BTreeMap<&'a str, BTreeMap<&'a str, &'a str>>;

fn read(text: &str) -> Seen<'_> {
    let lines = text.lines().filter(|l| !l.starts_with('#'));
    let lines = lines.filter_map(|l| l.split_once(": "));
    // `-` and `clicks` are no rows: they have no kind.
    let row = |r| str::split_once(r, ' ');
    lines
        .map(|(head, all)| (head, all.split("; ").filter_map(row).collect()))
        .collect()
}

#[derive(Default)]
struct Changes {
    new: Vec<String>,
    gone: Vec<String>,
    other: Vec<String>,
    /// The bare names of what is gone or other: scripts of people use them.
    names: BTreeSet<String>,
}

impl Changes {
    fn told(&self) -> String {
        let part = |title: &str, rows: &[String]| match rows.is_empty() {
            true => String::new(),
            false => format!("{title}:\n- {}\n", rows.join("\n- ")),
        };
        part("New", &self.new) + &part("Gone", &self.gone) + &part("Changed", &self.other)
    }
}

fn compared(before: &str, now: &str) -> Changes {
    let (before, now) = (read(before), read(now));
    let mut out = Changes::default();
    for head in now.keys().filter(|h| !before.contains_key(*h)) {
        out.new.push((*head).to_owned());
    }
    for (head, old) in &before {
        let name = head.split_once(' ').map_or(*head, |h| h.1);
        let Some(rows) = now.get(head) else {
            out.gone.push((*head).to_owned());
            out.names.insert(name.to_owned());
            continue;
        };
        for (key, kind) in rows.iter().filter(|r| !old.contains_key(r.0)) {
            out.new.push(format!("{head}: {key} {kind}"));
        }
        for (key, kind) in old {
            match rows.get(key) {
                Some(same) if same == kind => continue,
                Some(other) => out.other.push(format!("{head}: {key} {kind} -> {other}")),
                None => out.gone.push(format!("{head}: {key} {kind}")),
            }
            out.names.insert((*key).to_owned());
        }
    }
    out
}

/// Does `text` hold `name` as a word of its own?
fn holds(text: &str, name: &str) -> bool {
    let part = |c: char| !(c.is_alphanumeric() || c == '_');
    text.split(part).any(|w| w == name)
}

#[test]
fn what_is_gone_or_other_since_the_last_public_version_stands_in_the_changelog() {
    let Some(public) = stored("docs/seen-by-agents/public.txt") else {
        println!("no public version yet: nothing to compare with");
        return;
    };
    let changes = compared(&public, &list());
    println!("{}", changes.told());
    let log = stored("CHANGELOG.md").expect("the changelog");
    let newest = log.split("\n## ").nth(1).expect("a version in it");
    let untold = changes.names.iter().filter(|n| !holds(newest, n));
    let untold: Vec<&String> = untold.collect();
    assert!(
        untold.is_empty(),
        "the newest part of CHANGELOG.md does not name {untold:?}:\n{}",
        changes.told()
    );
}

#[test]
fn a_comparison_names_what_came_what_went_and_what_is_other() {
    let before = "# head\ncommand hose: f_a length mm; f_b choice (One | Two)\n\
                  command old: -\ntool ok: -\n";
    let now = "command hose: f_b choice (One); f_c bool\ncommand new: clicks\ntool ok: at any !\n";
    let c = compared(before, now);
    assert_eq!(
        c.new,
        ["command new", "command hose: f_c bool", "tool ok: at any !"]
    );
    assert_eq!(c.gone, ["command hose: f_a length mm", "command old"]);
    assert_eq!(
        c.other,
        ["command hose: f_b choice (One | Two) -> choice (One)"]
    );
    let names: Vec<&str> = c.names.iter().map(String::as_str).collect();
    assert_eq!(names, ["f_a", "f_b", "old"]);
    assert!(compared(now, now).told().is_empty());
    assert!(holds("`f_a` is gone", "f_a") && !holds("f_angle", "f_a"));
}

// ---- recipes -------------------------------------------------------------------

/// Workbenches no recipe shows yet, and why. A row leaves with its recipe.
const WITHOUT_RECIPE: &[(&str, &str)] = &[
    (
        "tab_artisan",
        "recipe 7 builds a graph with the tools for it, not with commands",
    ),
    ("tab_composites", "being written"),
    ("tab_freeform", "to be written"),
    ("tab_kinematics", "to be written"),
    ("tab_machines", "to be written"),
    ("tab_machining", "to be written"),
    ("tab_pipes", "to be written"),
];

/// By the commands that stand in one tab alone: the group with Sketch is in many.
#[test]
fn every_workbench_is_shown_by_a_recipe() {
    let mut run = BTreeSet::new();
    for call in recipes().iter().flat_map(|r| &r.calls) {
        let Some(("run_command", arguments)) = call.split_once(' ') else {
            continue;
        };
        let arguments: Value = serde_json::from_str(arguments).expect(call);
        run.extend(arguments["command"].as_str().map(str::to_owned));
    }
    let tabs: Vec<(&str, BTreeSet<&str>)> = workbenches()
        .iter()
        .flat_map(|w| w.tabs)
        .map(|t| {
            let all = t.toolbars.iter().flat_map(|b| b.commands).copied();
            (t.name, all.collect())
        })
        .collect();
    let mut without = Vec::new();
    for (tab, all) in &tabs {
        let alone = |id: &&&str| tabs.iter().filter(|t| t.1.contains(**id)).count() == 1;
        let own: Vec<&&str> = all.iter().filter(alone).collect();
        if !own.is_empty() && !own.iter().any(|id| run.contains(**id)) {
            without.push(*tab);
        }
    }
    without.sort_unstable();
    let known: Vec<&str> = WITHOUT_RECIPE.iter().map(|e| e.0).collect();
    assert_eq!(
        without, known,
        "left: tabs whose commands no recipe of docs/guide/agents.md runs; right: \
         WITHOUT_RECIPE. A new one needs a recipe, one that has its recipe leaves the list"
    );
}
