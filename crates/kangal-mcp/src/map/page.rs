// SPDX-License-Identifier: AGPL-3.0-or-later
//! The pages of the map: the top with every aim, an aim, one of its
//! abilities, a command with the keys of its dialog, a recipe, a chapter of
//! the guide. Each is short text that names the pages next to it, so that
//! one goes from any to any other.

use super::blocks::{block_page, blocks_for};
use super::{ability_of, aim, aims, of_aim, recipe, recipes, words, Ability, Aim};
use crate::{guide, state};
use kangal_core::analysis::StudyKind;
use kangal_core::command::{self, Field};
use kangal_core::help;
use kangal_core::i18n::{tr, Lang};
use kangal_core::name::{address, shown};
use kangal_core::workbench::{command_info, CommandInfo, WorkbenchId};
use kangal_core::workspace::{DocumentKind, Workspace};
use serde_json::{json, Value};

/// No page is longer than so many characters.
pub const MOST: usize = 4000;

/// The address of the map among the resources.
const ADDRESS: &str = address!("abilities");

const LOOP: &str = "\
Work as a person at the window does: run_command starts a command, clicks (click_feature, \
click_sub, sketch_point) fill its selection boxes, set_field its values, ok ends it. Every reply \
says what changed, what the program waits for, and why something failed. find_subs finds faces and \
edges by geometry. Units: mm, degrees, N, MPa; moments of loads N\u{b7}m.\n\
Hold each computed result against a second look (balance, a sum by hand, a finer mesh) and say how \
far it can be trusted. When the program itself is wrong, write a report with the person: \
abilities {\"at\": \"guide/trust\"}.";

/// Said while the first number of the version is 0, for a person relies on
/// what an agent hands on (docs/rules/updates.md). It goes by itself at 1.0.0.
fn early() -> &'static str {
    match env!("CARGO_PKG_VERSION_MAJOR") {
        "0" => {
            " This is an early version, not a stable one: tell the person so before they rely \
             on a result or a file format (guide/trust)."
        }
        _ => "",
    }
}

/// What the client is told when it connects: the top of the map and how one
/// works.
pub fn instructions() -> String {
    let lines: String = aims().iter().map(line).collect();
    format!(
        "{} designs and computes: parts, assemblies, drawings, analyses, manufacturing.{}\n\n\
         MAP (key: what can be done). Before you begin, call abilities {{\"at\": key}}: it \
         tells the commands, limits and a recipe that runs; abilities {{\"aim\": words}} finds \
         the key.\n{lines}\n{LOOP}\nMore tools are in sets (tool_sets); call_tool reaches every \
         one. The guide: abilities {{\"at\": \"guide/agents\"}}.",
        shown!(),
        early()
    )
}

/// Every aim by key and title, for the description of the tool.
pub fn titles() -> String {
    let rows: Vec<String> = aims()
        .iter()
        .map(|a| format!("{} ({})", a.key, a.title))
        .collect();
    rows.join(", ")
}

fn line(a: &Aim) -> String {
    format!("- {}: {}\n", a.key, a.line)
}

/// The page `at` names; `None` when there is no such page.
pub fn page(ws: &Workspace, at: &str) -> Option<String> {
    let at = at.trim().trim_matches('/');
    let (first, rest) = at.split_once('/').unwrap_or((at, ""));
    let text = match (first, rest) {
        ("", _) => top(ws),
        ("recipe", key) => recipe_page(key)?,
        ("guide", what) => return guide_page(what),
        (key, "") => match aim(key) {
            Some(a) => aim_page(a),
            None => command_page(key).or_else(|| block_page(key))?,
        },
        (key, what) => {
            let a = aim(key)?;
            match of_aim(a).find(|b| b.key == what) {
                Some(b) => ability_page(a, b),
                None => command_page(what)?,
            }
        }
    };
    Some(fitting(text))
}

/// `text`, cut at the end of a line when it is too long.
fn fitting(text: String) -> String {
    fitting_with(text, "")
}

