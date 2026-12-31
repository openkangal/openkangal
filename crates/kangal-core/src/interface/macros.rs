// SPDX-License-Identifier: AGPL-3.0-or-later
//! The user's macros: steps recorded while working, under a name, each in a
//! slot that is a command of its own (docs/design/interface-customize.md,
//! "Macros"). As a command a macro can have a button on any toolbar, a
//! shortcut and a row in the command list like any other tool. The steps and
//! their replay are the journal's (docs/design/journal.md).

use super::Interface;
use crate::i18n::tr;
use crate::journal::{Journal, Start, Step};
use crate::registry::registry;
use crate::session::Session;
use serde_json::{json, Value};

/// The commands of the slots, slot 1 first.
pub const SLOTS: [&str; 10] = [
    "user_macro_1",
    "user_macro_2",
    "user_macro_3",
    "user_macro_4",
    "user_macro_5",
    "user_macro_6",
    "user_macro_7",
    "user_macro_8",
    "user_macro_9",
    "user_macro_10",
];

/// The longest name, in characters.
const MAX_NAME: usize = 40;

/// The slot (from 0) command `id` runs.
pub fn slot_of(id: &str) -> Option<usize> {
    SLOTS.iter().position(|s| *s == id)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Macro {
    /// Index into [`SLOTS`].
    pub slot: usize,
    pub name: String,
    /// Its text (docs/design/macros.md), or steps in the journal's text form.
    pub text: String,
}

impl Macro {
    /// How many steps it has (notes not counted).
    pub fn steps(&self) -> usize {
        if !is_journal(&self.text) {
            let hooks = registry().macros();
            return hooks.map_or(0, |h| (h.check)(&self.text).unwrap_or(0));
        }
        Journal::parse(&self.text).map_or(0, |j| {
            let real = |s: &&Step| !matches!(s, Step::Note { .. });
            j.steps.iter().filter(real).count()
        })
    }

    pub(crate) fn to_value(&self) -> Value {
        json!({"slot": self.slot + 1, "name": self.name, "steps": self.text})
    }

    pub(crate) fn from_value(value: &Value) -> Option<Macro> {
        let slot = value.get("slot").and_then(Value::as_u64)?;
        let slot = usize::try_from(slot).ok()?.checked_sub(1)?;
        let text = |key: &str| value.get(key).and_then(Value::as_str);
        Some(Macro {
            slot: Some(slot).filter(|s| *s < SLOTS.len())?,
            name: clean(text("name")?)?,
            text: text("steps")?.to_owned(),
        })
    }
}

/// Is `text` a list of journal steps rather than the text of a macro?
fn is_journal(text: &str) -> bool {
    crate::format::without_bom(text)
        .trim_start()
        .starts_with('{')
}

/// Where a recording began.
#[derive(Clone, Debug)]
pub struct Started {
    /// The document (`Session::serial`).
    pub(crate) document: u64,
    /// How many steps its journal had.
    pub(crate) steps: usize,
    /// The id its next feature had.
    pub(crate) next_id: u64,
    pub(crate) start: Start,
}

/// What a recording took down.
#[derive(Clone, Debug)]
pub struct Recorded {
    pub name: String,
    pub steps: Vec<Step>,
    /// Features from this id on were made by the steps.
    pub next_id: u64,
    /// The names and settings it was recorded with.
    pub start: Start,
}

fn clean(name: &str) -> Option<String> {
    let name: String = name.trim().chars().take(MAX_NAME).collect();
    (!name.is_empty()).then_some(name)
}

impl Interface {
    /// The macros, in the order of their slots.
    pub fn macros(&self) -> &[Macro] {
        &self.macros
    }

    /// The macro command `id` runs.
    pub fn macro_of(&self, id: &str) -> Option<&Macro> {
        let slot = slot_of(id)?;
        self.macros.iter().find(|m| m.slot == slot)
    }

    /// Keeps `text`, the text of a macro or a journal, as a macro named
    /// `name` in the first free slot. Its command, or `None` when every slot
    /// is taken or `text` is neither.
    pub fn add_macro(&mut self, name: &str, text: &str) -> Option<&'static str> {
        if is_journal(text) {
            Journal::parse(text).ok()?;
        } else {
            (registry().macros()?.check)(text).ok()?;
        }
        let slot = (0..SLOTS.len()).find(|s| self.macros.iter().all(|m| m.slot != *s))?;
        self.macros.push(Macro {
            slot,
            name: clean(name)?,
            text: text.to_owned(),
        });
        self.macros.sort_by_key(|m| m.slot);
        self.changed = true;
        Some(SLOTS[slot])
    }

    pub fn rename_macro(&mut self, id: &str, name: &str) -> bool {
        let (Some(slot), Some(name)) = (slot_of(id), clean(name)) else {
            return false;
        };
        let Some(m) = self.macros.iter_mut().find(|m| m.slot == slot) else {
            return false;
        };
        m.name = name;
        self.changed = true;
        true
    }

    /// Gives the macro command `id` runs another text, also one that does not
    /// compile yet: running it says what is wrong.
    pub fn set_macro_text(&mut self, id: &str, text: &str) -> bool {
        let slot = slot_of(id);
        let Some(m) = self.macros.iter_mut().find(|m| Some(m.slot) == slot) else {
            return false;
        };
        self.changed |= m.text != text;
        m.text = text.to_owned();
        true
    }

    /// The macro that waits to be run with the values it asks for, once.
    pub fn take_macro_call(&mut self) -> Option<&'static str> {
        self.macro_call.take()
    }

    /// Asks for the macro window, showing the macro `id` runs.
    pub fn open_macro_window(&mut self, id: Option<&'static str>) {
        self.macro_window = Some(id);
    }

    /// Whether the macro window was asked for, once, and on which macro.
    pub fn take_macro_window(&mut self) -> Option<Option<&'static str>> {
        self.macro_window.take()
    }

    /// Whether the plugin window was asked for, once.
    pub fn take_plugin_window(&mut self) -> bool {
        std::mem::take(&mut self.plugin_window)
    }

    /// Deletes the macro command `id` runs; its buttons and shortcut stay for
    /// the next one in that slot, greyed out until then.
    pub fn delete_macro(&mut self, id: &str) -> bool {
        let before = self.macros.len();
        let slot = slot_of(id);
        self.macros.retain(|m| Some(m.slot) != slot);
        let done = self.macros.len() < before;
        self.changed |= done;
        done
    }
}

