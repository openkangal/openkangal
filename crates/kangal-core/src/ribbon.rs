// SPDX-License-Identifier: AGPL-3.0-or-later
//! Which items of a ribbon group are shown as large or small buttons
//! (as in the ribbons of office programs), and
//! which command a family button shows: user preferences, not part of the
//! document.
//!
//! An *item* is a single command or a family of commands (`workbench::Item`).
//! Every group lists all its commands in its menu (families as sub-menus).
//! Each item has a [`Pin`]: a **large** button, a **small** button (icon
//! only, stacked beside the large ones), or **menu** only. A group shows at
//! most [`MAX_LARGE`] large and [`MAX_SMALL`] small items, each in table
//! order (a family counts as one). By default a group shows large the items
//! [`defaults`] lists for it, or else its first [`MAX_LARGE`], and small the
//! items its module names (`registry::Group::small`); the rest is in the menu.
//! Choosing any command of a family chooses for the family (one preference
//! per item). A size that is full is refused ([`RibbonPins::set_pin`] returns
//! false) rather than pushing another item out, so a click never changes
//! something the user did not touch. The box in a group's menu steps an item
//! large -> small -> menu -> large ([`RibbonPins::step`]), skipping a size
//! that is full (docs/adr/0006-window-layout.md).
//!
//! Besides the pins the preferences hold what the user hid with the `Tools`
//! menu: **groups and families per workbench** (see "Hidden groups" below),
//! and where the toolbars are (`toolbar_layout`: docks, order, floating
//! positions).
//!
//! A compact group (`Toolbar::palette`) always shows its palette as small
//! toggles and has no pins.
//!
//! Only the choices that differ from the default are stored, so an item added
//! to a group later gets its default, and stored ids that no longer exist are
//! ignored. Front ends keep the preference across runs ([`RibbonPins::to_json`],
//! [`RibbonPins::from_json`]) and draw it; the model lives here so that it is
//! the same for every front end and testable without a GUI.
//!
//! # Hidden groups
//!
//! The `Tools` menu shows or hides the ribbon groups of the current workbench
//! (its own and the selection groups) and, inside a group, its families. Only
//! the ribbon changes: a hidden tool stays in the menus, the tool library and
//! MCP and runs as ever, and a command that is running is never cut off. A
//! group is shown unless it is hidden itself or every one of its items is a
//! hidden family (so hiding all the families of a group that has nothing else
//! hides the group). A group that lists the workbench's finish command cannot
//! be hidden ([`RibbonPins::is_protected`]); the workbench button and the
//! finish button are not groups and are always there. Showing a group again
//! also shows its families. `Reset ribbon` ([`RibbonPins::reset_all`])
//! clears pins and hidden groups; the command each family button shows stays.

use crate::ribbon_unknown::Unknown;
use crate::session::Session;
use crate::toolbar_custom::{is_own, Custom};
use crate::toolbar_layout::{Dock, ToolbarLayout};
use crate::workbench::{
    family, family_of, ribbon_end, view_bar, workbench, workbenches, Family, Item, Toolbar,
    WorkbenchId,
};
use serde_json::{json, Map, Value};

/// The most large buttons a group shows (a family counts as one), however
/// they were chosen: defaults, user pins, stored preferences.
pub const MAX_LARGE: usize = 4;

/// The most small buttons a group shows beside its large ones (front ends
/// stack them in columns; the desktop window in three columns of two).
pub const MAX_SMALL: usize = 6;

/// Where an item of a ribbon group is shown.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Pin {
    /// A large button with its icon.
    Large,
    /// A small icon button beside the large ones.
    Small,
    /// Only in the group's menu.
    Menu,
}

impl Pin {
    /// The word of the stored form and of MCP: `large`, `small`, `menu`.
    pub fn key(self) -> &'static str {
        match self {
            Pin::Large => "large",
            Pin::Small => "small",
            Pin::Menu => "menu",
        }
    }

    /// The pin a stored or MCP word names.
    pub fn from_key(key: &str) -> Option<Pin> {
        [Pin::Large, Pin::Small, Pin::Menu]
            .into_iter()
            .find(|p| p.key() == key)
    }
}

