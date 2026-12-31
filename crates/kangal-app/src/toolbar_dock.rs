// SPDX-License-Identifier: AGPL-3.0-or-later
//! The toolbars outside the ribbon and moving toolbars between docks
//! (ADR-0006 amendment of 2026-11-18, docs/design/ribbon.md "Toolbars and
//! docks").
//!
//! Where each toolbar is lives in `kangal_core::toolbar_layout` (the session's
//! `toolbar_docks`); this file draws the bottom bar, the side docks and the
//! floating toolbars, the drop highlight while a toolbar is dragged, and the
//! View > Toolbars menu, and reports a drop with `Session::move_toolbar`.
//!
//! Outside the ribbon a toolbar is a row (bottom bar, floating) or a column
//! (side docks) of small icons without its name: a grip at its start to drag
//! it, its large items (pins, family buttons with their flyouts, a palette's
//! toggles), and an arrow at its end that opens the group's menu. When the
//! toolbars of a dock do not fit, the last ones go into an overflow menu
//! (`ribbon_plan::plan_strip`).

use super::ribbon_plan::{plan_strip, StripWidths};
use super::{App, TOOL_SIZE};
use crate::icons;
use eframe::egui;
use kangal_core::i18n::tr;
use kangal_core::toolbar_layout::Dock;
use kangal_core::workbench::{Item, Toolbar};

/// The grip at the start of a toolbar outside the ribbon.
const GRIP: f32 = 9.0;
/// The arrow at its end that opens the group's menu.
const MENU_ARROW: f32 = 14.0;
/// Gap between two icons of a toolbar outside the ribbon.
const STRIP_GAP: f32 = 2.0;
/// The line between two toolbars of a dock, with its space.
const STRIP_SEPARATOR: f32 = 9.0;
/// The overflow ("...") button of a dock.
const STRIP_OVERFLOW: f32 = 24.0;
/// Inner margin of the bottom bar's and a floating toolbar's frame.
const FRAME_MARGIN: f32 = 6.0;
/// Width of a side dock: one column of icons and the frame.
pub(super) const SIDE_WIDTH: f32 = TOOL_SIZE + 2.0 * FRAME_MARGIN;
/// How far from the view's edges a drop still docks there.
const BOTTOM_ZONE: f32 = 56.0;
const SIDE_ZONE: f32 = 48.0;
/// Distance of the bottom bar from the bottom of the view.
const BOTTOM_MARGIN: f32 = 10.0;

/// The toolbar being dragged.
#[derive(Clone, Copy, Debug)]
pub(super) struct Drag {
    pub name: &'static str,
    /// The pointer relative to the top left corner of the floating bar.
    pub grab: egui::Vec2,
    /// The size of the floating bar, whatever its shape is where it was.
    pub size: egui::Vec2,
}

/// Where the docks and toolbars were drawn this frame (for dropping).
#[derive(Clone, Debug, Default)]
pub(super) struct DockFrame {
    pub ribbon: Option<egui::Rect>,
    pub bottom: Option<egui::Rect>,
    pub left: Option<egui::Rect>,
    pub right: Option<egui::Rect>,
    /// Every toolbar drawn: its dock, name and rectangle.
    pub bars: Vec<(Dock, &'static str, egui::Rect)>,
}

/// Docking state of the window: presentation only.
#[derive(Clone, Debug, Default)]
pub(super) struct Docking {
    pub drag: Option<Drag>,
    pub frame: DockFrame,
}

/// Where a toolbar dropped at the pointer goes, and how to show it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Target {
    pub dock: Dock,
    /// Position among the other toolbars of the dock (all of them, hidden
    /// ones included, the dragged one left out).
    pub index: usize,
    /// Floating: top left corner from [`Zones::origin`].
    pub at: [i32; 2],
    /// The area to highlight.
    pub zone: egui::Rect,
    /// The insertion mark (docks) or the toolbar's outline (floating).
    pub mark: egui::Rect,
}

/// The drop zones: the ribbon, a band along the bottom of the view (and the
/// bottom bar), bands along the left and right edges (and the side docks).
#[derive(Clone, Copy, Debug)]
pub(super) struct Zones {
    pub view: egui::Rect,
    /// What the places of floating bars count from ([`origin`]).
    pub origin: egui::Pos2,
    pub ribbon: egui::Rect,
    pub bottom: egui::Rect,
    pub left: egui::Rect,
    pub right: egui::Rect,
}

/// What the places of floating toolbars count from: the corner below the
/// ribbon at the left edge of the window. The view's own corner moves when a
/// side dock, the tree or another pane takes room; the bars stay.
fn origin(view: egui::Rect, frame: &DockFrame) -> egui::Pos2 {
    frame.ribbon.map_or(view.min, |r| r.left_bottom())
}

