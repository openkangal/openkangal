// SPDX-License-Identifier: AGPL-3.0-or-later
//! One command button of the ribbon and menus, with its family flyout.

use super::*;

/// Columns of a palette of `n` toggles in the ribbon (two rows).
/// The width of a group's large buttons (`large_width`) and `small` small
/// buttons beside them in columns of `PALETTE_ROWS`.
pub(super) fn small_icons_width(z: look::Sizes, large_width: f32, small: usize) -> f32 {
    if small == 0 {
        return large_width;
    }
    let columns = small.div_ceil(PALETTE_ROWS) as f32;
    let gap = if large_width > 0.0 { RIBBON_GAP } else { 0.0 };
    large_width + gap + columns * z.small + (columns - 1.0) * RIBBON_GAP
}

pub(super) fn palette_columns(n: usize) -> usize {
    n.div_ceil(PALETTE_ROWS).max(1)
}

/// Width of a palette of `n` toggles in the ribbon.
pub(super) fn palette_width(z: look::Sizes, n: usize) -> f32 {
    let columns = palette_columns(n) as f32;
    columns * z.small + (columns - 1.0) * RIBBON_GAP
}

/// The accessible name of the arrow part of a family button.
pub(crate) fn family_arrow_label(lang: kangal_core::i18n::Lang, family: &Family) -> String {
    format!(
        "{}: {}",
        tr(lang, family.name),
        tr(lang, "ribbon_family_open")
    )
}

impl App {
    /// A button (or menu entry) that starts a command.
    pub(super) fn command(&mut self, ui: &mut egui::Ui, id: &str) -> egui::Response {
        self.command_entry(ui, id, true)
    }

    /// A command as a text button; a menu entry shows its shortcut (the
    /// effective one, the user's bindings included) at the right.
    fn command_entry(&mut self, ui: &mut egui::Ui, id: &str, menu: bool) -> egui::Response {
        let lang = self.session.lang;
        let active = self.session.active_id() == Some(id) || self.session.checked(id) == Some(true);
        let mut button = egui::Button::new(self.session.command_name(id)).selected(active);
        if let Some(keys) = menu.then(|| self.session.shortcut_label(id)).flatten() {
            button = button.shortcut_text(keys);
        }
        let enabled = self.session.enabled(id);
        let resp = ui.add_enabled(enabled, button);
        // A greyed-out command says why, where there is a reason to tell.
        let resp = match self.session.disabled_reason(id).filter(|_| !enabled) {
            Some(why) => resp.on_disabled_hover_text(tr(lang, why)),
            None => resp,
        };
        let resp = self.tool_tip(resp, id);
        self.invoke(&resp, id);
        resp
    }

    /// A click on a command's button runs it; a double-click makes it repeat
    /// (sticky) until Esc or another command.
    pub(super) fn invoke(&mut self, resp: &egui::Response, id: &str) {
        if resp.double_clicked() || resp.triple_clicked() {
            let own = id.to_owned();
            self.event(super::long_ops::Kind::Command, id, move |ws| {
                ws.run_sticky(&own);
            });
        } else if resp.clicked() {
            self.run_command(id);
        }
    }

    /// A toolbar button: the command's icon, with its name (and shortcut) as
    /// tooltip and as accessible label. Commands without an icon get text.
    pub(super) fn tool(&mut self, ui: &mut egui::Ui, id: &str) {
        let z = self.look.sizes;
        self.tool_sized(ui, id, z.tool, z.icon);
    }

    pub(super) fn tool_sized(&mut self, ui: &mut egui::Ui, id: &str, size: f32, icon: f32) {
        self.tool_button(ui, id, None, size, icon);
    }

    /// A large button for command `id`; with a family it is the family's
    /// button: `id` is the command shown, the icon is highlighted while any
    /// command of the family runs, and (except for a mode family) a small arrow
    /// part opens the flyout.
    pub(super) fn tool_button(
        &mut self,
        ui: &mut egui::Ui,
        id: &str,
        family: Option<&'static Family>,
        size: f32,
        icon: f32,
    ) {
        let z = self.look.sizes;
        let members: &[&str] = family.map_or(std::slice::from_ref(&id), |f| f.commands);
        let label = self.session.command_name(id).to_owned();
        // A large button of the ribbon has its name under it when wanted.
        let large = size == z.large && z.caption > 0.0;
        let space = match large {
            true => egui::vec2(z.large_width, z.row()),
            false => egui::vec2(size, size),
        };
        let enabled = self.session.enabled(id);
        let running = self.session.active_id();
        let active =
            running.is_some_and(|r| members.contains(&r)) || self.session.checked(id) == Some(true);
        let sticky = self.session.sticky().is_some_and(|s| members.contains(&s));
        let sense = if enabled {
            egui::Sense::click()
        } else {
            egui::Sense::hover()
        };
        let (rect, resp) = ui.allocate_exact_size(space, sense);
        resp.widget_info(|| {
            egui::WidgetInfo::selected(egui::Role::Button, enabled, active, &label)
        });
        if ui.is_rect_visible(rect) {
            let visuals = ui.style().interact_selectable(&resp, active);
            let accent = icons::accent(ui.visuals().dark_mode);
            // Small buttons sit in a grid: every one has its frame, filled
            // while pressed, so a pressed and an unpressed one read alike.
            let small = size == z.small;
            if active || (enabled && resp.hovered()) {
                ui.painter().rect_filled(rect, 4.0, visuals.weak_bg_fill);
            }
            if small {
                let stroke = if active {
                    egui::Stroke::new(1.0, accent)
                } else {
                    ui.visuals().widgets.noninteractive.bg_stroke
                };
                ui.painter()
                    .rect_stroke(rect, 4.0, stroke, egui::StrokeKind::Inside);
            }
            let fg = ui.visuals().text_color();
            let square = egui::Rect::from_center_size(
                rect.center() - egui::vec2(0.0, (rect.height() - size) / 2.0),
                egui::vec2(size, size),
            );
            command_icon::paint(ui, id, &label, icons::inset(square, icon), fg, enabled);
            if large {
                command_icon::caption(ui, rect, z.caption, &label, fg, enabled);
            }
            if sticky {
                // Repeating until Esc: an outline and a mark in the corner.
                ui.painter().rect_stroke(
                    rect,
                    4.0,
                    egui::Stroke::new(1.5, accent),
                    egui::StrokeKind::Inside,
                );
                ui.painter()
                    .circle_filled(rect.right_top() + egui::vec2(-5.0, 5.0), 3.0, accent);
            }
        }
        let resp = self.tool_tip(resp, id);
        // Press and hold on a family button opens its flyout, as the arrow
        // does; releasing then does not run the command.
        // Mode families (Rectangle, Circle, Arc, Measure) have no flyout: the
        // button starts the tool in its last used mode, the mode is chosen in
        // the tool's own window.
        let flyout = family.filter(|f| !mode_families().contains(&f.name));
        let held = flyout.is_some_and(|f| self.hold_opens_flyout(ui, &resp, f));
        if !held {
            self.invoke(&resp, id);
        }
        if let Some(family) = flyout {
            self.family_arrow(ui, rect, family);
        }
    }

