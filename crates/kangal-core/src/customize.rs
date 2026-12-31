// SPDX-License-Identifier: AGPL-3.0-or-later
//! Changing the ribbon and toolbars of the user
//! (docs/design/interface-customize.md): own toolbars and tabs, tools put on
//! a toolbar or taken off, favourites, the way back to the standard layout,
//! and the whole layout as text. The model is `toolbar_custom.rs`; front ends
//! and MCP call these.

use crate::i18n::tr;
use crate::ribbon::RibbonPins;
use crate::session::Session;
use crate::toolbar_custom::{is_own, registered, Custom, FAVOURITES};
use crate::workbench::{workbench, StartEntry, Toolbar, WorkbenchId};
use serde_json::Value;

/// Why a layout text was refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LayoutError {
    /// Not a layout OpenKangal wrote.
    NotALayout,
}

impl RibbonPins {
    /// Changes the user's own toolbars, then drops what refers to a tool or
    /// toolbar that is gone.
    fn customize<T>(&mut self, change: impl FnOnce(&mut Custom) -> T) -> T {
        let before: Vec<_> = self
            .layout
            .custom()
            .toolbars()
            .iter()
            .map(|t| t.key)
            .collect();
        let result = self.layout.change_custom(change);
        for key in before {
            if self.layout.custom().own(key).is_none() {
                self.forget_group(key);
            }
        }
        self.drop_stale_pins();
        result
    }
}

impl Session {
    /// The user's own toolbars and tabs and their changes to the others.
    pub fn custom(&self) -> &Custom {
        self.ribbon.layout.custom()
    }

    /// The title of toolbar or tab `name` as the window shows it.
    pub fn bar_title(&self, name: &'static str) -> String {
        if !is_own(name) {
            return tr(self.lang, name).to_owned();
        }
        match self.custom().title(name) {
            Some(title) => title.to_owned(),
            None if name == FAVOURITES => tr(self.lang, "tb_favourites").to_owned(),
            None => name.to_owned(),
        }
    }

    /// The name of command (or family) `id` as the window shows it: a macro
    /// has the name the user gave it.
    pub fn command_name<'a>(&'a self, id: &'a str) -> &'a str {
        match self.interface().macro_of(id) {
            Some(m) => &m.name,
            None => tr(self.lang, id),
        }
    }

