// SPDX-License-Identifier: AGPL-3.0-or-later
//! The settings window of a tool and its mode family
//! (docs/design/tool-settings.md).

use super::{Session, MODE_ROW};
use crate::command::{Field, FieldValue, ToolSettings};
use crate::journal::Step;
use crate::workbench::{mode_family, tool_options};

/// The mode row of command `id`, if it is a member of a mode family: the
/// family's members as options, `id` selected.
pub(super) fn mode_row(id: &str) -> Option<Field> {
    let family = mode_family(id)?;
    let selected = family.commands.iter().position(|c| *c == id)?;
    Some(Field {
        key: MODE_ROW,
        value: FieldValue::Choice {
            options: family.commands,
            selected,
        },
    })
}

impl Session {
    /// The settings window of the running tool, or `None` when it has none
    /// (no command, a command with a dialog, a tool without settings). A member
    /// of a mode family (`workbench::mode_families`) gets the family as its
    /// first row, [`MODE_ROW`]; then come the command's own rows
    /// (`Command::settings`). Front ends draw it as one small generic window;
    /// a change is `set_field` and never ends the tool.
    pub fn tool_settings(&self) -> Option<ToolSettings> {
        let cmd = self.active.as_ref()?;
        if cmd.request().dialog {
            return None;
        }
        let mut settings = cmd.settings();
        settings.rows.splice(0..0, mode_row(cmd.id()));
        (!settings.is_empty()).then_some(settings)
    }

    /// The row of the settings window that has option `id` (a
    /// `workbench::tool_options` command): its key, options, the index of `id`
    /// and the index selected now.
    pub(super) fn option_row(
        &self,
        id: &str,
    ) -> Option<(&'static str, &'static [&'static str], usize, usize)> {
        if !tool_options().contains(&id) {
            return None;
        }
        let settings = self.tool_settings()?;
        settings
            .rows
            .iter()
            .chain(&settings.more)
            .find_map(|f| match f.value {
                FieldValue::Choice { options, selected } => options
                    .iter()
                    .position(|o| *o == id)
                    .map(|i| (f.key, options, i, selected)),
                _ => None,
            })
    }

    /// A row of the settings window changed. The mode row switches to the
    /// chosen member of the family: the tool goes on as that member (sticky
    /// if it was), and the family's button shows it from now on.
    pub(super) fn set_setting(&mut self, key: &str, value: FieldValue) {
        if key == MODE_ROW {
            if let FieldValue::Choice { options, selected } = value {
                if let Some(id) = options.get(selected) {
                    self.switch_mode(id);
                }
            }
            return;
        }
        if let Some(cmd) = self.active.as_mut() {
            if cmd.set_setting(key, value) {
                cmd.remember(&mut self.cx.memory);
                self.error = None;
            }
        }
        self.refresh();
    }

    /// Switches the running tool to `id`, another member of its mode family,
    /// keeping it running (and sticky). Returns false if `id` is not a mode of
    /// the running tool.
    pub fn switch_mode(&mut self, id: &str) -> bool {
        let rec = self.rec(|_| {
            Some(Step::SwitchMode {
                command: id.to_owned(),
            })
        });
        let done = self.switch_mode_inner(id);
        if !done {
            rec.discard();
        }
        done
    }

    fn switch_mode_inner(&mut self, id: &str) -> bool {
        let Some(current) = self.active_id() else {
            return false;
        };
        let Some(family) = mode_family(current) else {
            return false;
        };
        let Some(&id) = family.commands.iter().find(|c| **c == id) else {
            return false;
        };
        if id == current {
            return true;
        }
        let sticky = self.sticky.is_some();
        // A dialog keeps what its boxes hold: the new mode takes the items
        // over (Measure Item's element becomes Measure Between's first).
        let carried = match &self.active {
            Some(cmd) if cmd.request().dialog => cmd.held(),
            _ => Vec::new(),
        };
        // A drawing tool keeps the first point already clicked where it
        // stands for the same thing in the new mode.
        let first = self.active.as_ref().and_then(|c| c.first_point());
        // Values typed into the value bar stay typed where the new mode has
        // the same field: locked, not placing a point yet.
        let typed: Vec<(&'static str, FieldValue)> = self
            .active
            .as_ref()
            .map(|c| c.live_fields())
            .unwrap_or_default()
            .into_iter()
            .filter(|f| f.locked)
            .map(|f| (f.key, f.value))
            .collect();
        self.cancel();
        if !self.run(id) {
            return false;
        }
        if let (Some(first), Some(cmd)) = (first, self.active.as_mut()) {
            if cmd.adopt_first(first) {
                self.refresh();
            }
        }
        if let Some(mut cmd) = self.active.take() {
            let keys: Vec<&str> = cmd.live_fields().iter().map(|f| f.key).collect();
            self.cx.live_hold = true;
            for (key, value) in typed.into_iter().filter(|t| keys.contains(&t.0)) {
                cmd.set_live(&mut self.cx, key, Some(value));
            }
            self.cx.live_hold = false;
            self.active = Some(cmd);
        }
        if !carried.is_empty() {
            if let Some(mut cmd) = self.active.take() {
                cmd.adopt(&mut self.cx, carried);
                self.active = Some(cmd);
                self.refresh();
            }
        }
        if sticky && self.active_id() == Some(id) {
            self.sticky = Some(id);
        }
        true
    }

    /// The cycle key ([`crate::workbench::MODE_CYCLE_KEY`]): the first row of
    /// the settings window, if it is a choice, moves to its next option (a
    /// mode family's next member, Profile's next segment type). Returns
    /// whether something changed.
    pub fn cycle_mode(&mut self) -> bool {
        let rec = self.rec(|_| Some(Step::CycleMode));
        let done = self.cycle_mode_inner();
        if !done {
            rec.discard();
        }
        done
    }

    fn cycle_mode_inner(&mut self) -> bool {
        // A dialog tool (Measure) has the mode row first, a drawing tool the
        // first row of its settings window.
        let first = match self.dialog() {
            Some(rows) => rows.first().copied().filter(|f| f.key == MODE_ROW),
            None => self.tool_settings().and_then(|s| s.rows.first().copied()),
        };
        let Some(first) = first else {
            return false;
        };
        let FieldValue::Choice { options, selected } = first.value else {
            return false;
        };
        if options.len() < 2 {
            return false;
        }
        let next = FieldValue::Choice {
            options,
            selected: (selected + 1) % options.len(),
        };
        self.set_setting(first.key, next);
        true
    }
}
