// SPDX-License-Identifier: AGPL-3.0-or-later
//! The tool library (`kangal_core::help`) as JSON for the `get_tool_help` tool:
//! the same entries the GUI shows on F2, in the language of the session, and
//! the developer part.

use kangal_core::help::{self, Dev, ToolHelp};
use kangal_core::i18n::{tr, Lang};
use serde_json::{json, Value};

fn dev(d: &Dev) -> Value {
    json!({
        "code": d.code,
        "files": d.files,
        "session_events": d.events,
        "data": d.data,
        "kernel": d.kernel,
        "tests": d.tests,
        "design_notes": d.notes,
    })
}

/// One entry, both parts. A text not translated is given in English.
pub fn entry_json(e: &ToolHelp, lang: Lang) -> Value {
    let list = |texts: &[help::Text]| texts.iter().map(|t| t.get(lang)).collect::<Vec<_>>();
    json!({
        "command": e.id,
        "name": tr(lang, e.id),
        "summary": e.summary.get(lang),
        "when": e.when.get(lang),
        "steps": list(e.steps),
        "options_and_values": list(e.inputs),
        "creates": e.creates.get(lang),
        "shortcuts": e.shortcuts.get(lang),
        "tips": e.tips.get(lang),
        "developer": dev(&e.dev),
    })
}

/// The sections of the tool library with the number of their tools; of the
/// `section` asked for (its heading, or words of it) the tools, each with its
/// one-line summary.
pub fn index_json(lang: Lang, section: Option<&str>) -> Result<Value, String> {
    let sections = help::sections();
    let all = || sections.iter().map(|s| (s, s.heading(lang)));
    let Some(asked) = section else {
        // A heading may stand over more than one group of commands.
        let mut counts: Vec<(String, usize)> = Vec::new();
        for (s, heading) in all() {
            match counts.iter_mut().find(|(h, _)| *h == *heading) {
                Some((_, count)) => *count += s.ids.len(),
                None => counts.push((heading.to_string(), s.ids.len())),
            }
        }
        let rows: Vec<Value> = counts
            .iter()
            .map(|(heading, count)| json!({"section": heading, "count": count}))
            .collect();
        return Ok(json!({
            "sections": rows,
            "hint": "get_tool_help with a section gives its tools, with a command id the full entry.",
        }));
    };
    let exact = all().any(|(_, heading)| *heading == *asked);
    let words = asked.to_lowercase();
    let fits = |heading: &str| match exact {
        true => heading == asked,
        false => heading.to_lowercase().contains(&words),
    };
    let mut found: Vec<(String, Vec<&str>)> = Vec::new();
    for (s, heading) in all().filter(|(_, heading)| fits(heading)) {
        match found.iter_mut().find(|(h, _)| *h == *heading) {
            Some((_, ids)) => ids.extend(&s.ids),
            None => found.push((heading.to_string(), s.ids.clone())),
        }
    }
    let rows: Vec<Value> = (found.iter())
        .map(|(heading, ids)| {
            let tools = ids.iter().map(|id| {
                json!({
                    "command": id,
                    "name": tr(lang, id),
                    "summary": help::entry(id).map_or("", |e| e.summary.get(lang)),
                })
            });
            json!({"section": heading, "tools": tools.collect::<Vec<_>>()})
        })
        .collect();
    match rows.is_empty() {
        true => Err(format!(
            "no section '{asked}'; get_tool_help without arguments lists them"
        )),
        false => Ok(json!({ "sections": rows })),
    }
}
