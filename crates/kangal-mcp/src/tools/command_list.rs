// SPDX-License-Identifier: AGPL-3.0-or-later
//! `list_commands`: how many commands there are and where, or the rows of
//! those asked for. A row says what is needed to run it; the rest of what is
//! known of a command only with `full`.

use super::*;
use crate::map;
use kangal_core::workbench::{command_info, commands, workbench, CommandInfo};

const HOW: &str = "list_commands with 'query' (words), 'aim' (a key of abilities) or 'workbench' \
                   gives the commands; full: true everything known of each";
/// Commands that run in every workbench.
const EVERYWHERE: &str = "everywhere";

pub(super) fn definition() -> Value {
    let text = |what: &str| json!({"type": "string", "description": what});
    tool(
        "list_commands",
        "The commands by 'query' (words; the tool search, best first: names, families, summaries and \
         synonyms, \"extrude\" finds Pad; blocks of graphs come beside them), by 'aim' (a key of abilities) or by 'workbench'; together \
         they narrow. Each row: id, name, and enabled or why it cannot run now (why_not). Without \
         any of them: the workbenches with the number of their commands. full: also workbench, \
         location, checked (toggles and choices), shortcut, ribbon place and family.",
        schema(
            json!({
                "query": text("Words to search for"),
                "aim": text("A key of the map: strength, drawing"),
                "workbench": text("part_design, sketcher, ... or everywhere"),
                "full": {"type": "boolean", "description": "Everything known of each command (default false)"},
            }),
            &[],
        ),
    )
}

pub(super) fn call(s: &Session, args: &Args) -> Result<Value, String> {
    let (query, aim) = (opt_string(args, "query")?, opt_string(args, "aim")?);
    let (bench, full) = (opt_string(args, "workbench")?, flag(args, "full")?);
    if query.is_none() && aim.is_none() && bench.is_none() && !full {
        return Ok(overview(s));
    }
    let of_aim = aim.map(commands_of).transpose()?;
    if let Some(b) = bench.filter(|b| !benches().contains(b)) {
        let known = benches().join(", ");
        return Err(format!("no workbench '{b}': {known}"));
    }
    let wanted = |id: &str| {
        of_aim.as_ref().is_none_or(|ids| ids.contains(&id))
            && bench.is_none_or(|b| command_info(id).is_some_and(|c| bench_of(c) == b))
    };
    let rows: Vec<Value> = match query {
        Some(words) => {
            let hits = s.search_tools(words).into_iter().filter(|h| wanted(h.id));
            hits.filter_map(|h| {
                let mut row = match full {
                    true => state::command_json(s, command_info(h.id)?),
                    false => json!({"id": h.id}),
                };
                // What the search says of it: a family by its own name.
                row["name"] = json!(h.name);
                if full {
                    row["location"] = json!(h.location);
                    row["pinned"] = json!(h.pin);
                }
                Some(can_run(row, h.enabled, h.reason.as_deref(), full))
            })
            .collect()
        }
        None => {
            let found = commands().iter().filter(|c| wanted(c.id));
            found
                .map(|c| {
                    let row = match full {
                        true => state::command_json(s, c),
                        false => json!({"id": c.id, "name": tr(s.lang, c.id)}),
                    };
                    let why = s.disabled_reason(c.id).map(|why| tr(s.lang, why));
                    can_run(row, s.enabled(c.id), why, full)
                })
                .collect()
        }
    };
    let mut out = json!({"count": rows.len(), "commands": rows});
    // Blocks of graphs belong to no aim and to no workbench.
    let words = query.filter(|_| aim.is_none() && bench.is_none());
    let blocks = words.map_or_else(Vec::new, |w| map::blocks_for(w, 8));
    if !blocks.is_empty() {
        out["blocks"] = blocks.iter().map(|b| b.json()).collect();
    }
    Ok(out)
}

/// `row` with whether the command can run now, or why not (both when
/// `full`), and without what is empty.
fn can_run(mut row: Value, enabled: bool, why: Option<&str>, full: bool) -> Value {
    let why = why.filter(|_| !enabled);
    if full || why.is_none() {
        row["enabled"] = json!(enabled);
    }
    row["why_not"] = json!(why);
    if let Some(row) = row.as_object_mut() {
        row.retain(|_, v| !v.is_null());
    }
    row
}

fn commands_of(aim: &str) -> Result<Vec<&'static str>, String> {
    let at = map::aims().iter().position(|a| a.key == aim);
    let at = at.ok_or_else(|| {
        let keys: Vec<&str> = map::aims().iter().map(|a| a.key.as_str()).collect();
        format!("no aim '{aim}': {}", keys.join(", "))
    })?;
    let own = map::abilities().iter().filter(|a| a.aim == at);
    Ok(own.flat_map(|a| a.commands.iter().copied()).collect())
}

fn bench_of(c: &CommandInfo) -> &'static str {
    c.workbench.map_or(EVERYWHERE, state::workbench_key)
}

/// The workbenches that have commands, in the order of the registry.
fn benches() -> Vec<&'static str> {
    let mut keys = Vec::new();
    for key in commands().iter().map(bench_of) {
        if !keys.contains(&key) {
            keys.push(key);
        }
    }
    keys
}

fn overview(s: &Session) -> Value {
    let row = |key: &str| {
        let own: Vec<_> = commands().iter().filter(|c| bench_of(c) == key).collect();
        let bench = own.first().and_then(|c| c.workbench);
        let mut row = json!({
            "workbench": key,
            "commands": own.len(),
            "enabled": own.iter().filter(|c| s.enabled(c.id)).count(),
        });
        if let Some(b) = bench {
            row["name"] = json!(tr(s.lang, workbench(b).name));
        }
        row
    };
    let rows: Vec<Value> = benches().into_iter().map(row).collect();
    json!({"count": commands().len(), "workbenches": rows, "how": HOW})
}
