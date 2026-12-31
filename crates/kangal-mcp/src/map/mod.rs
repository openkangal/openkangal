// SPDX-License-Identifier: AGPL-3.0-or-later
//! The map of abilities (docs/design/ability-map.md): what the program can
//! do, by aim, for an assistant that connects and knows nothing of it. The
//! aims stand in `aims.json`, which `tools/guide.py` reads too; the commands
//! below them come from the registry and the tool library, so a new command
//! is on the map as soon as it is registered.

mod blocks;
mod book;
mod page;
mod words;

pub use blocks::blocks_for;
pub use book::{recipe, recipes, Recipe};
pub use page::{
    at_address, instructions, of_words, opened, page, row, template, titles, Opened, MOST,
};

use kangal_core::help;
use kangal_core::i18n::Lang;
use kangal_core::workbench::{command_info, commands};
use serde_json::Value;
use std::sync::OnceLock;

/// One aim: something a person wants to do.
#[derive(Debug)]
pub struct Aim {
    pub key: String,
    pub title: String,
    /// What can be done, in a few words.
    pub line: String,
    /// Other words for it, for the search.
    pub words: String,
    /// The chapter of the guide.
    pub chapter: String,
    /// With what in front it can be begun: `none`, `part`, `solid` (a part
    /// with a body), or the kind of another document.
    pub when: Vec<String>,
    pub begin: String,
    /// Which commands belong to it ([`fit`]).
    pub commands: Vec<String>,
    /// Recipes of the guide for agents, by [`Recipe::key`].
    pub recipes: Vec<String>,
    pub limits: Vec<String>,
    /// The aims next to it, by key.
    pub next: Vec<String>,
    /// The tool sets it needs beside the first one.
    pub sets: Vec<String>,
}

/// Commands that stand together: a group of the ribbon, or what of it
/// belongs to the aim.
#[derive(Debug)]
pub struct Ability {
    pub aim: usize,
    pub key: String,
    pub title: String,
    pub commands: Vec<&'static str>,
}

/// Every aim, in the order it is told.
pub fn aims() -> &'static [Aim] {
    static AIMS: OnceLock<Vec<Aim>> = OnceLock::new();
    AIMS.get_or_init(|| {
        let file: Value = serde_json::from_str(include_str!("aims.json")).unwrap_or_default();
        file["aims"]
            .as_array()
            .into_iter()
            .flatten()
            .map(read)
            .collect()
    })
}

fn read(v: &Value) -> Aim {
    let text = |key: &str| v[key].as_str().unwrap_or_default().to_owned();
    let list = |key: &str| {
        let rows = v[key].as_array().into_iter().flatten();
        rows.filter_map(|r| r.as_str().map(str::to_owned)).collect()
    };
    Aim {
        key: text("key"),
        title: text("title"),
        line: text("line"),
        words: text("words"),
        chapter: text("chapter"),
        when: list("when"),
        begin: text("begin"),
        commands: list("commands"),
        recipes: list("recipes"),
        limits: list("limits"),
        next: list("next"),
        sets: list("sets"),
    }
}

pub fn aim(key: &str) -> Option<&'static Aim> {
    aims().iter().find(|a| a.key == key)
}

/// How well a pattern of `aims.json` fits a command of the group `heading`:
/// its id fits better than a beginning of it (`sm_*`), a long beginning
/// better than a short one, and both better than the group. `None`: not.
fn fit(pattern: &str, id: &str, heading: &str) -> Option<(u8, usize)> {
    if let Some(group) = pattern.strip_prefix("group:") {
        return heading.starts_with(group).then_some((1, group.len()));
    }
    match pattern.strip_suffix('*') {
        Some(begin) => id.starts_with(begin).then_some((2, begin.len())),
        None => (pattern == id).then_some((3, 0)),
    }
}

/// The aims whose best pattern fits `id` best: one, or the map is wrong.
pub fn claims(id: &str, heading: &str) -> Vec<&'static Aim> {
    let best = |a: &Aim| a.commands.iter().filter_map(|p| fit(p, id, heading)).max();
    let top = aims().iter().filter_map(best).max();
    let of = |a: &&Aim| top.is_some() && best(a) == top;
    aims().iter().filter(of).collect()
}

/// Every ability, aim by aim; each command stands in one of them.
pub fn abilities() -> &'static [Ability] {
    static ABILITIES: OnceLock<Vec<Ability>> = OnceLock::new();
    ABILITIES.get_or_init(|| {
        let mut out: Vec<Ability> = Vec::new();
        for section in help::sections() {
            let heading = section.heading(Lang::En);
            let title = heading.split_once(" › ").map_or(&*heading, |t| t.1);
            for id in &section.ids {
                let aim = claims(id, &heading).first().map(|a| a.key.as_str());
                // The commands of plugins have names of their own.
                let aim = aim.unwrap_or("automate");
                let Some(aim) = aims().iter().position(|a| a.key == aim) else {
                    continue;
                };
                let key = slug(title);
                match out.iter_mut().find(|a| a.aim == aim && a.key == key) {
                    Some(a) => a.commands.push(id),
                    None => out.push(Ability {
                        aim,
                        key,
                        title: title.to_owned(),
                        commands: vec![id],
                    }),
                }
            }
        }
        out.sort_by_key(|a| a.aim);
        out
    })
}

/// The abilities of an aim.
fn of_aim(aim: &Aim) -> impl Iterator<Item = &'static Ability> {
    let at = aims().iter().position(|a| a.key == aim.key);
    abilities().iter().filter(move |a| Some(a.aim) == at)
}

/// The ability a command belongs to.
pub fn ability_of(id: &str) -> Option<&'static Ability> {
    command_info(id)?;
    abilities().iter().find(|a| a.commands.contains(&id))
}

/// Does the map hold every command? Those missing, for the tests.
pub fn missing() -> Vec<&'static str> {
    let all = commands().iter().map(|c| c.id);
    all.filter(|id| ability_of(id).is_none()).collect()
}

/// A heading as part of an address: `CREATE › Pads` is `create-pads`.
pub(crate) fn slug(title: &str) -> String {
    let words = title.split(|c: char| !c.is_alphanumeric());
    let words: Vec<String> = words
        .filter(|w| !w.is_empty())
        .map(str::to_lowercase)
        .collect();
    words.join("-")
}
