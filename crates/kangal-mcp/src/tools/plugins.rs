// SPDX-License-Identifier: AGPL-3.0-or-later
//! `plugins`: what Tools > Plugins... lists (docs/design/plugins.md). A
//! person turns a plugin on, for that grants it what it asks for, and
//! removes one; its commands run with run_command like any other.

use super::*;
use kangal_plugin::{Loaded, Manifest};

pub(super) const TOOL: &str = "plugins";

pub(super) fn definition() -> Value {
    tool(
        TOOL,
        "The plugins in the user's plugin folder: name, version, whether each is on, what it may do \
         ('may': change_document, save_files, run_program: a generator, which starts a program of its own), its commands, blocks and material libraries, and what is wrong with one \
         that cannot be used. A command of a plugin that is on runs with run_command and its id, then \
         set_field and ok, as any command. Turning a plugin on or off and removing it is left to the person \
         (Tools > Plugins...). read_materials with the id of a plugin that is on adds its material \
         libraries to those the user can choose from.",
        schema(
            json!({"read_materials": {"type": "string", "description": "The id of a plugin that is on"}}),
            &[],
        ),
    )
}

fn described(m: &Manifest) -> Value {
    let commands = m.commands.iter().map(|c| {
        json!({"command": m.command_id(&c.id), "name": c.name, "help": c.help, "steps": c.steps})
    });
    let blocks = m.blocks.iter();
    let blocks = blocks.map(|b| json!({"title": b.title, "summary": b.summary}));
    json!({
        "id": m.id,
        "name": m.name,
        "version": m.version,
        "about": m.about,
        "author": m.author,
        "on": kangal_plugin::is_on(&m.id),
        "wants_more_than_agreed": kangal_plugin::wants_again(&m.id),
        "may": m.may.iter().map(|may| may.key()).collect::<Vec<_>>(),
        "commands": commands.collect::<Vec<_>>(),
        "blocks": blocks.collect::<Vec<_>>(),
        "materials": m.materials,
    })
}

fn one(p: &Loaded) -> Value {
    let mut out = p.manifest.as_ref().map_or_else(|| json!({}), described);
    out["folder"] = json!(p.folder);
    out["problem"] = json!(p.problem);
    out
}

fn materials(s: &mut Session, id: &str) -> Result<String, String> {
    let of = |p: &&Loaded| p.manifest.as_ref().is_some_and(|m| m.id == id);
    let found = kangal_plugin::all().iter().find(of);
    let found = found.ok_or_else(|| format!("there is no plugin '{id}'"))?;
    if !kangal_plugin::is_on(id) {
        return Err(format!(
            "'{id}' is off: the person at the window turns it on in Tools > Plugins..."
        ));
    }
    kangal_plugin::read_materials(s, found)
}

pub(super) fn call(s: &mut Workspace, args: &Args) -> Reply {
    let done =
        opt_string(args, "read_materials").and_then(|id| id.map(|id| materials(s, id)).transpose());
    match done {
        Ok(note) => {
            let plugins: Vec<Value> = kangal_plugin::all().iter().map(one).collect();
            Reply::ok(json!({"plugins": plugins, "note": note}).to_string())
        }
        Err(why) => Reply::error(why),
    }
}
