// SPDX-License-Identifier: AGPL-3.0-or-later
//! The dialogs of the view's settings: Customize Style, Camera, Appearance,
//! Lighting, Accuracy. One dialog, filled with the rows of its page
//! (`view_settings::ROWS`). A change is seen at once; Cancel takes back
//! what the dialog changed.

use super::row;
use crate::command::{Command, Cx, Field, FieldValue, Flow, Request, ViewMode};
use crate::view_settings::{dialog_page, row as setting, Accuracy, Lights, ViewSettings, ROWS};
use std::cell::Cell;

const RESET: &str = "v_reset";

pub struct SettingsDialog {
    id: &'static str,
    page: &'static str,
    now: ViewSettings,
    before: ViewSettings,
    mode: ViewMode,
    /// Another command starts: what is set stays.
    keep: Cell<bool>,
}

impl SettingsDialog {
    /// The dialog of the command `id`, which shows the rows of its page.
    pub fn new(id: &'static str, cx: &Cx) -> Self {
        SettingsDialog {
            id,
            page: dialog_page(id).unwrap_or(id),
            now: cx.view.clone(),
            before: cx.view.clone(),
            mode: cx.display.mode,
            keep: Cell::new(false),
        }
    }

    /// Writes the values of the page over those of the view: what a toggle
    /// or the section changed meanwhile stays.
    fn write(&self, cx: &mut Cx, from: &ViewSettings) {
        for r in ROWS.iter().filter(|r| r.page == self.page) {
            r.set(&mut cx.view, (r.get)(from));
        }
    }
}

impl Command for SettingsDialog {
    fn id(&self) -> &'static str {
        self.id
    }

    fn prompt(&self) -> &'static str {
        "prompt_view_settings"
    }

    fn request(&self) -> Request {
        Request {
            dialog: true,
            ..Default::default()
        }
    }

    fn begin(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        // The style being made is the one shown.
        if self.page == "view_style" {
            cx.display.mode = ViewMode::Custom;
        }
        Ok(Flow::Continue)
    }

    fn fields(&self) -> Vec<Field> {
        let mut out = Vec::new();
        let mut group = "";
        let mut enabled = false;
        for r in ROWS.iter().filter(|r| r.page == self.page) {
            if r.group != group {
                group = r.group;
                out.push(row(group, FieldValue::Heading));
            }
            out.push(row(r.key, r.field(&self.now)));
            enabled |= (r.get)(&self.now) != r.default();
        }
        out.push(row(RESET, FieldValue::Button { enabled }));
        out
    }

    /// A value that has no say as the others stand is greyed out.
    fn field_enabled(&self, key: &str) -> bool {
        match key {
            "v_light_side" | "v_light_height" | "v_light_strength" | "v_shine" => {
                self.now.lights != Lights::None
            }
            "v_depth_strength" => self.now.depth,
            "v_facets" => self.now.accuracy == Accuracy::BySize,
            "v_sag" => self.now.accuracy == Accuracy::Fixed,
            _ => true,
        }
    }

    fn set_field_in(&mut self, cx: &mut Cx, key: &str, value: FieldValue) {
        if let Some(r) = setting(key).filter(|r| r.page == self.page) {
            r.take(&mut self.now, value);
            r.set(&mut cx.view, (r.get)(&self.now));
        }
    }

    fn press(&mut self, cx: &mut Cx, key: &str) -> Result<Flow, &'static str> {
        if key == RESET {
            for r in ROWS.iter().filter(|r| r.page == self.page) {
                r.set(&mut self.now, r.default());
            }
            self.write(cx, &self.now);
        }
        Ok(Flow::Continue)
    }

    fn abandoned(&self) -> Option<&'static str> {
        self.keep.set(true);
        None
    }

    fn cancel(&mut self, cx: &mut Cx) -> bool {
        if self.keep.get() {
            return false;
        }
        self.write(cx, &self.before);
        if self.page == "view_style" {
            cx.display.mode = self.mode;
        }
        true
    }
}
