// SPDX-License-Identifier: AGPL-3.0-or-later
//! The session's side of keyboard shortcuts (docs/design/shortcuts.md): the
//! effective table, the user's bindings and the editor's draft. Front ends
//! (the window, MCP) only call these; the rules are in `shortcuts.rs`.

use crate::command::FileRequest;
use crate::session::Session;
use crate::shortcuts::{self, Assign, Loading, Shortcut, ShortcutEditor, ShortcutRow, Shortcuts};
use crate::workbench::{command_info, commands};

/// The name a file with shortcuts is asked for under (`FileRequest::Text`).
pub(crate) const FILE_ROW: &str = "sc_file";
/// The proposed name of such a file.
const FILE_NAME: &str = "keyboard-shortcuts";

impl Session {
    // ---- the effective table -------------------------------------------------------

    /// Every command that has a shortcut now (the defaults of `commands`
    /// changed by the user's bindings), in table order.
    pub fn shortcuts(&self) -> Vec<(&'static str, Vec<Shortcut>)> {
        commands()
            .iter()
            .map(|c| (c.id, self.shortcut_bindings.of(c.id)))
            .filter(|(_, list)| !list.is_empty())
            .collect()
    }

    /// The command a key combination runs, if any.
    pub fn shortcut_command(&self, s: &Shortcut) -> Option<&'static str> {
        self.shortcut_bindings.command_for(s)
    }

    /// The shortcuts of `id` as menus and tooltips show them ("Ctrl+Y,
    /// Ctrl+Shift+Z"); `None` when it has none.
    pub fn shortcut_label(&self, id: &str) -> Option<String> {
        let list = self.shortcut_bindings.of(id);
        (!list.is_empty()).then(|| shortcuts::label(&list))
    }

    /// The user's bindings, as applied.
    pub fn shortcut_bindings(&self) -> &Shortcuts {
        &self.shortcut_bindings
    }

    /// Takes the bindings loaded from the preferences at start.
    pub fn set_shortcuts(&mut self, bindings: Shortcuts) {
        self.shortcut_bindings = bindings;
        self.shortcuts_changed = false;
    }

    /// The bindings to store, once, after they changed.
    pub fn take_shortcuts_change(&mut self) -> Option<Shortcuts> {
        std::mem::take(&mut self.shortcuts_changed).then(|| self.shortcut_bindings.clone())
    }

    // ---- changing the applied bindings directly (agents) -----------------------------

    /// Gives `id` the shortcut `s` (besides its others with `add`, else
    /// instead). Another command's combination is only taken with `reassign`.
    pub fn set_shortcut(&mut self, id: &str, s: Shortcut, add: bool, reassign: bool) -> Assign {
        let result = self.shortcut_bindings.assign(id, s, add, reassign);
        if result == Assign::Done {
            self.shortcuts_changed = true;
        }
        result
    }

    /// Removes every shortcut of `id`.
    pub fn clear_shortcut(&mut self, id: &str) {
        self.shortcut_bindings.clear(id);
        self.shortcuts_changed = true;
    }

    /// Puts `id` back to its default shortcuts.
    pub fn reset_shortcut(&mut self, id: &str) {
        self.shortcut_bindings.reset(id);
        self.shortcuts_changed = true;
    }

    /// Puts every command back to its default shortcuts.
    pub fn reset_all_shortcuts(&mut self) {
        self.shortcut_bindings.reset_all();
        self.shortcuts_changed = true;
    }

    // ---- files -----------------------------------------------------------------------

    /// What the text of a file would change, without changing it; `None` when
    /// it is no file of shortcuts.
    pub fn read_shortcuts(&self, name: &str, text: &str) -> Option<Loading> {
        Loading::read(name, text, &self.shortcut_bindings)
    }

    /// The bindings of a file take the place of the user's own.
    pub fn take_shortcuts(&mut self, loading: Loading) {
        self.shortcut_bindings = loading.bindings;
        self.shortcuts_changed = true;
    }

    /// The editor's "Save to File...": the draft as it stands.
    pub fn save_shortcuts_file(&mut self) {
        if let Some(e) = &self.shortcut_editor {
            self.cx.file_request = Some(FileRequest::Export {
                name: FILE_NAME.to_owned(),
                extension: "json",
                bytes: e.draft.to_json().into_bytes(),
            });
        }
    }

    /// The editor's "Load from File...": the file comes to
    /// [`Session::text_file`].
    pub fn load_shortcuts_file(&mut self) {
        self.cx.file_request = Some(FileRequest::Text {
            field: FILE_ROW,
            extensions: &["json"],
        });
    }

    /// That file: the editor shows what it would change.
    pub(crate) fn shortcuts_file(&mut self, location: &str, text: &str) {
        let name = location.rsplit(['/', '\\']).next().unwrap_or(location);
        if self.shortcut_editor.is_none() {
            self.open_shortcut_editor();
        }
        if let Some(e) = self.shortcut_editor.as_mut() {
            e.load(name, text);
        }
    }

    // ---- from a command's own menu ---------------------------------------------------

    /// "Assign Shortcut...": the editor on command `id`, waiting for its keys.
    pub fn assign_shortcut(&mut self, id: &str) {
        let Some(info) = command_info(id).filter(|c| shortcuts::takes_shortcut(c.id)) else {
            return;
        };
        if self.shortcut_editor.is_none() {
            self.open_shortcut_editor();
        }
        if let Some(e) = self.shortcut_editor.as_mut() {
            e.answer_loading(false);
            e.select(info.id);
            e.start_capture();
        }
    }

    /// "Remove Shortcut": at once, or in the draft while the editor is open.
    pub fn remove_shortcut(&mut self, id: &str) {
        match self.shortcut_editor.as_mut() {
            Some(e) => e.draft.clear(id),
            None => self.clear_shortcut(id),
        }
    }

    /// The question of the editor's conflict line.
    pub fn shortcut_question(&self) -> Option<String> {
        let e = self.shortcut_editor.as_ref()?;
        let (c, id) = (e.conflict.as_ref()?, e.selected?);
        let name = |id: &str| self.command_name(id).trim_end_matches("...").to_owned();
        Some(shortcuts::question(
            self.lang,
            &c.shortcut,
            id,
            &c.with,
            name,
        ))
    }

    // ---- the editor ------------------------------------------------------------------

    /// Opens the shortcut editor on a draft of the bindings (command
    /// `shortcuts`).
    pub fn open_shortcut_editor(&mut self) {
        self.shortcut_editor = Some(ShortcutEditor::new(&self.shortcut_bindings));
    }

    /// Whether the About window is open (command `about`).
    pub fn about_open(&self) -> bool {
        self.about_open
    }

    /// The page the last `open_guide` or `report_problem` asked to open in the
    /// browser, once.
    pub fn take_open_url(&mut self) -> Option<String> {
        self.open_url.take()
    }

    /// Closes the About window.
    pub fn close_about(&mut self) {
        self.about_open = false;
    }

    pub fn shortcut_editor(&self) -> Option<&ShortcutEditor> {
        self.shortcut_editor.as_ref()
    }

    pub fn shortcut_editor_mut(&mut self) -> Option<&mut ShortcutEditor> {
        self.shortcut_editor.as_mut()
    }

    /// True while the editor waits for a key combination (the front end then
    /// runs no command shortcut).
    pub fn shortcut_capturing(&self) -> bool {
        self.shortcut_editor.as_ref().is_some_and(|e| e.capturing)
    }

    /// OK: the draft becomes the bindings and is stored.
    pub fn shortcut_editor_ok(&mut self) {
        if let Some(e) = self.shortcut_editor.take() {
            if e.draft != self.shortcut_bindings {
                self.shortcut_bindings = e.draft;
                self.shortcuts_changed = true;
            }
        }
    }

    /// Cancel: the draft is dropped.
    pub fn shortcut_editor_cancel(&mut self) {
        self.shortcut_editor = None;
    }

    /// The rows of the editor's list for `query` (every word must be in the
    /// name or the location), with what the draft gives each command.
    pub fn shortcut_rows(&self, query: &str) -> Vec<ShortcutRow> {
        let Some(editor) = &self.shortcut_editor else {
            return Vec::new();
        };
        let words: Vec<String> = query.split_whitespace().map(str::to_lowercase).collect();
        let mut rows = Vec::new();
        for c in commands() {
            if !shortcuts::takes_shortcut(c.id) {
                continue;
            }
            let name = self.command_name(c.id).to_owned();
            let location = crate::tool_search::location(self, c.id);
            let hay = format!("{name} {location}").to_lowercase();
            if !words.iter().all(|w| hay.contains(w.as_str())) {
                continue;
            }
            rows.push(ShortcutRow {
                id: c.id,
                name,
                location,
                shortcuts: editor
                    .draft
                    .of(c.id)
                    .iter()
                    .map(|s| s.to_string())
                    .collect(),
                changed: editor.draft.is_changed(c.id),
            });
        }
        rows
    }
}
