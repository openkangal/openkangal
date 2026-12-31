// SPDX-License-Identifier: AGPL-3.0-or-later
//! The shortcut editor's state (docs/design/shortcuts.md, "The editor"): a
//! draft of the bindings, the selected command, the keys being recorded and
//! what the last of them asked. OK applies the draft, Cancel drops it.

use super::{Assign, Clash, Loading, Shortcut, Shortcuts, Stroke};

/// One row of the shortcut list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ShortcutRow {
    pub id: &'static str,
    pub name: String,
    /// Where the command lives (the tool search's text).
    pub location: String,
    /// What it has now, as text.
    pub shortcuts: Vec<String>,
    /// The user changed it.
    pub changed: bool,
}

/// A combination waiting for the user's answer in the editor.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PendingConflict {
    pub shortcut: Shortcut,
    /// What has it, or cannot stand beside it.
    pub with: Vec<Clash>,
}

/// The editor's state.
#[derive(Clone, Debug, Default)]
pub struct ShortcutEditor {
    pub draft: Shortcuts,
    pub selected: Option<&'static str>,
    /// "Assign" was pressed: the next key press is recorded.
    pub capturing: bool,
    /// "Assign Two Keys" was pressed: two presses are recorded.
    pub two: bool,
    /// The first of the two.
    pub first: Option<Stroke>,
    pub conflict: Option<PendingConflict>,
    /// The last key refused and an i18n key saying why.
    pub refused: Option<(Shortcut, &'static str)>,
    /// What a file would change, until it is taken or left.
    pub loading: Option<Loading>,
    /// The i18n key of a line about the last file.
    pub file_note: Option<&'static str>,
}

impl ShortcutEditor {
    pub fn new(applied: &Shortcuts) -> Self {
        ShortcutEditor {
            draft: applied.clone(),
            ..Self::default()
        }
    }

    fn settle(&mut self) {
        self.capturing = false;
        self.two = false;
        self.first = None;
        self.conflict = None;
        self.refused = None;
        self.file_note = None;
    }

    pub fn select(&mut self, id: &'static str) {
        self.settle();
        self.selected = Some(id);
    }

    /// "Assign": the next key press is recorded for the selected command.
    pub fn start_capture(&mut self) {
        self.settle();
        self.capturing = self.selected.is_some();
    }

    /// "Assign Two Keys": the next two are recorded as one shortcut.
    pub fn start_capture_two(&mut self) {
        self.start_capture();
        self.two = self.capturing;
    }

    /// Esc: nothing is recorded.
    pub fn stop_capture(&mut self) {
        self.settle();
    }

    /// A key went down while capturing. Of two keys the first one only waits
    /// for the second, unless the program keeps it.
    pub fn record(&mut self, s: Stroke) {
        match self.first {
            Some(first) => {
                self.press(Shortcut::pair(first, s));
            }
            None if self.two && s.reserved().is_none() => self.first = Some(s),
            None => {
                self.press(s.into());
            }
        }
    }

    /// A whole shortcut was pressed while capturing.
    pub fn press(&mut self, s: Shortcut) -> Assign {
        let Some(id) = self.selected else {
            return Assign::Unknown;
        };
        self.settle();
        let result = self.draft.assign(id, s, true, false);
        match &result {
            Assign::Conflict(with) => {
                self.conflict = Some(PendingConflict {
                    shortcut: s,
                    with: with.clone(),
                })
            }
            Assign::Reserved(why) => self.refused = Some((s, why)),
            _ => {}
        }
        result
    }

    /// The answer to a conflict line: Reassign moves the combination.
    pub fn resolve(&mut self, reassign: bool) {
        let (Some(id), Some(c)) = (self.selected, self.conflict.take()) else {
            return;
        };
        if reassign {
            self.draft.assign(id, c.shortcut, true, true);
        }
    }

    pub fn clear_selected(&mut self) {
        self.settle();
        if let Some(id) = self.selected {
            self.draft.clear(id);
        }
    }

    pub fn reset_selected(&mut self) {
        self.settle();
        if let Some(id) = self.selected {
            self.draft.reset(id);
        }
    }

    pub fn reset_all(&mut self) {
        self.settle();
        self.draft.reset_all();
    }

    /// A file was read: what it would change is shown, or why it is none.
    pub fn load(&mut self, name: &str, text: &str) {
        self.settle();
        self.loading = Loading::read(name, text, &self.draft);
        if self.loading.is_none() {
            self.file_note = Some("sc_file_bad");
        }
    }

    /// The answer to what a file would change: `take` puts it into the draft.
    pub fn answer_loading(&mut self, take: bool) {
        if let Some(loading) = self.loading.take().filter(|_| take) {
            self.draft = loading.bindings;
        }
    }
}