/// Where a bar of `size` with its corner at `corner` stands in `view`: moved
/// in as far as it must be.
fn inside(view: egui::Rect, corner: egui::Pos2, size: egui::Vec2) -> egui::Rect {
    let corner = corner.min(view.max - size).max(view.min);
    egui::Rect::from_min_size(corner, size)
}

/// Where a floating bar of `size` is held when its toolbar was grabbed at
/// `offset` from its corner in `dock`: at the same place, or the nearest one
/// where the shape differs.
fn hold(dock: Dock, offset: egui::Vec2, size: egui::Vec2) -> egui::Vec2 {
    let frame = egui::Vec2::splat(FRAME_MARGIN);
    let at = match dock {
        Dock::Ribbon => offset,
        // A column becomes a row.
        Dock::Left | Dock::Right => egui::vec2(offset.y, offset.x) + frame,
        Dock::Bottom | Dock::Floating => offset + frame,
    };
    let edge = egui::Vec2::splat(4.0);
    at.min(size - edge).max(edge)
}

impl Zones {
    pub fn new(view: egui::Rect, frame: &DockFrame) -> Self {
        let union = |zone: egui::Rect, dock: Option<egui::Rect>| match dock {
            Some(r) => zone.union(r),
            None => zone,
        };
        let bottom = egui::Rect::from_min_max(
            egui::pos2(view.left(), view.bottom() - BOTTOM_ZONE),
            view.right_bottom(),
        );
        let side_bottom = view.bottom() - BOTTOM_ZONE;
        let left = egui::Rect::from_min_max(
            view.left_top(),
            egui::pos2(view.left() + SIDE_ZONE, side_bottom),
        );
        let right = egui::Rect::from_min_max(
            egui::pos2(view.right() - SIDE_ZONE, view.top()),
            egui::pos2(view.right(), side_bottom),
        );
        Zones {
            view,
            origin: origin(view, frame),
            ribbon: frame.ribbon.unwrap_or(egui::Rect::NOTHING),
            bottom: union(bottom, frame.bottom),
            left: union(left, frame.left),
            right: union(right, frame.right),
        }
    }
}