/// `text` and after it `end`, which is never cut.
fn fitting_with(text: String, end: &str) -> String {
    const CUT: &str = "\n(cut: get_tool_help and the guide have the rest)\n";
    let room = MOST.saturating_sub(end.chars().count());
    if text.chars().count() <= room {
        return text + end;
    }
    let short: String = text.chars().take(room.saturating_sub(CUT.len())).collect();
    let line = short.rfind('\n').unwrap_or(short.len());
    format!("{}{CUT}{end}", &short[..line])
}

// ---- the top -----------------------------------------------------------------

fn top(ws: &Workspace) -> String {
    let lines: String = aims().iter().map(line).collect();
    format!(
        "# What {} can do\n\n{}\n\n{lines}\n\
         Next: abilities {{\"at\": key}} for one of these, {{\"aim\": \"words\"}} to search, \
         {{\"at\": \"recipe\"}} for the recipes, {{\"at\": \"guide/agents\"}} for the guide.\n",
        shown!(),
        now(ws)
    )
}

/// With what the workspace has in front, in the words of [`Aim::when`].
fn front(ws: &Workspace) -> &'static str {
    if !ws.has_document() {
        return "none";
    }
    match DocumentKind::of(&ws.cx.doc) {
        DocumentKind::Part => {
            let features = &ws.cx.doc.state.features;
            match features.iter().any(|f| f.kind.is_solid_feature()) {
                true => "solid",
                false => "part",
            }
        }
        kind => kind.key(),
    }
}

/// What is in front and what can be done with it next.
fn now(ws: &Workspace) -> String {
    if let Some(id) = ws.active_id() {
        return format!(
            "Now: the command {id} runs. Its dialog: abilities {{\"at\": \"{id}\"}}; ok or cancel \
             ends it."
        );
    }
    let front = front(ws);
    let name = &ws.cx.doc.state.name;
    let what = match front {
        "none" => "no document is open".to_owned(),
        _ if ws.cx.workbench == WorkbenchId::Sketcher => {
            return format!(
                "Now: a sketch of {name} is open. Draw and constrain it (sketch), then \
                 run_command exit_sketch."
            )
        }
        "part" => format!("the part {name} has no body yet"),
        "solid" => format!("the part {name} has a body"),
        kind => format!("the {kind} {name} is open"),
    };
    let fits = aims().iter().filter(|a| a.when.iter().any(|w| w == front));
    let keys: Vec<&str> = fits.map(|a| a.key.as_str()).collect();
    format!("Now: {what}. Possible with it: {}.", keys.join(", "))
}

/// The aims, commands, blocks and recipes that fit an aim in words.
pub fn of_words(ws: &Workspace, text: &str) -> String {
    let aims = words::aims_for(text);
    let commands = words::commands_for(text);
    let blocks = blocks_for(text, 4);
    if aims.is_empty() && commands.is_empty() && blocks.is_empty() {
        return top(ws);
    }
    let mut out = format!(
        "# For \"{}\"\n\n",
        text.chars().take(200).collect::<String>()
    );
    for a in &aims {
        out += &line(a);
        if let Some(key) = a.recipes.first() {
            out += &format!("  recipe: abilities {{\"at\": \"recipe/{key}\"}}\n");
        }
    }
    if !commands.is_empty() {
        out += "\nCommands:\n";
        for id in commands {
            out += &command_line(id, 110);
        }
    }
    if !blocks.is_empty() {
        out += "\nBlocks of graphs (abilities {\"at\": block} tells how it is placed):\n";
        out.extend(blocks.iter().map(|b| b.line()));
    }
    out += &format!(
        "\n{}\nNext: abilities {{\"at\": key, command or block}}.\n",
        now(ws)
    );
    fitting(out)
}

// ---- an aim and its abilities ------------------------------------------------