    /// Makes a toolbar; `everywhere`: in every workbench, else in this one.
    pub fn add_own_toolbar(&mut self, title: &str, everywhere: bool) -> Option<&'static str> {
        let wb = (!everywhere).then_some(self.cx.workbench);
        self.ribbon.customize(|c| c.add_toolbar(title, wb))
    }

    /// Makes a ribbon tab in this workbench and shows it.
    pub fn add_own_tab(&mut self, title: &str) -> Option<&'static str> {
        let wb = self.cx.workbench;
        let key = self.ribbon.customize(|c| c.add_tab(title, wb))?;
        self.set_ribbon_tab(key);
        Some(key)
    }

    pub fn rename_own(&mut self, key: &str, title: &str) -> bool {
        self.ribbon.customize(|c| c.rename(key, title))
    }

    /// Shows a toolbar of the user in every workbench or in this one only.
    pub fn set_own_everywhere(&mut self, key: &str, everywhere: bool) -> bool {
        let wb = (!everywhere).then_some(self.cx.workbench);
        self.ribbon.customize(|c| c.set_home(key, wb))
    }

    /// Deletes a toolbar or tab of the user.
    pub fn delete_own(&mut self, key: &str) -> bool {
        self.ribbon.customize(|c| c.remove(key))
    }

    /// Puts toolbar `bar` into ribbon tab `tab`, or takes it out. A tab of
    /// the program keeps its own toolbars: false for one of them.
    pub fn set_bar_in_tab(&mut self, tab: &str, bar: &str, inside: bool) -> bool {
        let wb = self.cx.workbench;
        let known = self.ribbon.layout.toolbar(wb, bar).is_some();
        let built_in = workbench(wb).tabs.iter().find(|t| t.name == tab);
        let fixed = built_in.is_some_and(|t| t.toolbars.iter().any(|b| b.name == bar));
        if !known || fixed || !self.ribbon_tabs().contains(&tab) {
            return false;
        }
        self.ribbon.customize(|c| c.set_in_tab(tab, bar, inside));
        true
    }

    /// Is toolbar `bar` in `tab` of this workbench, and is that the
    /// program's own arrangement (which stays)?
    pub fn bar_in_tab(&self, tab: &str, bar: &str) -> (bool, bool) {
        let tabs = workbench(self.cx.workbench).tabs;
        let built_in = tabs.iter().find(|t| t.name == tab);
        let fixed = built_in.is_some_and(|t| t.toolbars.iter().any(|b| b.name == bar));
        (fixed || self.custom().in_tab(tab, bar), fixed)
    }

    fn any_toolbar(&self, name: &str) -> Option<Toolbar> {
        match self.custom().own(name) {
            Some(own) => Some(own.toolbar()),
            None => registered(name),
        }
    }

    /// Puts `tool` (a command or a family) on toolbar `bar` and gives it a
    /// button: large while there is room, else small. With all buttons taken
    /// it is in the toolbar's menu, and the status line says so.
    pub fn add_to_toolbar(&mut self, bar: &str, tool: &str) -> bool {
        let Some(toolbar) = self.any_toolbar(bar) else {
            return false;
        };
        if !self.ribbon.customize(|c| c.add_tool(&toolbar, tool)) {
            return false;
        }
        if let Some(shown) = self.ribbon.group(bar) {
            if shown.palette.is_empty() && !self.ribbon.show(&shown, tool) {
                self.status_note = Some("ribbon_limit");
            }
        }
        true
    }

    /// Takes `tool` off toolbar `bar`; the command stays everywhere else.
    /// The last tool of a toolbar of the program, and the command that leaves
    /// the workbench, stay.
    pub fn remove_from_toolbar(&mut self, bar: &str, tool: &str) -> bool {
        let Some(toolbar) = self.any_toolbar(bar) else {
            return false;
        };
        let leaves = crate::workbench::workbenches()
            .iter()
            .any(|w| w.finish == Some(tool));
        if leaves && !is_own(bar) {
            return false;
        }
        self.ribbon.customize(|c| c.remove_tool(&toolbar, tool))
    }

    /// Moves a tool of a toolbar of the user earlier or later.
    pub fn move_own_tool(&mut self, bar: &str, tool: &str, by: i32) -> bool {
        self.ribbon.customize(|c| c.move_tool(bar, tool, by))
    }

    /// The tools of a toolbar of the program as they were.
    pub fn reset_toolbar_tools(&mut self, bar: &str) {
        self.ribbon.customize(|c| c.reset_group(bar));
    }

    pub fn is_favourite(&self, id: &str) -> bool {
        self.custom().is_favourite(id)
    }

    /// Adds a command to the favourites, a toolbar of every workbench, or
    /// takes it out.
    pub fn set_favourite(&mut self, id: &str, on: bool) -> bool {
        self.ribbon.customize(|c| c.set_favourite(id, on))
    }

    /// The rows of the user's own tabs in the workbench switcher, after the
    /// Start menu's.
    pub fn own_tab_rows(&self) -> Vec<StartEntry> {
        if !self.has_document() {
            return Vec::new();
        }
        let workbench: WorkbenchId = self.cx.workbench;
        let tabs = self.custom().tabs_in(workbench).into_iter();
        tabs.map(|name| StartEntry {
            name,
            workbench,
            tab: Some(name),
        })
        .collect()
    }

    // ---- the standard layout, export and import ---------------------------------------

    /// The one way back: the ribbon and toolbars of the program in every
    /// workbench, without anything of the user's. What was there is kept for
    /// [`Session::restore_layout`].
    pub fn standard_layout(&mut self) {
        let mut standard = RibbonPins::default();
        std::mem::swap(&mut self.ribbon, &mut standard);
        self.status_text = Some(tr(self.lang, "layout_standard_now").to_owned());
        self.interface.previous = Some(standard);
    }

    /// Is there a layout [`Session::restore_layout`] would put back?
    pub fn can_restore_layout(&self) -> bool {
        self.interface.previous.is_some()
    }

    /// The layout before the last return to the standard one, or before the
    /// last import. The one shown now takes its place.
    pub fn restore_layout(&mut self) -> bool {
        let Some(mut before) = self.interface.previous.take() else {
            return false;
        };
        std::mem::swap(&mut self.ribbon, &mut before);
        self.interface.previous = Some(before);
        true
    }

    /// The ribbon and toolbars as text, to keep or to take to another
    /// computer.
    pub fn layout_text(&self) -> String {
        let text = self.ribbon.to_json();
        let pretty = serde_json::from_str::<Value>(&text);
        pretty
            .and_then(|v| serde_json::to_string_pretty(&v))
            .unwrap_or(text)
    }

    /// Takes the ribbon and toolbars from [`Session::layout_text`]. Returns
    /// the tools it names that this build does not have: they are kept and
    /// left out of what is shown.
    pub fn import_layout(&mut self, text: &str) -> Result<Vec<String>, LayoutError> {
        let clean = crate::format::without_bom(text);
        let value: Value = serde_json::from_str(clean).map_err(|_| LayoutError::NotALayout)?;
        let layout = value.get("version").is_some_and(Value::is_u64)
            && value.get("groups").is_some_and(Value::is_object);
        if !layout {
            return Err(LayoutError::NotALayout);
        }
        let mut read = RibbonPins::from_json(clean);
        std::mem::swap(&mut self.ribbon, &mut read);
        self.interface.previous = Some(read);
        Ok(self
            .custom()
            .missing()
            .into_iter()
            .map(str::to_owned)
            .collect())
    }
}
