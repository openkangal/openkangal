// SPDX-License-Identifier: AGPL-3.0-or-later
//! The user's keyboard shortcuts as a file for another computer
//! (docs/design/shortcuts.md), as Save to File and Load from File in the window.

use super::*;
use kangal_core::i18n::{tr, Lang};
use kangal_core::shortcuts::{label, Why};

pub(super) const TOOLS: &[&str] = &["export_shortcuts", "import_shortcuts"];

pub(super) fn definitions() -> Vec<Value> {
    vec![
        tool(
            "export_shortcuts",
            "The user's own keyboard shortcuts as the text of a file, for another computer (import_shortcuts). \
             Commands with their default shortcuts are not in it.",
            none(),
        ),
        tool(
            "import_shortcuts",
            "Replaces all of the user's own keyboard shortcuts with those of a file (from export_shortcuts). \
             Tells the commands whose shortcuts change and the shortcuts of the file that are not used, with \
             the reason. preview:true only tells and changes nothing. A text that is no file of shortcuts is \
             an error and changes nothing.",
            schema(
                json!({
                    "text": {"type": "string", "description": "The text of the file"},
                    "preview": {"type": "boolean", "description": "Only tell what would change (default false)"},
                }),
                &["text"],
            ),
        ),
    ]
}

pub(super) fn call(s: &mut Workspace, name: &str, args: &Args) -> Reply {
    if name == "export_shortcuts" {
        let text = s.shortcut_bindings().to_json();
        return Reply::ok(json!({ "text": text }).to_string());
    }
    match import(s, args) {
        Ok(v) => Reply::ok(v.to_string()),
        Err(e) => Reply::error(e),
    }
}

fn import(s: &mut Workspace, args: &Args) -> Result<Value, String> {
    let (text, preview) = (string(args, "text")?, flag(args, "preview")?);
    let loading = s.read_shortcuts("", text);
    let loading = loading.ok_or("the text is no file of shortcuts; nothing was changed")?;
    let changes = loading.changes.iter().map(
        |c| json!({"command": c.command, "before": label(&c.before), "after": label(&c.after)}),
    );
    let changes: Vec<Value> = changes.collect();
    let left = loading.left.iter().map(|l| {
        let why = match l.why {
            Why::Reserved(key) => format!("reserved: {}", tr(Lang::En, key)),
            Why::Taken(by) => format!("clashes with a shortcut of '{by}'"),
            Why::Unknown => "this version does not know the command or the keys".to_owned(),
        };
        json!({"command": l.command, "shortcut": l.shortcut, "why": why})
    });
    let left: Vec<Value> = left.collect();
    if !preview {
        s.take_shortcuts(loading);
    }
    Ok(json!({"applied": !preview, "changes": changes, "not_used": left}))
}