/// Where a toolbar dropped at `pointer` goes. `order` lists, per dock, every
/// toolbar of the dock in order without the dragged one; `bars` are the
/// toolbars drawn (with rectangles). `None` outside the view and the docks
/// (the drag is cancelled).
pub(super) fn drop_target(
    pointer: egui::Pos2,
    zones: &Zones,
    order: &[(Dock, Vec<&'static str>)],
    bars: &[(Dock, &'static str, egui::Rect)],
    drag: &Drag,
) -> Option<Target> {
    let docked = [
        (Dock::Ribbon, zones.ribbon),
        (Dock::Bottom, zones.bottom),
        (Dock::Left, zones.left),
        (Dock::Right, zones.right),
    ];
    let Some(&(dock, zone)) = docked.iter().find(|(_, z)| z.contains(pointer)) else {
        if !zones.view.contains(pointer) {
            return None;
        }
        let mark = inside(zones.view, pointer - drag.grab, drag.size);
        let at = mark.min - zones.origin;
        return Some(Target {
            dock: Dock::Floating,
            index: 0,
            at: [at.x.round() as i32, at.y.round() as i32],
            zone: zones.view,
            mark,
        });
    };
    let vertical = dock.vertical();
    let along = |p: egui::Pos2| if vertical { p.y } else { p.x };
    let full: &[&str] = order
        .iter()
        .find(|o| o.0 == dock)
        .map_or(&[], |o| o.1.as_slice());
    // The drawn toolbars of the dock, in order, without the dragged one.
    let drawn: Vec<(&str, egui::Rect)> = bars
        .iter()
        .filter(|b| b.0 == dock && b.1 != drag.name)
        .map(|b| (b.1, b.2))
        .collect();
    let before = drawn
        .iter()
        .take_while(|(_, r)| along(r.center()) < along(pointer))
        .count();
    let position = |name: &str| full.iter().position(|n| *n == name);
    let index = match (drawn.get(before), before.checked_sub(1).map(|k| drawn[k])) {
        (Some((next, _)), _) => position(next).unwrap_or(full.len()),
        (None, Some((last, _))) => position(last).map_or(full.len(), |k| k + 1),
        (None, None) => full.len(),
    };
    // The mark: a line across the dock where the toolbar would go.
    let at_line = match (drawn.get(before), before.checked_sub(1).map(|k| drawn[k])) {
        (Some((_, next)), _) => along(next.min) - 2.0,
        (None, Some((_, last))) => along(last.max) + 2.0,
        (None, None) => along(zone.center()),
    };
    let mark = if vertical {
        egui::Rect::from_min_max(
            egui::pos2(zone.left(), at_line - 1.5),
            egui::pos2(zone.right(), at_line + 1.5),
        )
    } else {
        egui::Rect::from_min_max(
            egui::pos2(at_line - 1.5, zone.top()),
            egui::pos2(at_line + 1.5, zone.bottom()),
        )
    };
    Some(Target {
        dock,
        index,
        at: [0, 0],
        zone,
        mark,
    })
}

/// The accessible label of a toolbar's grip.
pub(super) fn grip_label(lang: kangal_core::i18n::Lang, toolbar: &str) -> String {
    format!("{}: {}", tr(lang, "toolbar_grip"), tr(lang, toolbar))
}

/// The accessible label of a dock's overflow button.
pub(super) fn dock_more_label(lang: kangal_core::i18n::Lang, dock: Dock) -> String {
    format!("{}: {}", tr(lang, "ribbon_more"), tr(lang, dock.label()))
}

impl App {
    /// The icons a toolbar shows outside the ribbon: its palette, or its
    /// large and small items in table order (one size in a strip; hidden
    /// families left out).
    fn strip_items(&self, group: &Toolbar) -> Vec<Item> {
        if !group.palette.is_empty() {
            return group.palette.iter().map(|id| Item::Single(id)).collect();
        }
        let large = self.session.ribbon_pinned(group);
        let small = self.session.ribbon_small(group);
        group
            .items()
            .into_iter()
            .filter(|i| large.contains(i) || small.contains(i))
            .collect()
    }

    /// The length of a toolbar along a row or column: grip, icons, arrow.
    fn strip_length(&self, group: &Toolbar) -> f32 {
        let z = self.look.sizes;
        let n = self.strip_items(group).len() as f32;
        GRIP + n * (z.tool + STRIP_GAP) + MENU_ARROW
    }

    /// The toolbar `name` of the current workbench.
    fn toolbar_named(&self, name: &str) -> Option<Toolbar> {
        let wb = self.session.cx.workbench;
        self.session.ribbon.layout().toolbar(wb, name)
    }

    /// The size of a toolbar as a floating bar, with its frame.
    fn floating_size(&self, group: &Toolbar) -> egui::Vec2 {
        let row = egui::vec2(self.strip_length(group), self.look.sizes.tool);
        row + egui::Vec2::splat(2.0 * FRAME_MARGIN)
    }

    /// Starts dragging toolbar `name` when `handle` (its name in the ribbon,
    /// its grip elsewhere) starts a drag; `bar` is the toolbar's rectangle.
    pub(super) fn toolbar_handle(
        &mut self,
        handle: &egui::Response,
        name: &'static str,
        bar: egui::Rect,
    ) {
        let group = handle.drag_started().then(|| self.toolbar_named(name));
        if let Some(group) = group.flatten() {
            let pointer = handle.interact_pointer_pos().unwrap_or(bar.center());
            let drawn = self.docking.frame.bars.iter().rev().find(|b| b.1 == name);
            let dock = drawn.map_or(Dock::Ribbon, |b| b.0);
            let size = self.floating_size(&group);
            self.docking.drag = Some(Drag {
                name,
                grab: hold(dock, pointer - bar.min, size),
                size,
            });
        }
        if handle.hovered() || handle.dragged() {
            handle.ctx.set_cursor_icon(if handle.dragged() {
                egui::CursorIcon::Grabbing
            } else {
                egui::CursorIcon::Grab
            });
        }
    }

    /// One toolbar outside the ribbon at the cursor of `ui`: a row, or a
    /// column in a side dock.
    fn strip_toolbar(&mut self, ui: &mut egui::Ui, group: &Toolbar, dock: Dock) {
        let z = self.look.sizes;
        let lang = self.session.lang;
        let vertical = dock.vertical();
        let length = self.strip_length(group);
        let size = if vertical {
            egui::vec2(z.tool, length)
        } else {
            egui::vec2(length, z.tool)
        };
        let (bar, _) = ui.allocate_exact_size(size, egui::Sense::hover());
        self.docking.frame.bars.push((dock, group.name, bar));
        let step = |offset: f32, len: f32| -> egui::Rect {
            if vertical {
                egui::Rect::from_min_size(
                    bar.min + egui::vec2(0.0, offset),
                    egui::vec2(z.tool, len),
                )
            } else {
                egui::Rect::from_min_size(
                    bar.min + egui::vec2(offset, 0.0),
                    egui::vec2(len, z.tool),
                )
            }
        };
        // The grip: dots to drag the toolbar by.
        let grip = step(0.0, GRIP);
        let resp = ui.interact(
            grip,
            ui.make_persistent_id(("toolbar_grip", group.name)),
            egui::Sense::click_and_drag(),
        );
        let label = grip_label(lang, &self.session.bar_title(group.name));
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &label));
        if ui.is_rect_visible(grip) {
            let color = ui.visuals().weak_text_color();
            let c = grip.center();
            for k in [-1.0, 0.0, 1.0] {
                for side in [-1.5, 1.5] {
                    let d = if vertical {
                        egui::vec2(k * 4.0, side)
                    } else {
                        egui::vec2(side, k * 4.0)
                    };
                    ui.painter().circle_filled(c + d, 1.1, color);
                }
            }
        }
        let resp = resp.on_hover_text(tr(lang, "toolbar_grip"));
        self.toolbar_handle(&resp, group.name, bar);
        // The icons.
        let mut offset = GRIP;
        for item in self.strip_items(group) {
            let r = step(offset, z.tool);
            offset += z.tool + STRIP_GAP;
            let builder = egui::UiBuilder::new()
                .max_rect(r)
                .layout(egui::Layout::left_to_right(egui::Align::Center));
            ui.scope_builder(builder, |ui| match item {
                Item::Single(id) => self.tool_sized(ui, id, z.tool, z.icon),
                Item::Family(f) => {
                    let current = self.session.ribbon.current(f);
                    self.tool_button(ui, current, Some(f), z.tool, z.icon);
                }
            });
        }
        // The arrow: the group's menu, named after the group.
        let arrow = step(offset, MENU_ARROW);
        let name = self.session.bar_title(group.name);
        let group = *group;
        let id = ui.make_persistent_id(("toolbar_menu", group.name));
        self.menu_arrow(ui, arrow, id, &name, vertical, |app, ui| {
            app.pin_entries(ui, &group)
        });
    }

    /// A small arrow button at `rect` labelled `label` that opens a menu.
    fn menu_arrow(
        &mut self,
        ui: &mut egui::Ui,
        rect: egui::Rect,
        id: egui::Id,
        label: &str,
        right: bool,
        content: impl FnOnce(&mut Self, &mut egui::Ui),
    ) {
        // Allocated in its own child (as the icons are): a bare `interact`
        // over the toolbar's rectangle did not receive the pointer here.
        let builder = egui::UiBuilder::new().max_rect(rect).id_salt(id);
        let resp = ui
            .scope_builder(builder, |ui| {
                ui.allocate_exact_size(rect.size(), egui::Sense::click()).1
            })
            .inner;
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, label));
        if ui.is_rect_visible(rect) {
            if resp.hovered() {
                let fill = ui.visuals().widgets.hovered.weak_bg_fill;
                ui.painter().rect_filled(rect, 3.0, fill);
            }
            let c = rect.center();
            let color = ui.visuals().text_color();
            super::arrow::paint(ui.painter(), c, right, color);
        }
        let resp = resp.on_hover_text(label);
        // As the group menus: ticking a pin keeps the menu open.
        let config = egui::containers::menu::MenuConfig::new()
            .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside);
        let info = egui::UiStackInfo::new(egui::UiKind::Menu).with_tag_value(
            egui::containers::menu::MenuConfig::MENU_CONFIG_TAG,
            config.clone(),
        );
        egui::Popup::menu(&resp)
            .close_behavior(config.close_behavior)
            .info(info)
            .show(|ui| content(self, ui));
    }

    /// The overflow button of a row or column: three dots; its menu lists
    /// the toolbars that did not fit, each as a sub-menu with its commands.
    fn strip_overflow(&mut self, ui: &mut egui::Ui, dock: Dock, hidden: &[Toolbar]) {
        let z = self.look.sizes;
        let lang = self.session.lang;
        let size = if dock.vertical() {
            egui::vec2(z.tool, STRIP_OVERFLOW)
        } else {
            egui::vec2(STRIP_OVERFLOW, z.tool)
        };
        let (rect, _) = ui.allocate_exact_size(size, egui::Sense::hover());
        let label = dock_more_label(lang, dock);
        let resp = ui.interact(
            rect,
            ui.make_persistent_id(("dock_more", dock.key())),
            egui::Sense::click(),
        );
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &label));
        if resp.hovered() {
            let fill = ui.visuals().widgets.hovered.weak_bg_fill;
            ui.painter().rect_filled(rect, 4.0, fill);
        }
        let color = ui.visuals().text_color();
        for d in [-6.0, 0.0, 6.0] {
            let off = if dock.vertical() {
                egui::vec2(0.0, d)
            } else {
                egui::vec2(d, 0.0)
            };
            ui.painter().circle_filled(rect.center() + off, 1.8, color);
        }
        let resp = resp.on_hover_text(tr(lang, "ribbon_more"));
        let config = egui::containers::menu::MenuConfig::new()
            .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside);
        let info = egui::UiStackInfo::new(egui::UiKind::Menu).with_tag_value(
            egui::containers::menu::MenuConfig::MENU_CONFIG_TAG,
            config.clone(),
        );
        egui::Popup::menu(&resp)
            .close_behavior(config.close_behavior)
            .info(info)
            .show(|ui| {
                for group in hidden {
                    ui.menu_button(self.session.bar_title(group.name), |ui| {
                        self.pin_entries(ui, group)
                    });
                }
            });
    }

    /// A thin line between two toolbars of a row or column.
    fn strip_separator(&self, ui: &mut egui::Ui, vertical: bool) {
        let z = self.look.sizes;
        let size = if vertical {
            egui::vec2(z.tool, STRIP_SEPARATOR)
        } else {
            egui::vec2(STRIP_SEPARATOR, z.tool)
        };
        let (rect, _) = ui.allocate_exact_size(size, egui::Sense::hover());
        let stroke = ui.visuals().widgets.noninteractive.bg_stroke;
        if vertical {
            ui.painter()
                .hline(rect.x_range().shrink(4.0), rect.center().y, stroke);
        } else {
            ui.painter()
                .vline(rect.center().x, rect.y_range().shrink(4.0), stroke);
        }
    }

    /// The toolbars of a row or column in `available` points: as many as
    /// fit, then the overflow button.
    fn strip(&mut self, ui: &mut egui::Ui, dock: Dock, bars: &[Toolbar], available: f32) {
        let lengths = bars.iter().map(|t| self.strip_length(t)).collect();
        let shown = plan_strip(&StripWidths {
            lengths,
            separator: STRIP_SEPARATOR,
            overflow: STRIP_OVERFLOW,
            available,
        });
        let vertical = dock.vertical();
        for (i, group) in bars[..shown].iter().enumerate() {
            if i > 0 {
                self.strip_separator(ui, vertical);
            }
            self.strip_toolbar(ui, group, dock);
        }
        if shown < bars.len() {
            if shown > 0 {
                self.strip_separator(ui, vertical);
            }
            self.strip_overflow(ui, dock, &bars[shown..]);
        }
    }

    fn bar_frame(ui: &egui::Ui) -> egui::Frame {
        egui::Frame::new()
            .fill(ui.visuals().window_fill().gamma_multiply(0.85))
            .corner_radius(10.0)
            .inner_margin(egui::Margin::same(FRAME_MARGIN as i8))
    }

    /// The bottom bar: a row of toolbars centred over the bottom of the 3D
    /// view (by default SELECT, FILTER and VIEW).
    pub(super) fn bottom_bar(&mut self, ctx: &egui::Context, view: egui::Rect) {
        let bars = self.session.dock_toolbars(Dock::Bottom);
        self.docking.frame.bottom = None;
        if bars.is_empty() {
            return;
        }
        let available = (view.width() - 2.0 * (BOTTOM_MARGIN + FRAME_MARGIN)).max(0.0);
        let area = egui::Area::new(egui::Id::unique("navigation_bar"))
            .pivot(egui::Align2::CENTER_BOTTOM)
            .fixed_pos(view.center_bottom() + egui::vec2(0.0, -BOTTOM_MARGIN))
            .constrain_to(view)
            .show(ctx, |ui| {
                Self::bar_frame(ui).show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing = egui::Vec2::ZERO;
                        self.strip(ui, Dock::Bottom, &bars, available);
                    });
                });
            });
        self.docking.frame.bottom = Some(area.response.rect);
    }

    /// A side dock as a panel at the left or right of the 3D view (so the
    /// view, the tree, the compass and the dialogs keep clear of it); nothing
    /// when it holds no visible toolbar.
    pub(super) fn side_dock(&mut self, ui: &mut egui::Ui, dock: Dock) {
        let z = self.look.sizes;
        let bars = self.session.dock_toolbars(dock);
        let slot = match dock {
            Dock::Left => &mut self.docking.frame.left,
            _ => &mut self.docking.frame.right,
        };
        *slot = None;
        if bars.is_empty() {
            return;
        }
        let panel = match dock {
            Dock::Left => egui::Panel::left("dock_left"),
            _ => egui::Panel::right("dock_right"),
        };
        let frame = egui::Frame::side_top_panel(ui.style())
            .inner_margin(egui::Margin::same(FRAME_MARGIN as i8));
        let resp = panel
            .exact_size(SIDE_WIDTH + z.tool - TOOL_SIZE)
            .resizable(false)
            .frame(frame)
            .show(ui, |ui| {
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing = egui::Vec2::ZERO;
                    let available = ui.available_height();
                    self.strip(ui, dock, &bars, available);
                });
            });
        let rect = resp.response.rect;
        match dock {
            Dock::Left => self.docking.frame.left = Some(rect),
            _ => self.docking.frame.right = Some(rect),
        }
    }

    /// The floating toolbars: each a small window over the 3D view at its
    /// stored position (kept inside the view, and back at its place when
    /// there is room again).
    pub(super) fn floating_toolbars(&mut self, ctx: &egui::Context, view: egui::Rect) {
        let Some(docks) = self
            .session
            .toolbar_docks()
            .into_iter()
            .find(|d| d.dock == Dock::Floating)
        else {
            return;
        };
        if !docks.shown {
            return;
        }
        for t in docks.toolbars.iter().filter(|t| t.shown) {
            let group = t.toolbar;
            let at = origin(view, &self.docking.frame) + egui::vec2(t.at[0] as f32, t.at[1] as f32);
            let available = (view.width() - 2.0 * FRAME_MARGIN).max(0.0);
            egui::Area::new(egui::Id::unique(("floating_toolbar", group.name)))
                .fixed_pos(at)
                .constrain_to(view)
                .show(ctx, |ui| {
                    Self::bar_frame(ui).show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing = egui::Vec2::ZERO;
                            self.strip(ui, Dock::Floating, std::slice::from_ref(&group), available);
                        });
                    });
                });
        }
    }

    /// While a toolbar is dragged: the drop highlight with its insertion
    /// mark; on release the toolbar goes there. Esc or a release outside the
    /// window's docks and view cancels.
    pub(super) fn toolbar_drag(&mut self, ctx: &egui::Context, view: egui::Rect) {
        let Some(drag) = self.docking.drag else {
            return;
        };
        let (pointer, down, released, esc) = ctx.input(|i| {
            (
                i.pointer.latest_pos(),
                i.pointer.primary_down(),
                i.pointer.primary_released(),
                i.key_pressed(egui::Key::Escape),
            )
        });
        if esc || (!down && !released) {
            self.docking.drag = None;
            return;
        }
        let zones = Zones::new(view, &self.docking.frame);
        let order: Vec<(Dock, Vec<&'static str>)> = self
            .session
            .toolbar_docks()
            .into_iter()
            .map(|d| {
                let names = d
                    .toolbars
                    .iter()
                    .map(|t| t.toolbar.name)
                    .filter(|n| *n != drag.name)
                    .collect();
                (d.dock, names)
            })
            .collect();
        let target =
            pointer.and_then(|p| drop_target(p, &zones, &order, &self.docking.frame.bars, &drag));
        if released {
            self.docking.drag = None;
            if let Some(t) = target {
                self.session.move_toolbar(drag.name, t.dock, t.index, t.at);
            }
            return;
        }
        ctx.set_cursor_icon(egui::CursorIcon::Grabbing);
        let painter = ctx.layer_painter(egui::LayerId::new(
            egui::Order::Tooltip,
            egui::Id::unique("toolbar_drop"),
        ));
        if let Some(p) = pointer {
            self.paint_drag_ghost(&painter, &drag, p);
        }
        if let Some(t) = target {
            let accent = icons::accent(ctx.global_style().visuals.dark_mode);
            if t.dock == Dock::Floating {
                painter.rect_filled(t.mark, 6.0, accent.gamma_multiply(0.18));
                painter.rect_stroke(
                    t.mark,
                    6.0,
                    egui::Stroke::new(1.5, accent),
                    egui::StrokeKind::Inside,
                );
            } else {
                painter.rect_filled(t.zone, 4.0, accent.gamma_multiply(0.12));
                painter.rect_stroke(
                    t.zone,
                    4.0,
                    egui::Stroke::new(1.5, accent),
                    egui::StrokeKind::Inside,
                );
                painter.rect_filled(t.mark, 1.0, accent);
            }
        }
        ctx.request_repaint();
    }

    /// A translucent ghost of the dragged toolbar under the pointer, held
    /// where it was grabbed: its frame and its icons.
    fn paint_drag_ghost(&self, painter: &egui::Painter, drag: &Drag, pointer: egui::Pos2) {
        let z = self.look.sizes;
        let Some(group) = self.toolbar_named(drag.name) else {
            return;
        };
        let items = self.strip_items(&group);
        // A row of icons as outside the ribbon, whatever its shape was.
        let rect = egui::Rect::from_min_size(pointer - drag.grab, drag.size);
        let fill = painter.ctx().global_style().visuals.window_fill;
        let accent = icons::accent(painter.ctx().global_style().visuals.dark_mode);
        painter.rect_filled(rect, 6.0, fill.gamma_multiply(0.6));
        painter.rect_stroke(
            rect,
            6.0,
            egui::Stroke::new(1.0, accent.gamma_multiply(0.7)),
            egui::StrokeKind::Inside,
        );
        let fg = painter
            .ctx()
            .global_style()
            .visuals
            .text_color()
            .gamma_multiply(0.6);
        let mut x = rect.min.x + FRAME_MARGIN + GRIP;
        for item in items {
            let id = match item {
                Item::Single(id) => id,
                Item::Family(f) => self.session.ribbon.current(f),
            };
            let icon = egui::Rect::from_min_size(
                egui::pos2(x, rect.min.y + FRAME_MARGIN),
                egui::vec2(z.tool, z.tool),
            )
            .shrink(4.0);
            icons::paint(id, painter, icon, fg, true);
            x += z.tool + STRIP_GAP;
        }
    }

    /// View > Toolbars: a check box per toolbar of the current workbench
    /// (greyed for the one a workbench cannot be without), the families of a
    /// ribbon group indented under it, one per dock that can be hidden, and
    /// Reset layout. The only place toolbars are shown and hidden (the Tools
    /// menu no longer repeats it). Ticking keeps the menu open.
    pub(super) fn toolbars_menu(&mut self, ui: &mut egui::Ui) {
        let lang = self.session.lang;
        let config = egui::containers::menu::MenuConfig::new()
            .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside);
        egui::containers::menu::SubMenuButton::new(tr(lang, "menu_toolbars"))
            .config(config)
            .ui(ui, |ui| {
                let wb = self.session.cx.workbench;
                let entries = self.session.ribbon_entries();
                for t in self.session.ribbon.layout().toolbars(wb) {
                    let entry = entries.iter().find(|e| e.group == t.name);
                    let mut shown = self.session.ribbon.group_shown(wb, &t);
                    let row = egui::Checkbox::new(&mut shown, self.session.bar_title(t.name));
                    let protected = entry.is_some_and(|e| e.protected);
                    if ui.add_enabled(!protected, row).changed() {
                        self.session.set_toolbar_shown(t.name, shown);
                    }
                    for (family, on) in entry.map(|e| e.families.clone()).unwrap_or_default() {
                        let mut on = on;
                        ui.horizontal(|ui| {
                            ui.add_space(ui.spacing().indent);
                            let row = egui::Checkbox::new(&mut on, tr(lang, family));
                            if ui.add_enabled(shown, row).changed() {
                                self.session.set_ribbon_family(family, on);
                            }
                        });
                    }
                }
                ui.separator();
                for d in self.session.toolbar_docks() {
                    if !d.dock.hideable() {
                        continue;
                    }
                    let mut shown = d.shown;
                    if ui.checkbox(&mut shown, tr(lang, d.dock.label())).changed() {
                        self.session.set_dock_shown(d.dock, shown);
                    }
                }
                ui.separator();
                let default = self.session.ribbon.layout().is_default(wb)
                    && self.session.ribbon_entries().iter().all(|e| e.shown);
                let reset = egui::Button::new(tr(lang, "toolbars_reset"));
                if ui.add_enabled(!default, reset).clicked() {
                    self.session.reset_toolbar_layout();
                }
            });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(x: f32, y: f32, w: f32, h: f32) -> egui::Rect {
        egui::Rect::from_min_size(egui::pos2(x, y), egui::vec2(w, h))
    }

    type Order = Vec<(Dock, Vec<&'static str>)>;
    type Bars = Vec<(Dock, &'static str, egui::Rect)>;

    fn setup() -> (Zones, Order, Bars) {
        let view = rect(0.0, 120.0, 1280.0, 600.0);
        let frame = DockFrame {
            ribbon: Some(rect(0.0, 50.0, 1280.0, 70.0)),
            bottom: Some(rect(300.0, 670.0, 680.0, 40.0)),
            left: None,
            right: None,
            bars: vec![],
        };
        let order = vec![
            (Dock::Ribbon, vec!["a", "b", "c"]),
            (Dock::Bottom, vec!["s", "f", "v"]),
            (Dock::Left, vec![]),
            (Dock::Right, vec![]),
            (Dock::Floating, vec![]),
        ];
        let bars = vec![
            (Dock::Ribbon, "a", rect(100.0, 55.0, 100.0, 60.0)),
            (Dock::Ribbon, "b", rect(220.0, 55.0, 100.0, 60.0)),
            (Dock::Ribbon, "c", rect(340.0, 55.0, 100.0, 60.0)),
            (Dock::Bottom, "s", rect(306.0, 676.0, 90.0, 30.0)),
            (Dock::Bottom, "f", rect(405.0, 676.0, 150.0, 30.0)),
            (Dock::Bottom, "v", rect(564.0, 676.0, 400.0, 30.0)),
        ];
        (Zones::new(view, &frame), order, bars)
    }

    fn drag(name: &'static str) -> Drag {
        Drag {
            name,
            grab: egui::vec2(10.0, 5.0),
            size: egui::vec2(100.0, 30.0),
        }
    }

    #[test]
    fn a_drop_in_a_dock_inserts_at_the_pointer() {
        let (zones, order, bars) = setup();
        // Between "b" and "c" in the ribbon (dragging "s" from the bottom).
        let t = drop_target(egui::pos2(335.0, 80.0), &zones, &order, &bars, &drag("s")).unwrap();
        assert_eq!((t.dock, t.index), (Dock::Ribbon, 2));
        assert!(t.mark.center().x > 320.0 && t.mark.center().x < 340.0);
        // Before everything, after everything.
        let first = drop_target(egui::pos2(20.0, 80.0), &zones, &order, &bars, &drag("s")).unwrap();
        assert_eq!(first.index, 0);
        let last = drop_target(egui::pos2(900.0, 80.0), &zones, &order, &bars, &drag("s")).unwrap();
        assert_eq!(last.index, 3);
        // Within its own dock the dragged toolbar does not count: "a" dropped
        // after "b" goes to index 1 of ["b", "c"].
        let mut order_a = order.clone();
        order_a[0].1.retain(|n| *n != "a");
        let t = drop_target(egui::pos2(330.0, 80.0), &zones, &order_a, &bars, &drag("a")).unwrap();
        assert_eq!((t.dock, t.index), (Dock::Ribbon, 1));
        // The bottom bar and a band along the bottom of the view.
        let t = drop_target(egui::pos2(400.0, 690.0), &zones, &order, &bars, &drag("a")).unwrap();
        assert_eq!((t.dock, t.index), (Dock::Bottom, 1));
        let t = drop_target(egui::pos2(1200.0, 700.0), &zones, &order, &bars, &drag("a")).unwrap();
        assert_eq!((t.dock, t.index), (Dock::Bottom, 3));
    }

    #[test]
    fn a_bar_is_held_where_it_was_grabbed() {
        let size = egui::vec2(200.0, 42.0);
        // By the name of a group, lower than the bar is high.
        let at = hold(Dock::Ribbon, egui::vec2(50.0, 66.0), size);
        assert_eq!(at, egui::vec2(50.0, 38.0));
        // By a grip: the frame lies around the row.
        let at = hold(Dock::Floating, egui::vec2(4.0, 15.0), size);
        assert_eq!(at, egui::vec2(10.0, 21.0));
        let at = hold(Dock::Left, egui::vec2(15.0, 4.0), size);
        assert_eq!(at, egui::vec2(10.0, 21.0));
    }

    #[test]
    fn empty_side_docks_take_a_drop_near_the_edge_and_the_view_floats() {
        let (zones, order, bars) = setup();
        let t = drop_target(egui::pos2(1270.0, 300.0), &zones, &order, &bars, &drag("a")).unwrap();
        assert_eq!((t.dock, t.index), (Dock::Right, 0));
        let t = drop_target(egui::pos2(10.0, 300.0), &zones, &order, &bars, &drag("a")).unwrap();
        assert_eq!(t.dock, Dock::Left);
        // Away from every dock: floating where the toolbar's corner lands.
        let t = drop_target(egui::pos2(600.0, 400.0), &zones, &order, &bars, &drag("a")).unwrap();
        assert_eq!(t.dock, Dock::Floating);
        assert_eq!(t.at, [590, 275]);
        assert_eq!(t.mark.size(), egui::vec2(100.0, 30.0));
        // Near the side dock's band the bar would reach out of the view: the
        // mark shows where it will stand.
        let t = drop_target(egui::pos2(1200.0, 124.0), &zones, &order, &bars, &drag("a")).unwrap();
        assert_eq!(t.at, [1180, 0]);
        assert_eq!(t.mark, rect(1180.0, 120.0, 100.0, 30.0));
        // A side dock takes room at the left: the place still counts from
        // the window's edge.
        let narrower = Zones {
            view: rect(40.0, 120.0, 1240.0, 600.0),
            ..zones
        };
        let t = drop_target(
            egui::pos2(600.0, 400.0),
            &narrower,
            &order,
            &bars,
            &drag("a"),
        );
        assert_eq!(t.unwrap().at, [590, 275]);
        // Outside the view and the docks (the status bar): nothing.
        assert!(drop_target(egui::pos2(600.0, 790.0), &zones, &order, &bars, &drag("a")).is_none());
    }
}