/// Groups whose default large buttons are not their first items: the most
/// used ones (group, item keys: a command id or a family name). Each group's
/// module names them when it declares the group (`registry::Group::large`).
pub fn defaults() -> &'static [(&'static str, &'static [&'static str])] {
    crate::registry::registry().large_defaults()
}

/// Version of the stored format ([`RibbonPins::to_json`]).
const FORMAT: u64 = 1;

/// Every group that appears in a ribbon: the groups of each workbench, then
/// the selection groups at the right end. Each group once.
pub fn ribbon_groups() -> Vec<&'static Toolbar> {
    let mut out: Vec<&'static Toolbar> = Vec::new();
    for group in workbenches()
        .iter()
        .flat_map(|w| w.tabs.iter())
        .flat_map(|t| t.toolbars.iter())
        .chain(ribbon_end().iter())
    {
        if !out.iter().any(|g| g.name == group.name) {
            out.push(group);
        }
    }
    out
}

/// The ribbon group `name` (a `Toolbar::name` key), if there is one.
pub fn ribbon_group(name: &str) -> Option<&'static Toolbar> {
    ribbon_groups().into_iter().find(|g| g.name == name)
}

/// The first ribbon group that lists command `id`.
pub fn group_of(id: &str) -> Option<&'static Toolbar> {
    ribbon_groups()
        .into_iter()
        .find(|g| g.commands.contains(&id) || g.families.iter().any(|f| f.name == id))
}

/// Is the item of `group` that contains `id` (a command id or a family name)
/// a large button when the user has not chosen?
pub fn pinned_by_default(group: &Toolbar, id: &str) -> bool {
    default_pin(group, id) == Pin::Large
}

/// Where the item of `group` that contains `id` is shown when the user has
/// not chosen. A palette shows all its toggles (large, in this sense).
pub fn default_pin(group: &Toolbar, id: &str) -> Pin {
    if !group.palette.is_empty() {
        return if group.palette.contains(&id) {
            Pin::Large
        } else {
            Pin::Menu
        };
    }
    let Some(item) = group.item_of(id) else {
        return Pin::Menu;
    };
    // A toolbar the user made shows what it holds, as far as there is room.
    if is_own(group.name) {
        let at = group.items().iter().position(|i| *i == item);
        return match at {
            Some(i) if i < MAX_LARGE => Pin::Large,
            Some(i) if i < MAX_LARGE + MAX_SMALL => Pin::Small,
            _ => Pin::Menu,
        };
    }
    let registry = crate::registry::registry();
    let large = match registry.large(group.name) {
        Some(keys) => keys.contains(&item.key()),
        None => group
            .items()
            .iter()
            .position(|i| *i == item)
            .is_some_and(|i| i < MAX_LARGE),
    };
    if large {
        Pin::Large
    } else if registry.small(group.name).contains(&item.key()) {
        Pin::Small
    } else {
        Pin::Menu
    }
}

/// The user's choices: (group, item key, pin) for every item whose state
/// differs from its default, and the command each family button shows when
/// it is not the family's first.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RibbonPins {
    changed: Vec<(&'static str, &'static str, Pin)>,
    current: Vec<(&'static str, &'static str)>,
    /// (workbench name key, group name) the user hid.
    hidden_groups: Vec<(&'static str, &'static str)>,
    /// (workbench name key, family name) the user hid.
    hidden_families: Vec<(&'static str, &'static str)>,
    /// Where the toolbars of each workbench are.
    #[doc(hidden)]
    pub layout: ToolbarLayout,
    /// Stored names this build does not have (never part of a comparison).
    unknown: Unknown,
}

/// One row of the `Tools` menu: a group of the current workbench's ribbon.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RibbonEntry {
    /// The group (`Toolbar::name`, also its i18n key).
    pub group: &'static str,
    /// Is the group in the ribbon now?
    pub shown: bool,
    /// Can the group not be hidden (it leaves a mode)?
    pub protected: bool,
    /// Its families (name key, shown), in table order.
    pub families: Vec<(&'static str, bool)>,
}

/// The toolbars of workbench `id` in table order, hidden or not, wherever
/// they are docked: its own groups, then the selection toolbars and the view
/// toolbar.
pub fn ribbon_of(id: WorkbenchId) -> Vec<Toolbar> {
    let mut groups = workbench(id).groups();
    groups.extend(ribbon_end().iter().copied());
    groups.push(*view_bar());
    groups
}

