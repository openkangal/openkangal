// SPDX-License-Identifier: AGPL-3.0-or-later
//! Where the toolbars of a workbench are: the docks of the window and the
//! toolbars in each, in order (amendment of 2026-11-18 to docs/adr/0006-window-layout.md,
//! docs/design/ribbon.md "Toolbars and docks").
//!
//! Every group of a workbench is a **toolbar**: the workbench's own groups,
//! the selection toolbars SELECT and FILTER ([`ribbon_end`]) and the view
//! tools ([`view_bar`]). A toolbar lives in a [`Dock`]: the ribbon at the
//! top, the bar over the bottom of the 3D view, the left or the right edge of
//! the view, or floating over the view at a position. By default the
//! workbench's groups are in the ribbon and SELECT, FILTER and VIEW in the
//! bottom bar. The workbench button and the finish button are not toolbars:
//! they stay in the ribbon.
//!
//! This is a user preference per workbench, not part of the document: it is
//! stored with the ribbon pins ([`RibbonPins::to_json`], key `layout`), only
//! for workbenches whose layout differs from the default. Reading it ignores
//! unknown toolbars and docks, and a toolbar the stored data does not name (a
//! later version added it) appears at its default place. Whether a toolbar is
//! shown is the ribbon's hidden groups (`RibbonPins::group_shown`, the same
//! state as the `Tools` menu); a dock other than the ribbon can be hidden as a
//! whole.
//!
//! Front ends draw what [`Session::toolbar_docks`] returns and report moves
//! ([`Session::move_toolbar`]); MCP reads and changes the same model. None of
//! it is a document step (nothing is journalled, nothing is undone).
//!
//! The user's own toolbars (`toolbar_custom.rs`) stand among the others here:
//! [`ToolbarLayout::toolbars`] is every toolbar of a workbench with them, the
//! free function [`toolbars_of`] only what the program registers.

use crate::ribbon::{ribbon_of, RibbonPins};
use crate::session::Session;
use crate::toolbar_custom::{is_own, Custom};
use crate::workbench::{ribbon_end, view_bar, workbench, workbenches, Toolbar, WorkbenchId};
use serde_json::{json, Map, Value};

/// A place that holds toolbars.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Dock {
    /// The ribbon at the top: groups with their names under the icons.
    Ribbon,
    /// The bar over the bottom centre of the 3D view: a row of toolbars.
    Bottom,
    /// The left edge of the 3D view: a column of toolbars.
    Left,
    /// The right edge of the 3D view.
    Right,
    /// Small windows over the 3D view, each at its own position.
    Floating,
}

impl Dock {
    /// Every dock, in the order front ends and MCP list them.
    pub const ALL: [Dock; 5] = [
        Dock::Ribbon,
        Dock::Bottom,
        Dock::Left,
        Dock::Right,
        Dock::Floating,
    ];

    /// The key in the stored form and in MCP.
    pub fn key(self) -> &'static str {
        match self {
            Dock::Ribbon => "ribbon",
            Dock::Bottom => "bottom",
            Dock::Left => "left",
            Dock::Right => "right",
            Dock::Floating => "floating",
        }
    }

    pub fn from_key(key: &str) -> Option<Dock> {
        Dock::ALL.into_iter().find(|d| d.key() == key)
    }

    /// The i18n key of the dock's name (View > Toolbars).
    pub fn label(self) -> &'static str {
        match self {
            Dock::Ribbon => "dock_ribbon",
            Dock::Bottom => "dock_bottom",
            Dock::Left => "dock_left",
            Dock::Right => "dock_right",
            Dock::Floating => "dock_floating",
        }
    }

    /// Can the whole dock be hidden? Every dock but the ribbon, which holds
    /// the workbench and finish buttons.
    pub fn hideable(self) -> bool {
        self != Dock::Ribbon
    }

    /// Does the dock stack its toolbars top to bottom (one column of icons)?
    pub fn vertical(self) -> bool {
        matches!(self, Dock::Left | Dock::Right)
    }
}

/// One toolbar's place: its dock and, when floating, the position of its
/// top left corner in points from the corner below the ribbon at the left
/// edge of the window (the 3D view's own while nothing is docked there). The
/// order within a dock is the order of the slots.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Slot {
    pub toolbar: &'static str,
    pub dock: Dock,
    pub at: [i32; 2],
}

/// Where a toolbar dropped on the floating dock without a position goes.
pub const FLOATING_AT: [i32; 2] = [120, 80];

