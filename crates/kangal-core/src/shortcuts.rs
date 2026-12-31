// SPDX-License-Identifier: AGPL-3.0-or-later
//! Keyboard shortcuts (docs/design/shortcuts.md): one typed model, one
//! effective table, the user's bindings and the rules of the shortcut editor.
//!
//! Defaults are the shortcut strings of `workbench::commands` (a comma
//! separates several: Redo is "Ctrl+Y, Ctrl+Shift+Z"). The user's bindings are
//! overrides stored per command with the preferences under the key
//! `shortcuts`; an override replaces the command's defaults. Front ends turn a
//! key press into a [`Stroke`] and tell the session, which knows what it runs
//! (`session_shortcut_keys.rs`).

mod editor;
mod file;
mod keys;

pub use editor::{PendingConflict, ShortcutEditor, ShortcutRow};
pub use file::{Change, Left, Loading, Why};
pub use keys::{Shortcut, Stroke, KEYS};

use crate::i18n::{tr, Lang};
use crate::workbench::{command_info, commands, tool_options};
use serde_json::{Map, Value};
use std::collections::BTreeMap;

/// The version written to the preferences.
pub const SHORTCUTS_VERSION: u64 = 1;

/// The key of the shortcuts in the preferences store.
pub const SHORTCUTS_KEY: &str = "shortcuts";

/// Seconds a first key waits for the second one.
pub const SECOND_KEY_WAIT: f64 = 1.5;

/// A list of shortcuts written "Ctrl+Y, Ctrl+Shift+Z" (the `commands` field).
pub fn parse_list(text: &str) -> Vec<Shortcut> {
    text.split(',').filter_map(Shortcut::parse).collect()
}

/// The default shortcuts of a command.
pub fn defaults(id: &str) -> Vec<Shortcut> {
    command_info(id)
        .and_then(|c| c.shortcut)
        .map(parse_list)
        .unwrap_or_default()
}

/// The shortcuts as text for menus and tooltips: "Ctrl+Y, Ctrl+Shift+Z".
pub fn label(list: &[Shortcut]) -> String {
    list.iter()
        .map(Shortcut::to_string)
        .collect::<Vec<_>>()
        .join(", ")
}

/// May the user give this command keys? The options of a tool's own window
/// (Profile's segment types) are none.
pub fn takes_shortcut(id: &str) -> bool {
    command_info(id).is_some_and(|c| !tool_options().contains(&c.id))
}

/// A shortcut in the way of another one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Clash {
    pub command: &'static str,
    pub shortcut: Shortcut,
}

/// The question whether `id` gets `s`, which the shortcuts of `with` are in
/// the way of. `name` says how a command is called.
pub fn question(
    lang: Lang,
    s: &Shortcut,
    id: &str,
    with: &[Clash],
    name: impl Fn(&str) -> String,
) -> String {
    let same = with.iter().find(|c| c.shortcut == *s);
    let (key, others) = match (same, s.second) {
        (Some(c), _) => ("sc_conflict", name(c.command)),
        (None, second) => {
            let one = |c: &Clash| format!("{} ({})", c.shortcut, name(c.command));
            let all: Vec<String> = with.iter().map(one).collect();
            let key = match second {
                None => "sc_conflict_starts",
                Some(_) => "sc_conflict_alone",
            };
            (key, all.join(", "))
        }
    };
    tr(lang, key)
        .replacen("{}", &s.to_string(), 1)
        .replacen("{}", &others, 1)
        .replacen("{}", &name(id), 1)
}

/// What assigning a shortcut did.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Assign {
    /// The command has it now.
    Done,
    /// The command had it already.
    Unchanged,
    /// Others have it, or keys that cannot stand beside it (a key that starts
    /// others is no shortcut alone); nothing changed (assign again with
    /// `reassign`).
    Conflict(Vec<Clash>),
    /// The program keeps the combination (an i18n key says why).
    Reserved(&'static str),
    /// No such command.
    Unknown,
}

/// The user's bindings: overrides of the defaults, per command.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Shortcuts {
    /// Command id to its shortcuts (empty: none). Only commands that differ
    /// from the defaults; ids this version does not know are kept.
    overrides: BTreeMap<String, Vec<Shortcut>>,
    /// Entries this version cannot read (a newer file) and other fields, kept
    /// and written back.
    extra: Map<String, Value>,
    kept: Map<String, Value>,
}