impl RibbonPins {
    /// Every group [`ribbon_groups`] lists, with the user's changes, then the
    /// user's own toolbars.
    pub fn groups(&self) -> Vec<Toolbar> {
        let custom = self.layout.custom();
        let mut out: Vec<Toolbar> = ribbon_groups()
            .into_iter()
            .map(|g| custom.shown(g))
            .collect();
        out.extend(custom.toolbars().iter().map(|t| t.toolbar()));
        out
    }

    /// The group `name` of [`RibbonPins::groups`].
    pub fn group(&self, name: &str) -> Option<Toolbar> {
        self.groups().into_iter().find(|g| g.name == name)
    }

    /// Stored names that this build does not have, kept for one that does.
    pub fn unknown(&self) -> &Unknown {
        &self.unknown
    }

    /// Forgets the pins and hidden state of toolbar `name` (it was deleted).
    pub(crate) fn forget_group(&mut self, name: &str) {
        self.changed.retain(|c| c.0 != name);
        self.hidden_groups.retain(|h| h.1 != name);
    }

    /// Pins of tools that are no longer in the toolbar they were pinned in.
    pub(crate) fn drop_stale_pins(&mut self) {
        let groups = self.groups();
        self.changed.retain(|c| {
            let group = groups.iter().find(|g| g.name == c.0);
            group.is_some_and(|g| g.item_of(c.1).is_some())
        });
    }

    /// Where the item that contains `id` (a command, or a family's name) is
    /// shown in `group`.
    pub fn pin_of(&self, group: &Toolbar, id: &str) -> Pin {
        if !group.palette.is_empty() {
            return default_pin(group, id);
        }
        let Some(item) = group.item_of(id) else {
            return Pin::Menu;
        };
        self.changed
            .iter()
            .find(|c| c.0 == group.name && c.1 == item.key())
            .map_or_else(|| default_pin(group, id), |c| c.2)
    }

    /// Is the item that contains `id` (a command, or a family's name) shown
    /// as a large button in `group`?
    pub fn is_pinned(&self, group: &Toolbar, id: &str) -> bool {
        self.pin_of(group, id) == Pin::Large
    }

    /// Does the item that contains `id` have a button in `group` (large or
    /// small), not only a menu entry?
    pub fn on_ribbon(&self, group: &Toolbar, id: &str) -> bool {
        group.item_of(id).is_some() && self.pin_of(group, id) != Pin::Menu
    }