fn aim_page(a: &Aim) -> String {
    let mut out = format!(
        "# {} ({})\n\n{}.\n\nBegin: {}\n",
        a.title, a.key, a.line, a.begin
    );
    if !a.sets.is_empty() {
        out += &format!("Tools: tool_sets {{\"on\": \"{}\"}}.\n", a.sets.join(","));
    }
    if let Some(key) = a.recipes.first() {
        let more = a.recipes[1..].iter().map(|r| format!(", recipe/{r}"));
        out += &format!(
            "Recipe that runs: recipe/{key}{}.\n",
            more.collect::<String>()
        );
    }
    out += "\nAbilities:\n";
    let all: Vec<&Ability> = of_aim(a).collect();
    let room = (MOST - 1500) / all.len().max(1);
    for b in all {
        let head = format!("- {}/{}: ", a.key, b.key);
        let ids = b.commands.join(", ");
        out += &format!(
            "{head}{}\n",
            cut(&ids, room.saturating_sub(head.len()).max(12))
        );
    }
    out += "\nLimits:\n";
    for l in &a.limits {
        out += &format!("- {l}\n");
    }
    out += &format!("\n{}Guide: guide/{}.\n", then(a), a.chapter);
    out
}

/// The neighbours of an aim.
fn then(a: &Aim) -> String {
    let of = |key: &String| aim(key).map(|n| format!("{} ({})", n.key, n.title));
    let rows: Vec<String> = a.next.iter().filter_map(of).collect();
    match rows.is_empty() {
        true => String::new(),
        false => format!("Then: {}.\n", rows.join(", ")),
    }
}

fn ability_page(a: &Aim, b: &Ability) -> String {
    let mut out = format!("# {} › {}\n\n", a.title, b.title);
    let room = (MOST - 700) / b.commands.len().max(1);
    for id in &b.commands {
        out += &command_line(id, room);
    }
    out += "\nabilities {\"at\": command} tells the keys of its dialog and its limits.\n";
    let others = of_aim(a).filter(|o| o.key != b.key).take(12);
    let others: Vec<String> = others.map(|o| format!("{}/{}", a.key, o.key)).collect();
    if !others.is_empty() {
        out += &format!("Beside it: {}.\n", others.join(", "));
    }
    out + &then(a)
}

/// A command in one line of at most `room` characters; the id is never cut.
fn command_line(id: &str, room: usize) -> String {
    // A study is told by the question it answers.
    let study = StudyKind::all_new().find(|k| k.about().command == id);
    let what = match study {
        Some(kind) => tr(Lang::En, kind.about().question),
        None => help::entry(id).map_or("", |e| e.summary.en),
    };
    let left = room.saturating_sub(id.len() + 6);
    match left < 16 || what.is_empty() {
        true => format!("- {id}\n"),
        false => format!("- {id}: {}\n", cut(first_sentence(what), left)),
    }
}

fn first_sentence(text: &str) -> &str {
    text.split_once(". ")
        .map_or(text, |t| t.0)
        .trim_end_matches('.')
}

/// The beginning of `text`, whole words, with dots when something is gone.
fn cut(text: &str, most: usize) -> String {
    if text.chars().count() <= most {
        return text.to_owned();
    }
    let short: String = text.chars().take(most.saturating_sub(4)).collect();
    let end = short.rfind(' ').unwrap_or(short.len());
    format!("{} ...", short[..end].trim_end_matches(','))
}

// ---- a command ---------------------------------------------------------------

fn command_page(id: &str) -> Option<String> {
    let info = command_info(id)?;
    let ability = ability_of(id)?;
    let a = &aims()[ability.aim];
    let mut out = format!("# {} ({id})\n\n", tr(Lang::En, id));
    let place = info
        .workbench
        .map_or("every workbench", state::workbench_key);
    out += &format!("{}/{} › {place}\n", a.key, ability.key);
    let help = help::entry(id);
    if let Some(e) = help {
        out += &format!("{}\n", e.summary.en);
        if !e.when.is_empty() {
            out += &format!("When: {}\n", cut(e.when.en, 300));
        }
    }
    out += &dialog(info);
    if let Some(e) = help {
        if !e.steps.is_empty() {
            out += "\nSteps at the window:\n";
            for s in e.steps.iter().take(6) {
                out += &format!("- {}\n", cut(s.en, 170));
            }
        }
        if !e.tips.is_empty() {
            out += &format!("\nLimits and tips: {}\n", cut(e.tips.en, 600));
        }
    }
    let beside = ability.commands.iter().filter(|c| **c != id).take(10);
    let beside: Vec<&str> = beside.copied().collect();
    if !beside.is_empty() {
        out += &format!("\nBeside it: {}.\n", beside.join(", "));
    }
    let mut end = then(a);
    end += &format!("All of the help: get_tool_help {{\"command\": \"{id}\"}}.\n");
    Some(fitting_with(out, &end))
}

