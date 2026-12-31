// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the user added to the standard ribbon and toolbars: toolbars and
//! ribbon tabs of their own, tools added to or taken out of a toolbar of the
//! program, and favourites (docs/design/interface-customize.md).
//!
//! All of it lies on top of the one standard interface: nothing here changes
//! what the program's modules register, an empty [`Custom`] is exactly the
//! standard ribbon, and `standard_layout` returns to it in one step. It is a
//! user preference, kept with the places of the toolbars
//! (`toolbar_layout::ToolbarLayout`) and stored in the same text.
//!
//! Commands and toolbars are kept by name. A name this build does not know (a
//! small build without a workbench, a tool of a newer version) stays in the
//! stored text and is left out of what is drawn.

use crate::intern;
use crate::workbench::{
    command_info, family, ribbon_end, tool_options, view_bar, workbench, workbenches, Family,
    Toolbar, WorkbenchId,
};

mod stored;

/// Every toolbar and tab of the user has a name starting so.
pub const OWN_PREFIX: &str = "user_";
/// The toolbar of the favourites.
pub const FAVOURITES: &str = "user_favourites";
/// The most toolbars, and the most tabs, a user can make.
pub const MAX_OWN: usize = 30;
/// The most tools of one toolbar of the user.
pub const MAX_TOOLS: usize = 60;
/// The longest title of a toolbar or tab, in characters.
pub const MAX_TITLE: usize = 40;

/// Is `name` a toolbar or tab the user made?
pub fn is_own(name: &str) -> bool {
    name.starts_with(OWN_PREFIX)
}

/// A toolbar the user made.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OwnToolbar {
    pub key: &'static str,
    /// Empty for the favourites, whose title is the program's.
    pub title: String,
    /// The workbench (name key) it is in; `None`: every one.
    pub workbench: Option<String>,
    /// Its tools: command ids and family names, unknown ones included.
    pub tools: Vec<String>,
    commands: &'static [&'static str],
    families: &'static [Family],
}

/// A ribbon tab the user made in one workbench.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OwnTab {
    pub key: &'static str,
    pub title: String,
    /// The workbench's name key.
    pub workbench: String,
}

/// What the user changed in one toolbar of the program.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Edited {
    group: String,
    added: Vec<String>,
    removed: Vec<String>,
}

/// Everything the user added to the standard toolbars.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Custom {
    toolbars: Vec<OwnToolbar>,
    tabs: Vec<OwnTab>,
    /// (tab, toolbars the user put into it), for tabs of both kinds.
    in_tabs: Vec<(String, Vec<String>)>,
    edited: Vec<Edited>,
}

/// Can `name` (a command or a family) be put on a toolbar? Options of a
/// running tool cannot: they are rows of its window.
pub fn placeable(name: &str) -> bool {
    family(name).is_some() || command_info(name).is_some() && !tool_options().contains(&name)
}

/// The commands and families `tools` names that this build has, each once.
fn resolve(tools: &[String]) -> (Vec<&'static str>, Vec<Family>) {
    let mut commands: Vec<&'static str> = Vec::new();
    let mut families: Vec<Family> = Vec::new();
    for name in tools.iter().filter(|n| placeable(n)) {
        if let Some(f) = family(name) {
            // A member already there alone stays as it is.
            let new: Vec<&'static str> = f
                .commands
                .iter()
                .copied()
                .filter(|c| !commands.contains(c))
                .collect();
            if new.is_empty() {
                continue;
            }
            commands.extend(&new);
            families.push(Family {
                name: f.name,
                commands: intern::list(new),
            });
        } else if let Some(c) = command_info(name) {
            if !commands.contains(&c.id) {
                commands.push(c.id);
            }
        }
    }
    (commands, families)
}

/// A title as it is kept: one line, no spaces around it, not too long.
fn clean_title(title: &str) -> Option<String> {
    let text: String = title
        .chars()
        .map(|c| if c.is_control() { ' ' } else { c })
        .take(MAX_TITLE)
        .collect();
    let text = text.trim().to_owned();
    (!text.is_empty()).then_some(text)
}

impl OwnToolbar {
    fn new(key: &str, title: String, workbench: Option<String>, tools: Vec<String>) -> Self {
        let mut t = OwnToolbar {
            key: intern::text(key),
            title,
            workbench,
            tools,
            commands: &[],
            families: &[],
        };
        t.refresh();
        t
    }

    fn refresh(&mut self) {
        let (commands, families) = resolve(&self.tools);
        self.commands = intern::list(commands);
        self.families = intern::families(families);
    }