    fn with_pin(&self, group: &Toolbar, pin: Pin) -> impl Iterator<Item = Item> + '_ {
        let group = *group;
        group
            .items()
            .into_iter()
            .filter(move |i| self.pin_of(&group, i.key()) == pin)
    }

    /// The items of `group` shown as large buttons, in table order (never
    /// more than [`MAX_LARGE`]; a compact group shows its palette).
    pub fn pinned(&self, group: &Toolbar) -> Vec<Item> {
        if !group.palette.is_empty() {
            return group.palette.iter().map(|id| Item::Single(id)).collect();
        }
        self.with_pin(group, Pin::Large).take(MAX_LARGE).collect()
    }

    /// The items of `group` shown as small buttons, in table order (never
    /// more than [`MAX_SMALL`]; a compact group has none).
    pub fn small(&self, group: &Toolbar) -> Vec<Item> {
        if !group.palette.is_empty() {
            return Vec::new();
        }
        self.with_pin(group, Pin::Small).take(MAX_SMALL).collect()
    }

    /// Shows the item that contains `id` in `group` as `pin`. Returns false,
    /// and changes nothing, when `id` is not in the group, the group is a
    /// compact palette, or the size asked for is full ([`MAX_LARGE`] large or
    /// [`MAX_SMALL`] small other items).
    pub fn set_pin(&mut self, group: &Toolbar, id: &str, pin: Pin) -> bool {
        if !group.palette.is_empty() {
            return false;
        }
        let Some(item) = group.item_of(id) else {
            return false;
        };
        let key = item.key();
        if self.pin_of(group, key) != pin {
            let full = match pin {
                Pin::Large => self.pinned(group).len() >= MAX_LARGE,
                Pin::Small => self.small(group).len() >= MAX_SMALL,
                Pin::Menu => false,
            };
            if full {
                return false;
            }
        }
        self.changed.retain(|c| !(c.0 == group.name && c.1 == key));
        if pin != default_pin(group, key) {
            self.changed.push((group.name, key, pin));
            // One order whatever the order of choices, so equal choices compare equal.
            self.changed.sort_unstable();
        }
        true
    }

    /// Shows the item that contains `id` as a large button in `group`
    /// (`pinned`) or only in its menu. False, and nothing changed, as
    /// [`RibbonPins::set_pin`].
    pub fn set(&mut self, group: &Toolbar, id: &str, pinned: bool) -> bool {
        let pin = if pinned { Pin::Large } else { Pin::Menu };
        self.set_pin(group, id, pin)
    }

    /// Gives the item that contains `id` a button in `group`: large while
    /// the group has room for one, else small. Already a button: unchanged.
    /// False when both sizes are full (or `id` is not in the group).
    pub fn show(&mut self, group: &Toolbar, id: &str) -> bool {
        if group.item_of(id).is_none() || !group.palette.is_empty() {
            return false;
        }
        self.on_ribbon(group, id)
            || self.set_pin(group, id, Pin::Large)
            || self.set_pin(group, id, Pin::Small)
    }

    /// The box in a group's menu: large -> small -> menu -> large, a full
    /// size skipped (large -> menu when the small buttons are full; menu ->
    /// small when the large ones are). False, and nothing changed, when the
    /// item is in the menu and both sizes are full.
    pub fn step(&mut self, group: &Toolbar, id: &str) -> bool {
        if group.item_of(id).is_none() || !group.palette.is_empty() {
            return false;
        }
        match self.pin_of(group, id) {
            Pin::Large => self.set_pin(group, id, Pin::Small) || self.set_pin(group, id, Pin::Menu),
            Pin::Small => self.set_pin(group, id, Pin::Menu),
            Pin::Menu => self.show(group, id),
        }
    }

    /// Back to the default large buttons of `group`.
    pub fn reset(&mut self, group: &Toolbar) {
        self.changed.retain(|c| c.0 != group.name);
    }

    /// Back to the defaults in every group: pins, hidden groups and
    /// families, and the toolbar layout of every workbench (the commands the
    /// family buttons show and the user's own toolbars are kept; the
    /// standard layout, `Session::standard_layout`, drops those too).
    pub fn reset_all(&mut self) {
        self.changed.clear();
        self.hidden_groups.clear();
        self.hidden_families.clear();
        self.unknown = Unknown::default();
        self.layout = ToolbarLayout::with_custom(self.layout.custom().clone());
    }

    /// Does the group lead out of a mode, so that it must stay in the ribbon
    /// of `wb`? That is a group that lists the workbench's finish command.
    pub fn is_protected(wb: WorkbenchId, group: &Toolbar) -> bool {
        !is_own(group.name)
            && workbench(wb)
                .finish
                .is_some_and(|f| group.commands.contains(&f))
    }

    /// Is `family` shown in the ribbon of `wb`?
    pub fn family_shown(&self, wb: WorkbenchId, family: &str) -> bool {
        let key = workbench(wb).name;
        !self
            .hidden_families
            .iter()
            .any(|h| h.0 == key && h.1 == family)
    }

    /// Is `group` in the ribbon of `wb`? Not when it is hidden, nor when all
    /// its items are hidden families.
    pub fn group_shown(&self, wb: WorkbenchId, group: &Toolbar) -> bool {
        let key = workbench(wb).name;
        if self
            .hidden_groups
            .iter()
            .any(|h| h.0 == key && h.1 == group.name)
        {
            return false;
        }
        let items = group.items();
        items.is_empty()
            || items.iter().any(|i| match i {
                Item::Single(_) => true,
                Item::Family(f) => self.family_shown(wb, f.name),
            })
    }

    /// Shows or hides `group` in the ribbon of `wb`. Showing also shows its
    /// families. Returns false, and changes nothing, when the group is not in
    /// the ribbon of `wb` or cannot be hidden.
    pub fn set_group_shown(&mut self, wb: WorkbenchId, group: &Toolbar, shown: bool) -> bool {
        if !self
            .layout
            .toolbars(wb)
            .iter()
            .any(|g| g.name == group.name)
        {
            return false;
        }
        if !shown && Self::is_protected(wb, group) {
            return false;
        }
        let key = workbench(wb).name;
        self.hidden_groups
            .retain(|h| !(h.0 == key && h.1 == group.name));
        if shown {
            self.hidden_families
                .retain(|h| !(h.0 == key && group.families.iter().any(|f| f.name == h.1)));
        } else {
            self.hidden_groups.push((key, group.name));
            self.hidden_groups.sort_unstable();
        }
        true
    }

    /// Shows or hides a family of `group` in the ribbon of `wb` (its commands
    /// stay in the group's menu). Returns false when the family is not in the
    /// group or the group cannot be changed (it is protected).
    pub fn set_family_shown(
        &mut self,
        wb: WorkbenchId,
        group: &Toolbar,
        family: &str,
        shown: bool,
    ) -> bool {
        let Some(f) = group.families.iter().find(|f| f.name == family) else {
            return false;
        };
        if !self
            .layout
            .toolbars(wb)
            .iter()
            .any(|g| g.name == group.name)
        {
            return false;
        }
        if !shown && Self::is_protected(wb, group) {
            return false;
        }
        let key = workbench(wb).name;
        self.hidden_families
            .retain(|h| !(h.0 == key && h.1 == f.name));
        if !shown {
            self.hidden_families.push((key, f.name));
            self.hidden_families.sort_unstable();
        }
        true
    }

    /// The items of `group` shown as large buttons in the ribbon of `wb`: the
    /// pinned ones without the hidden families.
    pub fn pinned_in(&self, wb: WorkbenchId, group: &Toolbar) -> Vec<Item> {
        self.without_hidden(wb, self.pinned(group))
    }

    /// The items of `group` shown as small buttons in the ribbon of `wb`
    /// (hidden families left out).
    pub fn small_in(&self, wb: WorkbenchId, group: &Toolbar) -> Vec<Item> {
        self.without_hidden(wb, self.small(group))
    }

    fn without_hidden(&self, wb: WorkbenchId, items: Vec<Item>) -> Vec<Item> {
        items
            .into_iter()
            .filter(|i| match i {
                Item::Family(f) => self.family_shown(wb, f.name),
                Item::Single(_) => true,
            })
            .collect()
    }

    /// The toolbars the ribbon of `wb` shows, in their order: the ones docked
    /// in the ribbon that are not hidden.
    pub fn visible(&self, wb: WorkbenchId) -> Vec<Toolbar> {
        self.docks(wb)
            .into_iter()
            .find(|d| d.dock == Dock::Ribbon)
            .map(|d| d.visible())
            .unwrap_or_default()
    }

    /// The rows of the `Tools` menu for `wb`, in ribbon order.
    pub fn entries(&self, wb: WorkbenchId) -> Vec<RibbonEntry> {
        self.layout
            .toolbars(wb)
            .iter()
            .map(|g| RibbonEntry {
                group: g.name,
                shown: self.group_shown(wb, g),
                protected: Self::is_protected(wb, g),
                families: g
                    .families
                    .iter()
                    .map(|f| (f.name, self.family_shown(wb, f.name)))
                    .collect(),
            })
            .collect()
    }

    /// Does `group` show its default large buttons?
    pub fn is_default(&self, group: &Toolbar) -> bool {
        !self.changed.iter().any(|c| c.0 == group.name)
    }

    /// The command the button of `family` shows and runs: the one used last,
    /// else the family's first.
    pub fn current(&self, family: &Family) -> &'static str {
        self.current
            .iter()
            .find(|c| c.0 == family.name && family.commands.contains(&c.1))
            .map_or(family.commands[0], |c| c.1)
    }

    /// `id` was run: when it is in a family, the family's button shows it
    /// from now on.
    pub fn note_used(&mut self, id: &str) {
        let Some(family) = family_of(id) else { return };
        let Some(&id) = family.commands.iter().find(|c| **c == id) else {
            return;
        };
        self.current.retain(|c| c.0 != family.name);
        if id != family.commands[0] {
            self.current.push((family.name, id));
            self.current.sort_unstable();
        }
    }

    /// The stored form: `{"version": 1, "groups": {"tb_profile": {"large":
    /// ["fam_arc"], "small": ["axis"], "menu": ["line"]}}, "current":
    /// {"fam_arc": "arc_3pt"},
    /// "hidden": {"wb_sketcher": {"groups": ["tb_selection_filter"],
    /// "families": []}}}`, only what differs from the default, keys in table
    /// order.
    pub fn to_json(&self) -> String {
        let mut groups = Map::new();
        for group in self.groups() {
            let keys = |pin: Pin| -> Vec<&str> {
                group
                    .items()
                    .iter()
                    .map(Item::key)
                    .filter(|key| {
                        self.changed
                            .iter()
                            .any(|c| c.0 == group.name && c.1 == *key && c.2 == pin)
                    })
                    .collect()
            };
            let (large, small, menu) = (keys(Pin::Large), keys(Pin::Small), keys(Pin::Menu));
            if !large.is_empty() || !small.is_empty() || !menu.is_empty() {
                groups.insert(
                    group.name.into(),
                    json!({"large": large, "small": small, "menu": menu}),
                );
            }
        }
        let current: Map<String, Value> = self
            .current
            .iter()
            .map(|c| (c.0.to_owned(), json!(c.1)))
            .collect();
        let mut hidden = Map::new();
        for wb in workbenches() {
            let pick = |list: &[(&str, &str)]| -> Vec<String> {
                list.iter()
                    .filter(|h| h.0 == wb.name)
                    .map(|h| h.1.to_owned())
                    .collect()
            };
            let (g, f) = (pick(&self.hidden_groups), pick(&self.hidden_families));
            if !g.is_empty() || !f.is_empty() {
                hidden.insert(wb.name.into(), json!({"groups": g, "families": f}));
            }
        }
        let mut value = json!({
            "version": FORMAT,
            "groups": groups,
            "current": current,
            "hidden": hidden,
            "layout": self.layout.to_value(),
        });
        if let Some(custom) = self.layout.custom().to_value() {
            value["custom"] = custom;
        }
        self.unknown.add_to(&mut value);
        value.to_string()
    }

    /// Reads the stored form. Unknown groups, unknown
    /// commands and anything unreadable are ignored (a newer or damaged
    /// preference never stops the program; the defaults apply instead), and
    /// items beyond [`MAX_LARGE`] large or [`MAX_SMALL`] small per group are
    /// dropped, the later ones first.
    pub fn from_json(text: &str) -> Self {
        let mut pins = RibbonPins::default();
        let Ok(value) = serde_json::from_str::<Value>(crate::format::without_bom(text)) else {
            return pins;
        };
        // The user's own toolbars first: pins and places may name them.
        let custom = Custom::from_value(value.get("custom"));
        pins.layout = ToolbarLayout::from_parts(value.get("layout"), custom);
        pins.unknown = Unknown::of(&value, &pins);
        if let Some(groups) = value.get("groups").and_then(Value::as_object) {
            for (name, choice) in groups {
                let Some(group) = pins.group(name) else {
                    continue;
                };
                // Menu first: it makes room for the buttons.
                let lists = [
                    ("menu", Pin::Menu),
                    ("small", Pin::Small),
                    ("large", Pin::Large),
                ];
                for (key, pin) in lists {
                    let ids = choice.get(key).and_then(Value::as_array);
                    for id in ids.into_iter().flatten().filter_map(Value::as_str) {
                        pins.set_pin(&group, id, pin);
                    }
                }
            }
        }
        if let Some(hidden) = value.get("hidden").and_then(Value::as_object) {
            for wb in workbenches() {
                let Some(entry) = hidden.get(wb.name) else {
                    continue;
                };
                let names = |key: &str| -> Vec<String> {
                    entry
                        .get(key)
                        .and_then(Value::as_array)
                        .into_iter()
                        .flatten()
                        .filter_map(|v| v.as_str().map(str::to_owned))
                        .collect()
                };
                for name in names("groups") {
                    if let Some(g) = pins.layout.toolbar(wb.id, &name) {
                        pins.set_group_shown(wb.id, &g, false);
                    }
                }
                for name in names("families") {
                    let owner = pins
                        .layout
                        .toolbars(wb.id)
                        .into_iter()
                        .find(|g| g.families.iter().any(|f| f.name == name));
                    if let Some(g) = owner {
                        pins.set_family_shown(wb.id, &g, &name, false);
                    }
                }
            }
        }
        if let Some(current) = value.get("current").and_then(Value::as_object) {
            for (name, id) in current {
                let (Some(f), Some(id)) = (family(name), id.as_str()) else {
                    continue;
                };
                if f.commands.contains(&id) {
                    pins.note_used(id);
                }
            }
        }
        pins
    }
}