/// A new document of the kind the commands of a workbench work on. What the
/// user has open is not asked: the page is the same for everyone.
fn empty_document(of: Option<WorkbenchId>) -> Workspace {
    let mut ws = Workspace::new();
    let _ = match of {
        Some(WorkbenchId::Assembly) => ws.new_product(),
        Some(WorkbenchId::Drafting) => ws.new_drawing(),
        Some(WorkbenchId::Analysis) => ws.new_analysis(),
        Some(WorkbenchId::DesignGraph) => ws.new_design_graph(),
        Some(WorkbenchId::PartDesign | WorkbenchId::Sketcher) | None => return ws,
    };
    ws
}

/// What a command shows as it opens on an empty document of its kind.
pub struct Opened {
    /// What it says first.
    pub prompt: String,
    /// Its rows that can be set or filled, as `get_state` tells them.
    pub rows: Vec<Value>,
}

/// The dialog of a command as it opens; `None`: it acts at once. The page of a
/// command and the list of what agents see (`tests/seen_by_agents.rs`) read it.
pub fn opened(info: &CommandInfo) -> Option<Opened> {
    let ws = empty_document(info.workbench);
    let made = command::create(info.id, &ws.cx)?;
    let settings = made.settings();
    let rows: Vec<Field> = made.fields();
    let rows = rows.iter().chain(&settings.rows).chain(&settings.more);
    let rows = rows.map(|f| state::field_json(&ws, f)).filter(can_be_set);
    Some(Opened {
        prompt: tr(Lang::En, made.prompt()).to_owned(),
        rows: rows.collect(),
    })
}

/// The keys of the dialog, or what the command waits for without one.
fn dialog(info: &CommandInfo) -> String {
    let Some(Opened { prompt, rows }) = opened(info) else {
        return "It acts at once, without a dialog.\n".to_owned();
    };
    let mut out = format!("It first says: {prompt}\n");
    let rows: Vec<String> = rows.iter().filter_map(row_line).collect();
    if !rows.is_empty() {
        let room = 1500 / rows.len().max(1);
        out += "\nKeys for set_field (more may appear as it is filled):\n";
        out.extend(rows.iter().map(|r| format!("- {}\n", cut(r, room.max(60)))));
    }
    out
}

/// Not a row that only tells something.
fn can_be_set(row: &Value) -> bool {
    !matches!(
        row["type"].as_str(),
        None | Some("info" | "text" | "count" | "heading" | "reading" | "vector")
    )
}

/// A row that can be set or filled, in one line.
fn row_line(row: &Value) -> Option<String> {
    let kind = row["type"].as_str()?;
    let key = row["key"].as_str()?;
    let label = row["label"].as_str().unwrap_or_default();
    let mut what = match (kind, row["unit"].as_str()) {
        ("selection", _) => "a click".to_owned(),
        ("button", _) => "true presses it".to_owned(),
        (_, Some(unit)) => unit.to_owned(),
        _ => kind.to_owned(),
    };
    if let Some(options) = row["options"].as_array() {
        let names: Vec<&str> = options.iter().filter_map(Value::as_str).collect();
        what = names.join(" | ");
    }
    Some(format!("{key} ({label}): {what}"))
}

// ---- recipes and the guide ---------------------------------------------------

