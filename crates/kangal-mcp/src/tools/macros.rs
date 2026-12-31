// SPDX-License-Identifier: AGPL-3.0-or-later
//! `macros`: the texts of the user's macros and of those kept in the part
//! (docs/design/macros.md). `run_macro` runs them, `customize_layout` adds,
//! names and deletes the user's own.

use super::*;
use kangal_core::interface::macros::{Macro, SLOTS};

pub(super) const TOOL: &str = "macros";
const ACTIONS: &[&str] = &["set_text", "keep_in_part", "take_out", "copy_to_mine"];

pub(super) fn definition() -> Value {
    tool(
        TOOL,
        "The macros: 'macros' are the user's own (commands user_macro_1 ...), 'in_part' those kept in the \
         open part. Without an action: all of them with what is wrong with their text, and with macro or kept \
         the text of that one. set_text gives macro another text and answers with the one it had \
         ('text_before'); a text with a mistake is kept and the mistake told. keep_in_part keeps macro, or text \
         under title, in the part, in the place of one of that name; take_out removes kept from it; both \
         are one undo step. copy_to_mine makes kept one of the user's own. A macro that came with a part may be \
         anybody's: until the person at the window has agreed to its text ('agreed'), run_macro and \
         copy_to_mine refuse it. A new macro of the user, its name and its removal: customize_layout. The language is \
         described in docs/guide/macros.md.",
        schema(
            json!({
                "action": {"type": "string", "enum": ACTIONS},
                "macro": {"type": "string", "description": "A macro of the user: its name or its command"},
                "kept": {"type": "string", "description": "A macro kept in the part, by its name"},
                "title": {"type": "string", "description": "keep_in_part with text: the name it gets"},
                "text": {"type": "string", "description": "set_text, keep_in_part: the text of the macro"},
            }),
            &[],
        ),
    )
}

/// The macro of the user meant by its command or its name.
pub(super) fn own<'a>(s: &'a Session, id: &str) -> Result<&'a Macro, String> {
    let macros = s.interface().macros();
    let found = macros.iter().find(|m| SLOTS[m.slot] == id || m.name == id);
    found.ok_or_else(|| {
        let names: Vec<&str> = macros.iter().map(|m| m.name.as_str()).collect();
        format!("there is no macro '{id}'; there are: {}", names.join(", "))
    })
}

/// The name and text of the macro `name` kept in the part.
fn kept(s: &Session, name: &str) -> Result<(String, String), String> {
    let found = s.kept_macro(name);
    found
        .map(|m| (m.name.clone(), m.text.clone()))
        .ok_or_else(|| {
            let macros = s.cx.doc.state.macros.iter();
            let names: Vec<&str> = macros.map(|m| m.name.as_str()).collect();
            format!(
                "the document keeps no macro '{name}'; it keeps: {}",
                names.join(", ")
            )
        })
}

/// [`kept`], once the person at the window has agreed to it.
pub(super) fn agreed(s: &Session, name: &str) -> Result<(String, String), String> {
    let (name, text) = kept(s, name)?;
    if s.interface().trusts_macro(&text) {
        return Ok((name, text));
    }
    Err(format!(
        "'{name}' came with the part and nobody has agreed to it: the person at the window reads it in \
         Tools > Macros... and agrees there. Its text:\n{text}"
    ))
}

/// What is wrong with `text`; steps in the journal's form are not looked at.
fn problem(text: &str) -> Option<String> {
    if text.trim_start().starts_with('{') {
        return None;
    }
    kangal_macro::check(text).err().map(|e| e.to_string())
}

fn list(s: &Session) -> Value {
    let macros = s.interface().macros().iter().map(|m| {
        json!({
            "command": SLOTS[m.slot],
            "title": m.name,
            "steps": m.steps(),
            "problem": problem(&m.text),
        })
    });
    let in_part = s.cx.doc.state.macros.iter().map(|m| {
        json!({
            "title": m.name,
            "agreed": s.interface().trusts_macro(&m.text),
            "problem": problem(&m.text),
        })
    });
    json!({
        "macros": macros.collect::<Vec<_>>(),
        "in_part": in_part.collect::<Vec<_>>(),
    })
}

fn keep(s: &mut Workspace, name: &str, text: Option<&str>) -> Result<(), String> {
    let done = s.keep_macro(name, text);
    done.map_err(|key| tr(s.lang, key).to_owned())
}

/// The name and text that keep_in_part keeps.
fn to_keep(s: &Session, args: &Args) -> Result<(String, String), String> {
    match (opt_string(args, "macro")?, opt_string(args, "text")?) {
        (Some(id), None) => own(s, id).map(|m| (m.name.clone(), m.text.clone())),
        (None, Some(text)) => Ok((string(args, "title")?.to_owned(), text.to_owned())),
        _ => Err("give either 'macro', or 'title' and 'text'".into()),
    }
}

fn answer(s: &mut Workspace, args: &Args) -> Result<Value, String> {
    let mut more = Map::new();
    match opt_string(args, "action")? {
        None => {
            let text = match (opt_string(args, "macro")?, opt_string(args, "kept")?) {
                (Some(id), _) => Some(own(s, id)?.text.clone()),
                (None, Some(name)) => Some(kept(s, name)?.1),
                (None, None) => None,
            };
            more.extend(text.map(|t| ("text".to_owned(), json!(t))));
        }
        Some("set_text") => {
            let text = string(args, "text")?;
            let m = own(s, string(args, "macro")?)?;
            let (id, before) = (SLOTS[m.slot], m.text.clone());
            s.interface_mut().set_macro_text(id, text);
            more.insert("text_before".into(), json!(before));
        }
        Some("keep_in_part") => {
            let (name, text) = to_keep(s, args)?;
            keep(s, &name, Some(&text))?;
        }
        Some("take_out") => {
            let (name, _) = kept(s, string(args, "kept")?)?;
            keep(s, &name, None)?;
        }
        Some("copy_to_mine") => {
            let (name, text) = agreed(s, string(args, "kept")?)?;
            let made = s.interface_mut().add_macro(&name, &text);
            let made = made.ok_or("every place for a macro is taken, or its text has a mistake")?;
            more.insert("added".into(), json!(made));
        }
        Some(other) => return Err(format!("there is no action '{other}'")),
    }
    let mut out = list(s);
    if let Some(out) = out.as_object_mut() {
        out.extend(more);
    }
    Ok(out)
}

pub(super) fn call(s: &mut Workspace, args: &Args) -> Reply {
    match answer(s, args) {
        Ok(v) => Reply::ok(v.to_string()),
        Err(why) => Reply::error(why),
    }
}