impl Session {
    /// Is a macro being recorded?
    pub fn recording_macro(&self) -> bool {
        self.interface.recording.is_some()
    }

    /// Begins recording the steps of this document, or ends it and keeps
    /// them as a macro (its page opens, to name it). Work in another document
    /// is not part of a macro: ending there keeps nothing and says so.
    pub(crate) fn toggle_recording(&mut self) {
        let lang = self.lang;
        let Some(started) = self.interface.recording.take() else {
            self.interface.recording = Some(Started {
                document: self.serial(),
                steps: self.journal().steps.len(),
                start: Start::of(self),
                next_id: self.cx.doc.state.next_id,
            });
            self.status_text = Some(tr(lang, "macro_recording").to_owned());
            return;
        };
        let journal = self.journal();
        let steps = journal.steps.get(started.steps..);
        let steps = steps.unwrap_or_default().to_vec();
        let empty = steps.iter().all(|s| matches!(s, Step::Note { .. }));
        let note = if started.document != self.serial() {
            "macro_other_document"
        } else if empty {
            "macro_empty"
        } else {
            let name = tr(lang, "macro_new_name");
            let name = name.replace("{}", &(self.interface.macros.len() + 1).to_string());
            let recorded = Recorded {
                name: name.clone(),
                steps,
                next_id: started.next_id,
                start: started.start,
            };
            let text = match registry().macros() {
                Some(hooks) => (hooks.write)(self, &recorded),
                None => {
                    let start = Some(recorded.start);
                    let steps = recorded.steps;
                    Journal { start, steps }.text()
                }
            };
            match self.interface.add_macro(&name, &text) {
                Some(_) => {
                    self.interface.window = Some(super::rows::Page::Macros);
                    "macro_kept"
                }
                None => "macro_full",
            }
        };
        self.status_text = Some(tr(lang, note).to_owned());
    }

    /// The steps command `id` runs, when it is a filled macro slot and no
    /// macro is running already.
    pub(crate) fn macro_to_run(&self, id: &str) -> Option<String> {
        let free = !self.interface.macro_runs && self.enabled(id);
        let found = self.interface.macro_of(id).filter(|_| free);
        found.map(|m| m.text.clone())
    }
}