/// The toolbars of workbench `wb` in table order: its own groups, SELECT,
/// FILTER, VIEW.
pub fn toolbars_of(wb: WorkbenchId) -> Vec<Toolbar> {
    ribbon_of(wb)
}

/// The toolbar `name` of workbench `wb`.
pub fn toolbar_of(wb: WorkbenchId, name: &str) -> Option<Toolbar> {
    toolbars_of(wb).into_iter().find(|t| t.name == name)
}

/// The dock a toolbar starts in: the selection and view toolbars in the
/// bottom bar, every other group in the ribbon.
pub fn default_dock(name: &str) -> Dock {
    if !is_own(name) && (name == view_bar().name || ribbon_end().iter().any(|t| t.name == name)) {
        Dock::Bottom
    } else {
        Dock::Ribbon
    }
}

/// The default layout of `wb`: table order within each dock.
pub fn default_arrangement(wb: WorkbenchId) -> Vec<Slot> {
    slots_of(&toolbars_of(wb))
}

fn slots_of(toolbars: &[Toolbar]) -> Vec<Slot> {
    toolbars
        .iter()
        .map(|t| Slot {
            toolbar: t.name,
            dock: default_dock(t.name),
            at: [0, 0],
        })
        .collect()
}

/// The user's layouts: for each workbench whose layout differs from the
/// default, where its toolbars are; and the docks the user hid.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ToolbarLayout {
    /// (workbench name key, its slots), only where they differ from the default.
    arranged: Vec<(&'static str, Vec<Slot>)>,
    /// (workbench name key, dock) the user hid.
    hidden_docks: Vec<(&'static str, Dock)>,
    /// The user's own toolbars and tabs, and changes to the others.
    custom: Custom,
}

impl ToolbarLayout {
    /// What the user added to the standard toolbars.
    pub fn custom(&self) -> &Custom {
        &self.custom
    }

    /// The default places with the user's own toolbars still there.
    pub(crate) fn with_custom(custom: Custom) -> Self {
        ToolbarLayout {
            custom,
            ..ToolbarLayout::default()
        }
    }

    /// Changes the user's own toolbars; the places of the others stay, and a
    /// new toolbar appears at its default place.
    pub(crate) fn change_custom<T>(&mut self, change: impl FnOnce(&mut Custom) -> T) -> T {
        let result = change(&mut self.custom);
        for wb in workbenches() {
            if !self.arranged.iter().any(|a| a.0 == wb.name) {
                continue;
            }
            let known = self.toolbars(wb.id);
            let mut slots = self.arrangement(wb.id);
            slots.retain(|s| known.iter().any(|t| t.name == s.toolbar));
            self.fill_missing(wb.id, &mut slots);
            self.store(wb.id, slots);
        }
        result
    }

    /// The toolbars of `wb` in table order with the user's changes: its own
    /// groups, the user's toolbars, SELECT, FILTER, VIEW.
    pub fn toolbars(&self, wb: WorkbenchId) -> Vec<Toolbar> {
        let standard = toolbars_of(wb);
        if self.custom.is_empty() {
            return standard;
        }
        let end = ribbon_end().len() + 1;
        let own_at = standard.len() - end;
        let mut out: Vec<Toolbar> = standard.iter().map(|t| self.custom.shown(t)).collect();
        out.splice(own_at..own_at, self.custom.toolbars_in(wb));
        out
    }

    /// The toolbar `name` of `wb`, the user's own included.
    pub fn toolbar(&self, wb: WorkbenchId, name: &str) -> Option<Toolbar> {
        self.toolbars(wb).into_iter().find(|t| t.name == name)
    }

    /// The default places in `wb` of the program's toolbars and the user's.
    fn default_slots(&self, wb: WorkbenchId) -> Vec<Slot> {
        slots_of(&self.toolbars(wb))
    }

    /// Every toolbar of `wb` with its place, docks in any order, each dock's
    /// toolbars in their order.
    pub fn arrangement(&self, wb: WorkbenchId) -> Vec<Slot> {
        let key = workbench(wb).name;
        self.arranged
            .iter()
            .find(|a| a.0 == key)
            .map_or_else(|| self.default_slots(wb), |a| a.1.clone())
    }

    /// The toolbars of `dock` in `wb`, in order.
    pub fn dock(&self, wb: WorkbenchId, dock: Dock) -> Vec<Slot> {
        self.arrangement(wb)
            .into_iter()
            .filter(|s| s.dock == dock)
            .collect()
    }

    /// The dock of toolbar `name` in `wb` and its position there.
    pub fn place(&self, wb: WorkbenchId, name: &str) -> Option<(Dock, usize)> {
        let all = self.arrangement(wb);
        let slot = all.iter().find(|s| s.toolbar == name)?;
        let index = all
            .iter()
            .filter(|s| s.dock == slot.dock)
            .position(|s| s.toolbar == name)?;
        Some((slot.dock, index))
    }

    /// Moves toolbar `name` of `wb` into `dock` at `index` among the toolbars
    /// already there (counted without it; beyond the end means last). A
    /// floating toolbar goes to `at` (it is drawn on top of the others).
    /// False, and nothing changes, when `wb` has no such toolbar.
    pub fn move_toolbar(
        &mut self,
        wb: WorkbenchId,
        name: &str,
        dock: Dock,
        index: usize,
        at: [i32; 2],
    ) -> bool {
        let mut all = self.arrangement(wb);
        let Some(from) = all.iter().position(|s| s.toolbar == name) else {
            return false;
        };
        let mut slot = all.remove(from);
        slot.dock = dock;
        slot.at = if dock == Dock::Floating { at } else { [0, 0] };
        let members: Vec<usize> = all
            .iter()
            .enumerate()
            .filter(|(_, s)| s.dock == dock)
            .map(|(i, _)| i)
            .collect();
        let index = if dock == Dock::Floating {
            members.len()
        } else {
            index.min(members.len())
        };
        let to = match members.get(index) {
            Some(&i) => i,
            None => members.last().map_or(all.len(), |&i| i + 1),
        };
        all.insert(to, slot);
        self.store(wb, all);
        true
    }

    /// Is `dock` shown in `wb`? The ribbon always is.
    pub fn dock_shown(&self, wb: WorkbenchId, dock: Dock) -> bool {
        let key = workbench(wb).name;
        !self.hidden_docks.iter().any(|h| h.0 == key && h.1 == dock)
    }

    /// Shows or hides a whole dock of `wb`. False for the ribbon.
    pub fn set_dock_shown(&mut self, wb: WorkbenchId, dock: Dock, shown: bool) -> bool {
        if !dock.hideable() {
            return false;
        }
        let key = workbench(wb).name;
        self.hidden_docks.retain(|h| !(h.0 == key && h.1 == dock));
        if !shown {
            self.hidden_docks.push((key, dock));
            self.hidden_docks.sort_unstable();
        }
        true
    }

    /// Is the layout of `wb` the default one (places and docks)?
    pub fn is_default(&self, wb: WorkbenchId) -> bool {
        let key = workbench(wb).name;
        !self.arranged.iter().any(|a| a.0 == key) && !self.hidden_docks.iter().any(|h| h.0 == key)
    }

    /// The default layout for `wb`, the other workbenches unchanged.
    pub fn reset(&mut self, wb: WorkbenchId) {
        let key = workbench(wb).name;
        self.arranged.retain(|a| a.0 != key);
        self.hidden_docks.retain(|h| h.0 != key);
    }

    /// Keeps `slots` for `wb`, or forgets them when they are the default.
    fn store(&mut self, wb: WorkbenchId, mut slots: Vec<Slot>) {
        // One order whatever the order of moves: by dock, each dock's own
        // order kept, so equal layouts compare equal.
        slots.sort_by_key(|s| s.dock);
        let key = workbench(wb).name;
        self.arranged.retain(|a| a.0 != key);
        if slots != self.default_slots(wb) {
            self.arranged.push((key, slots));
            self.arranged.sort_unstable_by_key(|a| a.0);
        }
    }

    /// The stored form: `{"wb_sketcher": {"ribbon": ["tb_profile", ...],
    /// "bottom": [...], "left": [], "right": ["tb_modify"], "floating":
    /// [{"toolbar": "tb_constraint", "x": 300, "y": 40}], "hidden_docks":
    /// ["bottom"]}}`, only the workbenches whose layout is not the default.
    pub fn to_value(&self) -> Value {
        let mut out = Map::new();
        for wb in workbenches() {
            if self.is_default(wb.id) {
                continue;
            }
            let all = self.arrangement(wb.id);
            let mut entry = Map::new();
            for dock in [Dock::Ribbon, Dock::Bottom, Dock::Left, Dock::Right] {
                let names: Vec<&str> = all
                    .iter()
                    .filter(|s| s.dock == dock)
                    .map(|s| s.toolbar)
                    .collect();
                entry.insert(dock.key().into(), json!(names));
            }
            let floating: Vec<Value> = all
                .iter()
                .filter(|s| s.dock == Dock::Floating)
                .map(|s| json!({"toolbar": s.toolbar, "x": s.at[0], "y": s.at[1]}))
                .collect();
            entry.insert("floating".into(), json!(floating));
            let hidden: Vec<&str> = Dock::ALL
                .into_iter()
                .filter(|d| !self.dock_shown(wb.id, *d))
                .map(Dock::key)
                .collect();
            entry.insert("hidden_docks".into(), json!(hidden));
            out.insert(wb.name.into(), Value::Object(entry));
        }
        Value::Object(out)
    }

    /// Reads the stored form. Unknown workbenches, toolbars and docks and
    /// wrong shapes are ignored; a toolbar named twice keeps its first place;
    /// a toolbar of the workbench that is not named appears at its default
    /// place (after the toolbars that precede it by default in its dock).
    pub fn from_value(value: Option<&Value>) -> Self {
        ToolbarLayout::from_parts(value, Custom::default())
    }

    /// [`ToolbarLayout::from_value`] with the user's own toolbars, whose
    /// places it may name.
    pub fn from_parts(value: Option<&Value>, custom: Custom) -> Self {
        let mut layout = ToolbarLayout::with_custom(custom);
        let Some(all) = value.and_then(Value::as_object) else {
            return layout;
        };
        for wb in workbenches() {
            let Some(entry) = all.get(wb.name).and_then(Value::as_object) else {
                continue;
            };
            let known = layout.toolbars(wb.id);
            let mut slots: Vec<Slot> = Vec::new();
            let add = |name: &str, dock: Dock, at: [i32; 2], slots: &mut Vec<Slot>| {
                let Some(t) = known.iter().find(|t| t.name == name) else {
                    return;
                };
                if !slots.iter().any(|s| s.toolbar == t.name) {
                    slots.push(Slot {
                        toolbar: t.name,
                        dock,
                        at,
                    });
                }
            };
            for dock in [Dock::Ribbon, Dock::Bottom, Dock::Left, Dock::Right] {
                let names = entry.get(dock.key()).and_then(Value::as_array);
                for name in names.into_iter().flatten().filter_map(Value::as_str) {
                    add(name, dock, [0, 0], &mut slots);
                }
            }
            let floating = entry.get("floating").and_then(Value::as_array);
            for f in floating.into_iter().flatten() {
                let Some(name) = f.get("toolbar").and_then(Value::as_str) else {
                    continue;
                };
                let coord = |k: &str| {
                    f.get(k)
                        .and_then(Value::as_f64)
                        .map_or(0, |v| v.clamp(-1.0e6, 1.0e6) as i32)
                };
                add(name, Dock::Floating, [coord("x"), coord("y")], &mut slots);
            }
            layout.fill_missing(wb.id, &mut slots);
            layout.store(wb.id, slots);
            let hidden = entry.get("hidden_docks").and_then(Value::as_array);
            for key in hidden.into_iter().flatten().filter_map(Value::as_str) {
                if let Some(dock) = Dock::from_key(key) {
                    layout.set_dock_shown(wb.id, dock, false);
                }
            }
        }
        layout
    }

    /// Puts every toolbar of `wb` that `slots` does not name at its default
    /// place: in its default dock after the last toolbar that precedes it there
    /// by default, else first in that dock.
    fn fill_missing(&self, wb: WorkbenchId, slots: &mut Vec<Slot>) {
        let defaults = self.default_slots(wb);
        for (i, d) in defaults.iter().enumerate() {
            if slots.iter().any(|s| s.toolbar == d.toolbar) {
                continue;
            }
            let before: Vec<&str> = defaults[..i]
                .iter()
                .filter(|p| p.dock == d.dock)
                .map(|p| p.toolbar)
                .collect();
            let after_last = slots
                .iter()
                .rposition(|s| s.dock == d.dock && before.contains(&s.toolbar))
                .map(|k| k + 1);
            let first_of_dock = slots.iter().position(|s| s.dock == d.dock);
            let at = after_last.or(first_of_dock).unwrap_or(slots.len());
            slots.insert(at, *d);
        }
    }
}

/// A toolbar as a front end draws it.
#[derive(Clone, Copy, Debug)]
pub struct DockedToolbar {
    pub toolbar: Toolbar,
    /// Not hidden by the user (View > Toolbars, the `Tools` menu).
    pub shown: bool,
    /// Top left corner, in points from the 3D view's corner (floating only).
    pub at: [i32; 2],
}

/// A dock with its toolbars in order, hidden ones included.
#[derive(Clone, Debug)]
pub struct DockView {
    pub dock: Dock,
    /// The dock is shown (the ribbon always is).
    pub shown: bool,
    pub toolbars: Vec<DockedToolbar>,
}

impl DockView {
    /// The toolbars to draw: none when the dock is hidden.
    pub fn visible(&self) -> Vec<Toolbar> {
        if !self.shown {
            return Vec::new();
        }
        self.toolbars
            .iter()
            .filter(|t| t.shown)
            .map(|t| t.toolbar)
            .collect()
    }
}

impl RibbonPins {
    /// The docks of `wb` with their toolbars.
    pub fn docks(&self, wb: WorkbenchId) -> Vec<DockView> {
        let all = self.layout.arrangement(wb);
        Dock::ALL
            .into_iter()
            .map(|dock| DockView {
                dock,
                shown: self.layout.dock_shown(wb, dock),
                toolbars: all
                    .iter()
                    .filter(|s| s.dock == dock)
                    .filter_map(|s| {
                        let toolbar = self.layout.toolbar(wb, s.toolbar)?;
                        Some(DockedToolbar {
                            toolbar,
                            shown: self.group_shown(wb, &toolbar),
                            at: s.at,
                        })
                    })
                    .collect(),
            })
            .collect()
    }

    /// The layout of every workbench (places of the toolbars, hidden docks).
    pub fn layout(&self) -> &ToolbarLayout {
        &self.layout
    }

    /// View > Toolbars > Reset layout for `wb`: default places, every dock
    /// and every toolbar (with its families) shown; pins are kept.
    pub fn reset_layout(&mut self, wb: WorkbenchId) {
        self.layout.reset(wb);
        for t in self.layout.toolbars(wb) {
            self.set_group_shown(wb, &t, true);
        }
    }
}

impl Session {
    /// The docks of the current workbench with their toolbars, in
    /// [`Dock::ALL`] order.
    pub fn toolbar_docks(&self) -> Vec<DockView> {
        self.ribbon.docks(self.cx.workbench)
    }

    /// The toolbars of one dock to draw now (hidden ones and hidden docks
    /// left out).
    pub fn dock_toolbars(&self, dock: Dock) -> Vec<Toolbar> {
        // No document open: the ribbon holds what works without one, the
        // other docks nothing (docs/design/workspace.md).
        if !self.has_document() {
            return match dock {
                Dock::Ribbon => vec![*crate::workbench::no_document()],
                _ => Vec::new(),
            };
        }
        let bars = self
            .toolbar_docks()
            .into_iter()
            .find(|d| d.dock == dock)
            .map(|d| d.visible())
            .unwrap_or_default()
            .into_iter()
            .filter(|g| self.cx.vault.open || g.name != crate::vault_bridge::TOOLBAR)
            .collect::<Vec<_>>();
        // The ribbon shows the groups of its current tab only.
        if dock == Dock::Ribbon {
            return bars.into_iter().filter(|g| self.in_shown_tab(g)).collect();
        }
        bars
    }

    /// Moves toolbar `name` of the current workbench into `dock` at `index`
    /// (see [`ToolbarLayout::move_toolbar`]). False for an unknown name.
    /// Dropping a hidden toolbar somewhere shows it, and so does its dock.
    pub fn move_toolbar(&mut self, name: &str, dock: Dock, index: usize, at: [i32; 2]) -> bool {
        let wb = self.cx.workbench;
        let Some(toolbar) = self.ribbon.layout.toolbar(wb, name) else {
            return false;
        };
        let done = self.ribbon.layout.move_toolbar(wb, name, dock, index, at);
        if done {
            self.ribbon.layout.set_dock_shown(wb, dock, true);
            if !self.ribbon.group_shown(wb, &toolbar) {
                self.ribbon.set_group_shown(wb, &toolbar, true);
            }
        }
        done
    }

    /// Shows or hides toolbar `name` of the current workbench (View >
    /// Toolbars); the same state as the `Tools` menu's group rows.
    pub fn set_toolbar_shown(&mut self, name: &str, shown: bool) -> bool {
        self.set_ribbon_group(name, shown)
    }

    /// Shows or hides a whole dock of the current workbench. False for the
    /// ribbon.
    pub fn set_dock_shown(&mut self, dock: Dock, shown: bool) -> bool {
        let wb = self.cx.workbench;
        self.ribbon.layout.set_dock_shown(wb, dock, shown)
    }

    /// View > Toolbars > Reset layout of the current workbench.
    pub fn reset_toolbar_layout(&mut self) {
        let wb = self.cx.workbench;
        self.ribbon.reset_layout(wb);
    }
}