impl Shortcuts {
    /// What a command has now.
    pub fn of(&self, id: &str) -> Vec<Shortcut> {
        self.overrides
            .get(id)
            .cloned()
            .unwrap_or_else(|| defaults(id))
    }

    /// Whether the user changed this command.
    pub fn is_changed(&self, id: &str) -> bool {
        self.overrides.contains_key(id)
    }

    /// Whether the user changed anything this version knows.
    pub fn any_changed(&self) -> bool {
        self.overrides.keys().any(|id| command_info(id).is_some())
    }

    /// The command that has `s`, if any.
    pub fn command_for(&self, s: &Shortcut) -> Option<&'static str> {
        commands()
            .iter()
            .map(|c| c.id)
            .find(|id| self.of(id).contains(s))
    }

    fn set(&mut self, id: &str, list: Vec<Shortcut>) {
        if list == defaults(id) {
            self.overrides.remove(id);
        } else {
            self.overrides.insert(id.to_owned(), list);
        }
        self.kept.remove(id);
    }

    /// The second keys that may follow `first`, with their commands.
    pub fn following(&self, first: &Stroke) -> Vec<(Stroke, &'static str)> {
        let mut out = Vec::new();
        for c in commands() {
            let of = self.of(c.id).into_iter().filter(|s| s.first == *first);
            out.extend(of.filter_map(|s| Some((s.second?, c.id))));
        }
        out
    }

    /// The shortcuts in the way of `s`.
    fn in_the_way(&self, s: &Shortcut) -> Vec<Clash> {
        let of = |id: &'static str| {
            let list = self.of(id).into_iter().filter(|x| x.clashes(s));
            list.map(move |shortcut| Clash {
                command: id,
                shortcut,
            })
        };
        commands().iter().flat_map(|c| of(c.id)).collect()
    }

    /// Gives `id` the shortcut `s`: with `add` besides what it has, else
    /// instead. What is in its way is only taken away when `reassign`;
    /// otherwise [`Assign::Conflict`].
    pub fn assign(&mut self, id: &str, s: Shortcut, add: bool, reassign: bool) -> Assign {
        let Some(info) = command_info(id).filter(|c| takes_shortcut(c.id)) else {
            return Assign::Unknown;
        };
        if let Some(why) = s.reserved() {
            return Assign::Reserved(why);
        }
        let mut list = if add { self.of(id) } else { Vec::new() };
        if list.contains(&s) {
            return Assign::Unchanged;
        }
        let mut with = self.in_the_way(&s);
        // What is replaced anyway is in nobody's way.
        with.retain(|c| add || c.command != info.id);
        if !with.is_empty() && !reassign {
            return Assign::Conflict(with);
        }
        list.retain(|x| !x.clashes(&s));
        for c in with.iter().filter(|c| c.command != info.id) {
            let mut other = self.of(c.command);
            other.retain(|x| !x.clashes(&s));
            self.set(c.command, other);
        }
        list.push(s);
        if self.of(id) == list {
            return Assign::Unchanged;
        }
        self.set(id, list);
        Assign::Done
    }

    /// Removes every shortcut of `id`.
    pub fn clear(&mut self, id: &str) {
        if command_info(id).is_some() {
            self.set(id, Vec::new());
        }
    }

    /// Puts `id` back to its defaults. A default another command took in the
    /// meantime is not taken back from it: the command keeps the others.
    pub fn reset(&mut self, id: &str) {
        let mut list = defaults(id);
        list.retain(|s| self.in_the_way(s).iter().all(|c| c.command == id));
        if list == defaults(id) {
            self.overrides.remove(id);
        } else {
            self.overrides.insert(id.to_owned(), list);
        }
    }

    /// Every command back to its defaults (entries of newer versions stay).
    pub fn reset_all(&mut self) {
        self.overrides.retain(|id, _| command_info(id).is_none());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lists_and_labels() {
        let sc = |text: &str| Shortcut::parse(text).unwrap();
        let l = parse_list("Ctrl+Y, Ctrl+Shift+Z, S R");
        assert_eq!(l, vec![sc("Ctrl+Y"), sc("Ctrl+Shift+Z"), sc("S R")]);
        assert_eq!(label(&l), "Ctrl+Y, Ctrl+Shift+Z, S R");
        assert_eq!(label(&[]), "");
    }
}