impl Session {
    /// The toolbars of the current ribbon in order: the ones docked there
    /// (by default the workbench's groups) without the ones the user hid.
    /// With no document open, only what works without one.
    pub fn ribbon_layout(&self) -> Vec<Toolbar> {
        if !self.has_document() {
            return vec![*crate::workbench::no_document()];
        }
        self.ribbon
            .visible(self.cx.workbench)
            .into_iter()
            .filter(|g| self.in_shown_tab(g))
            .collect()
    }

    /// The tabs of the current workbench's ribbon (i18n keys, left to
    /// right) when it has several, as SOLID and SURFACE: front
    /// ends draw them as buttons and report a click with
    /// [`Session::set_ribbon_tab`]. The user's own tabs come last. Empty for
    /// a workbench of one tab.
    pub fn ribbon_tabs(&self) -> Vec<&'static str> {
        let wb = self.cx.workbench;
        let own = self.ribbon.layout.custom().tabs_in(wb);
        let generates = crate::plugin_script::hooks().is_some_and(|h| (h.generates)());
        let hidden = |name: &str| name == crate::plugin_script::GENERATE_TAB && !generates;
        let tabs = workbench(wb).tabs.iter().map(|t| t.name);
        let tabs: Vec<&'static str> = tabs.filter(|t| !hidden(t)).collect();
        if tabs.len() + own.len() < 2 || !self.has_document() {
            return Vec::new();
        }
        tabs.into_iter().chain(own).collect()
    }

    /// The tab the ribbon shows now, when it has several. Each workbench
    /// remembers its own (the one shown when it was left).
    pub fn ribbon_tab(&self) -> Option<&'static str> {
        let tabs = self.ribbon_tabs();
        let first = *tabs.first()?;
        let wb = self.cx.workbench;
        Some(
            self.ribbon_tab
                .iter()
                .find(|(w, t)| *w == wb && tabs.contains(t))
                .map_or(first, |(_, t)| *t),
        )
    }

    /// Shows tab `name` of the ribbon. False for a name the current
    /// workbench has no tab of.
    pub fn set_ribbon_tab(&mut self, name: &str) -> bool {
        match self.ribbon_tabs().into_iter().find(|t| *t == name) {
            Some(tab) => {
                self.note_tab_change(tab);
                let wb = self.cx.workbench;
                self.ribbon_tab.retain(|(w, _)| *w != wb);
                self.ribbon_tab.push((wb, tab));
                true
            }
            None => false,
        }
    }

    /// Shows the next tab of the ribbon (`forward`) or the one before,
    /// round from the last to the first (Ctrl+PageDown, Ctrl+PageUp).
    /// False for a workbench of one tab.
    pub fn step_ribbon_tab(&mut self, forward: bool) -> bool {
        let tabs = self.ribbon_tabs();
        let Some(shown) = self.ribbon_tab() else {
            return false;
        };
        let at = tabs.iter().position(|t| *t == shown).unwrap_or(0);
        let n = tabs.len();
        let next = if forward {
            (at + 1) % n
        } else {
            (at + n - 1) % n
        };
        self.set_ribbon_tab(tabs[next])
    }

    /// Is `group` shown in the ribbon's current tab? Groups of a workbench
    /// of one tab, and groups that belong to no tab (SELECT, FILTER docked
    /// in the ribbon), always are; a group shared by several tabs is in
    /// each of them.
    pub(crate) fn in_shown_tab(&self, group: &Toolbar) -> bool {
        let Some(shown) = self.ribbon_tab() else {
            return true;
        };
        let custom = self.ribbon.layout.custom();
        if custom.in_tab(shown, group.name) {
            return true;
        }
        if is_own(group.name) {
            return !custom.in_some_tab(group.name);
        }
        let tabs = workbench(self.cx.workbench).tabs;
        let holds = |t: &&crate::workbench::Tab| t.toolbars.iter().any(|g| g.name == group.name);
        // A group in no tab shows in all; one shared by tabs in each of them.
        !tabs.iter().any(|t| holds(&t)) || tabs.iter().filter(holds).any(|t| t.name == shown)
    }

    /// The large items `group` shows now (hidden families left out).
    pub fn ribbon_pinned(&self, group: &Toolbar) -> Vec<Item> {
        self.ribbon.pinned_in(self.cx.workbench, group)
    }

    /// The small items `group` shows now (hidden families left out).
    pub fn ribbon_small(&self, group: &Toolbar) -> Vec<Item> {
        self.ribbon.small_in(self.cx.workbench, group)
    }

    /// Gives `key` (a command or family) a button of `group` (`pinned`:
    /// large while there is room, else small) or leaves it in the menu only.
    /// With both sizes full it is refused (false) and the status line says so
    /// (`ribbon_limit`); nothing else changes. A compact group has no pins.
    pub fn set_ribbon_pin(&mut self, group: &Toolbar, key: &str, pinned: bool) -> bool {
        let done = if pinned {
            self.ribbon.show(group, key)
        } else {
            self.ribbon.set_pin(group, key, Pin::Menu)
        };
        if !done && group.palette.is_empty() && group.item_of(key).is_some() {
            self.status_note = Some("ribbon_limit");
        }
        done
    }

    /// Shows `key` in `group` as `pin`. A full size is refused (false) with
    /// its note (`ribbon_limit_large`, `ribbon_limit_small`).
    pub fn set_ribbon_size(&mut self, group: &Toolbar, key: &str, pin: Pin) -> bool {
        let done = self.ribbon.set_pin(group, key, pin);
        if !done && group.palette.is_empty() && group.item_of(key).is_some() {
            self.status_note = Some(match pin {
                Pin::Small => "ribbon_limit_small",
                _ => "ribbon_limit_large",
            });
        }
        done
    }

    /// The box of a group's menu row ([`RibbonPins::step`]); refused with
    /// `ribbon_limit` when both sizes are full.
    pub fn step_ribbon_pin(&mut self, group: &Toolbar, key: &str) -> bool {
        let done = self.ribbon.step(group, key);
        if !done && group.palette.is_empty() && group.item_of(key).is_some() {
            self.status_note = Some("ribbon_limit");
        }
        done
    }

    /// `Reset to default` of one group's pins.
    pub fn reset_ribbon_group(&mut self, group: &Toolbar) {
        self.ribbon.reset(group);
    }

    /// The rows of the `Tools` menu for the current workbench.
    pub fn ribbon_entries(&self) -> Vec<RibbonEntry> {
        self.ribbon.entries(self.cx.workbench)
    }

    /// Shows or hides the ribbon group `name` of the current workbench. A
    /// group that cannot be hidden, or an unknown name, is refused (false;
    /// a protected group says why in the status line). Commands and running
    /// tools are not touched.
    pub fn set_ribbon_group(&mut self, name: &str, shown: bool) -> bool {
        let wb = self.cx.workbench;
        let Some(group) = self.ribbon.layout.toolbar(wb, name) else {
            return false;
        };
        let done = self.ribbon.set_group_shown(wb, &group, shown);
        if !done {
            self.status_note = Some("ribbon_protected");
        }
        done
    }

    /// Shows or hides the family `name` in the current ribbon.
    pub fn set_ribbon_family(&mut self, name: &str, shown: bool) -> bool {
        let wb = self.cx.workbench;
        let owner = self
            .ribbon
            .layout
            .toolbars(wb)
            .into_iter()
            .find(|g| g.families.iter().any(|f| f.name == name));
        let Some(group) = owner else {
            return false;
        };
        let done = self.ribbon.set_family_shown(wb, &group, name, shown);
        if !done {
            self.status_note = Some("ribbon_protected");
        }
        done
    }

    /// `Reset ribbon`: default pins, every group and family shown.
    pub fn reset_ribbon(&mut self) {
        self.ribbon.reset_all();
    }
}