fn recipe_page(key: &str) -> Option<String> {
    if key.is_empty() {
        let of = |r: &super::Recipe| format!("- recipe/{}: {}\n", r.key, r.title);
        let rows: String = recipes().iter().map(of).collect();
        return Some(format!(
            "# Recipes\n\nCalls that run as they stand, in this order: later ones open the files \
             of earlier ones.\n\n{rows}"
        ));
    }
    let r = recipe(key)?;
    let from = aims().iter().filter(|a| a.recipes.iter().any(|k| k == key));
    let from: Vec<&str> = from.map(|a| a.key.as_str()).collect();
    let before: Vec<String> = needs(key);
    let mut out = format!("# {}\n\n", r.title);
    if !before.is_empty() {
        out += &format!("It opens files of: {}.\n\n", before.join(", "));
    }
    Some(format!("{out}{}\n\nAims: {}.\n", r.text, from.join(", ")))
}

/// The recipes that save the files this one opens.
fn needs(key: &str) -> Vec<String> {
    let all = recipes();
    let Some(at) = all.iter().position(|r| r.key == key) else {
        return Vec::new();
    };
    let opened = |calls: &[String], name: &str| calls.iter().any(|c| c.contains(name));
    let saves = |r: &super::Recipe| -> Vec<String> {
        let of = |c: &String| {
            let path = c.strip_prefix("save_file ")?.split('"').nth(3)?;
            Some(format!("\"{path}\""))
        };
        r.calls.iter().filter_map(of).collect()
    };
    let used = |r: &&super::Recipe| saves(r).iter().any(|f| opened(&all[at].calls, f));
    all[..at]
        .iter()
        .filter(used)
        .map(|r| format!("recipe/{}", r.key))
        .collect()
}

/// A chapter of the guide without its tables of commands, in parts that are
/// no longer than a page: `solids`, `solids/2`.
fn guide_page(what: &str) -> Option<String> {
    let (name, part) = what.split_once('/').unwrap_or((what, "1"));
    if name.is_empty() {
        let names: Vec<&str> = guide::names().collect();
        return Some(format!("# Guide\n\nguide/... : {}\n", names.join(", ")));
    }
    let text = guide::chapter(name)?
        .split("## Every command of this field")
        .next()?;
    let parts = parts(text, MOST - 100);
    let at: usize = part.parse().ok()?;
    let body = parts.get(at.checked_sub(1)?)?;
    let more = match at < parts.len() {
        true => format!(
            "\n(part {at} of {}: guide/{name}/{})\n",
            parts.len(),
            at + 1
        ),
        false => String::new(),
    };
    Some(format!("{body}{more}"))
}

/// `text` in pieces of whole lines, none longer than `most` characters
/// unless one line is.
fn parts(text: &str, most: usize) -> Vec<String> {
    let mut out = vec![String::new()];
    let mut long = 0;
    for l in text.split_inclusive('\n') {
        let more = l.chars().count();
        if long + more > most && long > 0 {
            out.push(String::new());
            long = 0;
        }
        long += more;
        if let Some(last) = out.last_mut() {
            last.push_str(l);
        }
    }
    out
}

// ---- resources ---------------------------------------------------------------

/// The page a resource address names.
pub fn at_address(ws: &Workspace, uri: &str) -> Option<String> {
    let rest = uri.strip_prefix(ADDRESS)?;
    match rest.strip_prefix('/') {
        Some(at) => page(ws, at),
        None => rest.is_empty().then(|| page(ws, "")).flatten(),
    }
}

/// The row of `resources/list`: one, and it leads to all others.
pub fn row() -> Value {
    json!({
        "uri": ADDRESS,
        "name": concat!("What ", shown!(), " can do"),
        "description": "The map of abilities: read it first. Every aim, and what is possible now",
        "mimeType": "text/markdown",
    })
}

/// The row of `resources/templates/list`.
pub fn template() -> Value {
    let keys: Vec<&str> = aims().iter().map(|a| a.key.as_str()).collect();
    json!({
        "uriTemplate": format!("{ADDRESS}/{{+at}}"),
        "name": "Page of the map",
        "description": format!(
            "An aim, a command, recipe/... or guide/...; aims: {}", keys.join(", ")),
        "mimeType": "text/markdown",
    })
}