    /// The toolbar as front ends draw it: the tools this build has.
    pub fn toolbar(&self) -> Toolbar {
        Toolbar {
            families: self.families,
            ..Toolbar::new(self.key, self.commands)
        }
    }

    fn in_workbench(&self, wb: WorkbenchId) -> bool {
        let name = workbench(wb).name;
        self.workbench.as_deref().is_none_or(|w| w == name)
    }
}

impl Custom {
    /// Nothing added: the standard interface.
    pub fn is_empty(&self) -> bool {
        *self == Custom::default()
    }

    pub fn toolbars(&self) -> &[OwnToolbar] {
        &self.toolbars
    }

    pub fn tabs(&self) -> &[OwnTab] {
        &self.tabs
    }

    pub fn own(&self, key: &str) -> Option<&OwnToolbar> {
        self.toolbars.iter().find(|t| t.key == key)
    }

    fn own_mut(&mut self, key: &str) -> Option<&mut OwnToolbar> {
        self.toolbars.iter_mut().find(|t| t.key == key)
    }

    /// The user's toolbars of workbench `wb`, as front ends draw them.
    pub fn toolbars_in(&self, wb: WorkbenchId) -> Vec<Toolbar> {
        let own = self.toolbars.iter().filter(|t| t.in_workbench(wb));
        own.map(OwnToolbar::toolbar).collect()
    }

