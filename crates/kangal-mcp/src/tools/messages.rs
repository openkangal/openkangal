// SPDX-License-Identifier: AGPL-3.0-or-later
//! `messages`: the list of what the program told the person in this run
//! (docs/design/messages.md). Read only: what is read, removed or cleared is the
//! person's to say.

use super::*;
use kangal_core::messages::Kind;

pub(crate) const MESSAGES: &str = "messages";
/// So many without a limit asked for.
const SOME: usize = 20;

pub(super) fn definitions() -> Vec<Value> {
    vec![tool(
        MESSAGES,
        "What the program told in this run, the newest first: failed features, refusals, warnings, files \
         that could not be saved, computations that ended. Each with its kind, the text, the document, the \
         command and the feature or study (item, an id for click_feature) it came from, and how often it \
         was said. The person sees the same list behind the bell at the upper right; only they remove from \
         it. Ask with after, the highest number you have read, for what is new.",
        schema(
            json!({
                "kind": {"type": "string", "enum": Kind::ALL.map(Kind::name)},
                "after": {"type": "integer", "description": "Only messages with a higher number"},
                "limit": {"type": "integer", "description": "At most so many (default 20)"},
            }),
            &[],
        ),
    )]
}

pub(super) fn call(ws: &mut Workspace, args: &Args) -> Reply {
    match read(ws, args) {
        Ok(v) => Reply::ok(v.to_string()),
        Err(why) => Reply::error(why),
    }
}

fn read(ws: &mut Workspace, args: &Args) -> Result<Value, String> {
    let kind = match opt_string(args, "kind")? {
        None => None,
        Some(name) => {
            let known = Kind::ALL.into_iter().find(|k| k.name() == name);
            Some(known.ok_or_else(|| format!("unknown kind '{name}'"))?)
        }
    };
    let number = |key: &str| match args.get(key) {
        None | Some(Value::Null) => Ok(None),
        Some(v) => v
            .as_u64()
            .map(Some)
            .ok_or(format!("'{key}' is a number from 0 on")),
    };
    let after = number("after")?.unwrap_or(0);
    let limit = number("limit")?.map_or(SOME, |n| n as usize);
    ws.follow_messages();
    let lang = ws.lang;
    let list = ws.messages().iter().take_while(|m| m.number > after);
    let list = list
        .filter(|m| kind.is_none_or(|k| k == m.kind))
        .take(limit);
    let list = list.map(|m| {
        json!({
            "number": m.number,
            "kind": m.kind.name(),
            "text": m.text,
            "document": m.source.document,
            "document_name": m.source.name,
            "command": m.source.command.map(|id| tr(lang, id)),
            "item": m.source.item.map(|id| id.0),
            "at": m.at.map(kangal_core::platform::rfc3339),
            "count": m.count,
            "read_by_person": m.read,
        })
    });
    let list: Vec<Value> = list.collect();
    Ok(json!({"messages": list}))
}