    /// Opens the flyout of `family` when its button has been pressed for
    /// `FLYOUT_HOLD` seconds. True from then until the press is released
    /// (the release is not a click on the command).
    fn hold_opens_flyout(
        &mut self,
        ui: &egui::Ui,
        resp: &egui::Response,
        family: &'static Family,
    ) -> bool {
        let fired = resp.id.with("flyout_hold");
        let was: bool = ui.data(|d| d.get_temp(fired)).unwrap_or(false);
        if resp.is_pointer_button_down_on() {
            if was {
                return true;
            }
            let start = ui.input(|i| i.pointer.press_start_time());
            let now = ui.input(|i| i.time);
            if let Some(start) = start {
                let left = FLYOUT_HOLD - (now - start);
                if left <= 0.0 {
                    let arrow = ui.make_persistent_id(("family_arrow", family.name));
                    egui::Popup::open_id(ui.ctx(), arrow.with("popup"));
                    ui.data_mut(|d| d.insert_temp(fired, true));
                    return true;
                }
                ui.ctx()
                    .request_repaint_after(std::time::Duration::from_secs_f64(left));
            }
            false
        } else {
            ui.data_mut(|d| d.insert_temp(fired, false));
            was
        }
    }

    /// The arrow part of a family button, in its lower right corner: it opens
    /// a flyout listing the family's commands with icon and name; choosing
    /// one runs it, and the button shows it from then on.
    fn family_arrow(&mut self, ui: &mut egui::Ui, button: egui::Rect, family: &'static Family) {
        let z = self.look.sizes;
        let lang = self.session.lang;
        // A small button (columns beside the large ones) has a smaller part.
        let scale = if button.width() <= z.small { 0.6 } else { 1.0 };
        let part = egui::Rect::from_min_max(
            button.right_bottom() - FAMILY_ARROW_PART * scale,
            button.right_bottom(),
        );
        let label = family_arrow_label(lang, family);
        let resp = ui.interact(
            part,
            ui.make_persistent_id(("family_arrow", family.name)),
            egui::Sense::click(),
        );
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &label));
        if ui.is_rect_visible(part) {
            let color = ui.visuals().text_color();
            if resp.hovered() {
                let fill = ui.visuals().widgets.hovered.weak_bg_fill;
                ui.painter().rect_filled(part, 3.0, fill);
            }
            let c = part.center() + egui::vec2(1.0, 1.0) * scale;
            ui.painter().add(egui::Shape::convex_polygon(
                vec![
                    c + egui::vec2(-3.5, -2.0) * scale,
                    c + egui::vec2(3.5, -2.0) * scale,
                    c + egui::vec2(0.0, 2.5) * scale,
                ],
                color,
                egui::Stroke::NONE,
            ));
        }
        let resp = resp.on_hover_text(&label);
        if resp.hovered() {
            // F2 over the arrow: the library entry of the current command.
            let current = self.session.ribbon.current(family);
            self.note_hovered_tool(current);
        }
        egui::Popup::menu(&resp)
            .close_behavior(egui::PopupCloseBehavior::CloseOnClick)
            .show(|ui| {
                let current = self.session.ribbon.current(family);
                for id in family.commands {
                    self.flyout_entry(ui, id, *id == current);
                }
            });
    }

    /// A row of a family's flyout: the command's icon and name.
    fn flyout_entry(&mut self, ui: &mut egui::Ui, id: &'static str, current: bool) {
        let enabled = self.session.enabled(id);
        let icon = egui::Atom::paint(egui::vec2(20.0, 20.0), move |ui, args| {
            icons::paint(
                id,
                ui.painter(),
                icons::inset(args.rect, 18.0),
                args.fallback_text_color,
                enabled,
            );
        });
        let button = egui::Button::new((icon, self.session.command_name(id))).selected(current);
        let resp = ui.add_enabled(enabled, button);
        let resp = self.tool_tip(resp, id);
        self.invoke(&resp, id);
    }
}