    /// The user's tabs of workbench `wb`, in order.
    pub fn tabs_in(&self, wb: WorkbenchId) -> Vec<&'static str> {
        let name = workbench(wb).name;
        let own = self.tabs.iter().filter(|t| t.workbench == name);
        own.map(|t| t.key).collect()
    }

    /// The title of a toolbar or tab of the user; `None` for one of the
    /// program, and for the favourites.
    pub fn title(&self, key: &str) -> Option<&str> {
        let bars = self.toolbars.iter().map(|t| (t.key, &t.title));
        let tabs = self.tabs.iter().map(|t| (t.key, &t.title));
        bars.chain(tabs)
            .find(|t| t.0 == key)
            .map(|t| t.1.as_str())
            .filter(|t| !t.is_empty())
    }

    fn free_key(&self) -> String {
        let number = |key: &str| key.strip_prefix(OWN_PREFIX)?.parse::<u32>().ok();
        let keys = self.toolbars.iter().map(|t| t.key);
        let keys = keys.chain(self.tabs.iter().map(|t| t.key));
        let last = keys.filter_map(number).max().unwrap_or(0);
        format!("{OWN_PREFIX}{}", last.saturating_add(1))
    }

    /// Makes a toolbar titled `title`, in one workbench or in all. `None`
    /// for an empty title or when there are [`MAX_OWN`] already.
    pub fn add_toolbar(&mut self, title: &str, wb: Option<WorkbenchId>) -> Option<&'static str> {
        let title = clean_title(title)?;
        if self.toolbars.len() >= MAX_OWN {
            return None;
        }
        let home = wb.map(|w| workbench(w).name.to_owned());
        let bar = OwnToolbar::new(&self.free_key(), title, home, Vec::new());
        let key = bar.key;
        self.toolbars.push(bar);
        Some(key)
    }

    /// Makes a ribbon tab titled `title` in workbench `wb`.
    pub fn add_tab(&mut self, title: &str, wb: WorkbenchId) -> Option<&'static str> {
        let title = clean_title(title)?;
        if self.tabs.len() >= MAX_OWN {
            return None;
        }
        let key = intern::text(&self.free_key());
        self.tabs.push(OwnTab {
            key,
            title,
            workbench: workbench(wb).name.to_owned(),
        });
        Some(key)
    }

    /// Gives a toolbar or tab of the user another title.
    pub fn rename(&mut self, key: &str, title: &str) -> bool {
        let Some(title) = clean_title(title) else {
            return false;
        };
        if let Some(t) = self.own_mut(key) {
            t.title = title;
            return true;
        }
        match self.tabs.iter_mut().find(|t| t.key == key) {
            Some(t) => {
                t.title = title;
                true
            }
            None => false,
        }
    }

    /// Puts a toolbar of the user into one workbench, or into all.
    pub fn set_home(&mut self, key: &str, wb: Option<WorkbenchId>) -> bool {
        let home = wb.map(|w| workbench(w).name.to_owned());
        self.own_mut(key).map(|t| t.workbench = home).is_some()
    }

    /// Deletes a toolbar or tab of the user. The toolbars of a deleted tab
    /// stay; those in no other tab show in every tab again.
    pub fn remove(&mut self, key: &str) -> bool {
        let before = self.toolbars.len() + self.tabs.len();
        self.toolbars.retain(|t| t.key != key);
        self.tabs.retain(|t| t.key != key);
        self.in_tabs.retain(|t| t.0 != key);
        for t in &mut self.in_tabs {
            t.1.retain(|b| b != key);
        }
        self.in_tabs.retain(|t| !t.1.is_empty());
        self.toolbars.len() + self.tabs.len() < before
    }

    /// Is toolbar `bar` in `tab` because the user put it there?
    pub fn in_tab(&self, tab: &str, bar: &str) -> bool {
        let mut entry = self.in_tabs.iter().filter(|t| t.0 == tab);
        entry.any(|t| t.1.iter().any(|b| b == bar))
    }

    /// Did the user put toolbar `bar` into some tab?
    pub fn in_some_tab(&self, bar: &str) -> bool {
        self.in_tabs.iter().any(|t| t.1.iter().any(|b| b == bar))
    }

    /// Puts toolbar `bar` into `tab`, or takes it out again.
    pub fn set_in_tab(&mut self, tab: &str, bar: &str, inside: bool) {
        for t in self.in_tabs.iter_mut().filter(|t| t.0 == tab) {
            t.1.retain(|b| b != bar);
        }
        if inside {
            match self.in_tabs.iter_mut().find(|t| t.0 == tab) {
                Some(t) => t.1.push(bar.to_owned()),
                None => self.in_tabs.push((tab.to_owned(), vec![bar.to_owned()])),
            }
        }
        self.in_tabs.retain(|t| !t.1.is_empty());
    }

    /// Puts `tool` (a command or a family) on toolbar `bar`, one of the
    /// user's or of the program. False when it is there already, cannot be
    /// placed, or the toolbar is full.
    pub fn add_tool(&mut self, bar: &Toolbar, tool: &str) -> bool {
        if !placeable(tool) || self.shown(bar).item_of(tool).is_some() {
            return false;
        }
        if is_own(bar.name) {
            let Some(own) = self.own_mut(bar.name) else {
                return false;
            };
            if own.tools.len() >= MAX_TOOLS || own.tools.iter().any(|t| t == tool) {
                return false;
            }
            own.tools.push(tool.to_owned());
            own.refresh();
            return true;
        }
        let standard = bar.item_of(tool).is_some();
        let e = self.edited_mut(bar.name);
        if let Some(i) = e.removed.iter().position(|t| t == tool) {
            e.removed.remove(i);
        } else if !standard && e.added.len() < MAX_TOOLS {
            e.added.push(tool.to_owned());
        } else {
            return false;
        }
        self.tidy();
        true
    }

    /// Takes `tool` off toolbar `bar`. The command stays in the menus, the
    /// tool search and the command list. The last tool of a toolbar of the
    /// program is refused (hide the toolbar instead).
    pub fn remove_tool(&mut self, bar: &Toolbar, tool: &str) -> bool {
        if is_own(bar.name) {
            let Some(own) = self.own_mut(bar.name) else {
                return false;
            };
            let before = own.tools.len();
            own.tools.retain(|t| t != tool);
            own.refresh();
            return own.tools.len() < before;
        }
        let shown = self.shown(bar);
        let Some(item) = shown.item_of(tool) else {
            return false;
        };
        let whole = item.key() == tool;
        if whole && shown.items().len() < 2 {
            return false;
        }
        let e = self.edited_mut(bar.name);
        if let Some(i) = e.added.iter().position(|t| t == tool) {
            e.added.remove(i);
        } else {
            e.removed.push(tool.to_owned());
        }
        self.tidy();
        true
    }

    /// Moves `tool` of a toolbar of the user by `by` places.
    pub fn move_tool(&mut self, bar: &str, tool: &str, by: i32) -> bool {
        let Some(own) = self.own_mut(bar) else {
            return false;
        };
        let Some(from) = own.tools.iter().position(|t| t == tool) else {
            return false;
        };
        let last = own.tools.len() as i32 - 1;
        let to = (from as i32).saturating_add(by).clamp(0, last) as usize;
        let name = own.tools.remove(from);
        own.tools.insert(to, name);
        own.refresh();
        from != to
    }

    fn edited_mut(&mut self, group: &str) -> &mut Edited {
        let at = self.edited.iter().position(|e| e.group == group);
        let at = at.unwrap_or_else(|| {
            self.edited.push(Edited {
                group: group.to_owned(),
                added: Vec::new(),
                removed: Vec::new(),
            });
            self.edited.len() - 1
        });
        &mut self.edited[at]
    }

    fn tidy(&mut self) {
        self.edited
            .retain(|e| !e.added.is_empty() || !e.removed.is_empty());
        self.edited.sort_by(|a, b| a.group.cmp(&b.group));
    }

    /// Did the user add tools to `group` or take some out?
    pub fn is_edited(&self, group: &str) -> bool {
        self.edited.iter().any(|e| e.group == group)
    }

    /// The tools of `group` as the program has them again.
    pub fn reset_group(&mut self, group: &str) {
        self.edited.retain(|e| e.group != group);
    }

    /// The tools the user took off `group`.
    pub fn removed_from(&self, group: &str) -> &[String] {
        let edited = self.edited.iter().find(|e| e.group == group);
        edited.map_or(&[], |e| &e.removed)
    }

    /// `bar`, a toolbar the program registers, with the user's changes. A
    /// toolbar of the user, and one without changes, is returned as it is.
    pub fn shown(&self, bar: &Toolbar) -> Toolbar {
        if let Some(own) = self.own(bar.name) {
            return own.toolbar();
        }
        let Some(e) = self.edited.iter().find(|e| e.group == bar.name) else {
            return *bar;
        };
        let gone = |id: &str| e.removed.iter().any(|r| r == id);
        let hidden_family = |id: &str| {
            let holder = bar.families.iter().find(|f| f.commands.contains(&id));
            holder.is_some_and(|f| gone(f.name))
        };
        let keep = |id: &&'static str| !gone(id) && !hidden_family(id);
        let mut commands: Vec<_> = bar.commands.iter().copied().filter(keep).collect();
        let mut families: Vec<Family> = Vec::new();
        for f in bar.families {
            let members: Vec<_> = f.commands.iter().copied().filter(keep).collect();
            if members.len() == f.commands.len() {
                families.push(*f);
            } else if !members.is_empty() {
                families.push(Family {
                    name: f.name,
                    commands: intern::list(members),
                });
            }
        }
        let (more, more_families) = resolve(&e.added);
        let more: Vec<_> = more.into_iter().filter(|c| !commands.contains(c)).collect();
        commands.extend(more.iter());
        for f in more_families {
            if f.commands.iter().all(|c| more.contains(c)) {
                families.push(f);
            }
        }
        let mut palette: Vec<_> = bar.palette.iter().copied().filter(keep).collect();
        if !bar.palette.is_empty() {
            palette.extend(more);
        }
        // Nothing of it left in this build: as registered.
        if commands.is_empty() {
            return *bar;
        }
        Toolbar {
            name: bar.name,
            commands: intern::list(commands),
            families: intern::families(families),
            palette: intern::list(palette),
        }
    }

    // ---- favourites ---------------------------------------------------------------

    pub fn is_favourite(&self, id: &str) -> bool {
        let bar = self.own(FAVOURITES);
        bar.is_some_and(|t| t.tools.iter().any(|x| x == id))
    }

    /// Adds `id` to the favourites or takes it out. Their toolbar is there
    /// while it holds something. False when it cannot be added.
    pub fn set_favourite(&mut self, id: &str, on: bool) -> bool {
        if !on {
            let Some(own) = self.own_mut(FAVOURITES) else {
                return false;
            };
            let before = own.tools.len();
            own.tools.retain(|t| t != id);
            own.refresh();
            let done = own.tools.len() < before;
            if own.tools.is_empty() {
                self.remove(FAVOURITES);
            }
            return done;
        }
        if !placeable(id) || self.is_favourite(id) {
            return false;
        }
        if self.own(FAVOURITES).is_none() {
            let bar = OwnToolbar::new(FAVOURITES, String::new(), None, Vec::new());
            self.toolbars.push(bar);
        }
        self.own_mut(FAVOURITES).is_some_and(|own| {
            let room = own.tools.len() < MAX_TOOLS;
            if room {
                own.tools.push(id.to_owned());
                own.refresh();
            }
            room
        })
    }

    // ---- the stored form ------------------------------------------------------------

    /// The names in it that this build does not have.
    pub fn missing(&self) -> Vec<&str> {
        let mut out: Vec<&str> = Vec::new();
        let own = self.toolbars.iter().flat_map(|t| &t.tools);
        for name in own.chain(self.edited.iter().flat_map(|e| &e.added)) {
            if !placeable(name) && !out.contains(&name.as_str()) {
                out.push(name);
            }
        }
        out
    }
}

/// The toolbar `name` as the program registers it, in any workbench or the
/// bottom bar.
pub fn registered(name: &str) -> Option<Toolbar> {
    let groups = workbenches().iter().flat_map(|w| w.groups());
    groups
        .chain(ribbon_end().iter().copied())
        .chain([*view_bar()])
        .find(|g| g.name == name)
}
