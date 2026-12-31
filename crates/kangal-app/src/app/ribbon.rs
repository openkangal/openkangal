// SPDX-License-Identifier: AGPL-3.0-or-later
//! The ribbon: group widths, group menus, palettes and the overflow button.

use super::*;

impl App {
    /// The width of `text` in the given text style.
    pub(super) fn text_width(ui: &egui::Ui, text: &str, style: egui::TextStyle) -> f32 {
        let font = style.resolve(ui.style());
        let color = ui.visuals().text_color();
        ui.painter()
            .layout_no_wrap(text.to_owned(), font, color)
            .size()
            .x
    }

    /// Width of a group's name button: text, arrow and padding.
    fn group_name_width(ui: &egui::Ui, text: &str, small: bool) -> f32 {
        let style = if small {
            egui::TextStyle::Small
        } else {
            egui::TextStyle::Body
        };
        Self::text_width(ui, text, style)
            + ARROW_SIZE.x
            + ui.spacing().icon_spacing
            + 2.0 * ui.spacing().button_padding.x
            + 2.0
    }

    /// Width of `n` large buttons side by side.
    fn group_icons_width(z: look::Sizes, n: usize) -> f32 {
        let n = n as f32;
        n * z.large_width + (n - 1.0).max(0.0) * RIBBON_GAP
    }

    /// What decides a group's width: its name in both forms and its pins.
    fn group_widths(&self, ui: &egui::Ui, group: &Toolbar) -> GroupWidths {
        let z = self.look.sizes;
        let name = self.session.bar_title(group.name);
        GroupWidths {
            name: Self::group_name_width(ui, &name, true),
            compact: Self::group_name_width(ui, &name, false),
            // A compact palette is one slot of fixed width, not a row of buttons.
            pinned: if group.palette.is_empty() {
                self.session.ribbon_pinned(group).len()
            } else {
                1
            },
            small: if group.palette.is_empty() {
                self.session.ribbon_small(group).len()
            } else {
                0
            },
            fixed: (!group.palette.is_empty()).then(|| palette_width(z, group.palette.len())),
        }
    }

    /// The button with a group's name and a down arrow; it opens a menu of all
    /// the group's commands by name, and dragging it moves the toolbar.
    fn group_menu(
        &mut self,
        ui: &mut egui::Ui,
        group: &Toolbar,
        size: egui::Vec2,
        small: bool,
    ) -> egui::Response {
        let text = self.session.bar_title(group.name);
        let text = if small {
            RichText::new(text).small()
        } else {
            RichText::new(text)
        };
        let arrow = egui::Atom::paint(ARROW_SIZE, |ui, args| {
            let r = args.rect;
            ui.painter().add(egui::Shape::convex_polygon(
                vec![
                    r.left_top(),
                    r.right_top(),
                    egui::pos2(r.center().x, r.bottom()),
                ],
                args.fallback_text_color,
                egui::Stroke::NONE,
            ));
        });
        // A click opens the menu; a drag (after a few points) moves the toolbar.
        let button = egui::Button::new((text, arrow))
            .frame_when_inactive(false)
            .min_size(size)
            .sense(egui::Sense::click_and_drag());
        // Ticking a pin keeps the menu open; a command closes it (pin_entries).
        let config = egui::containers::menu::MenuConfig::new()
            .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside);
        egui::containers::menu::MenuButton::from_button(button)
            .config(config)
            .ui(ui, |ui| self.pin_entries(ui, group))
            .0
    }

    /// One group of the ribbon: the first `large` of its pinned items (a
    /// command, or a family with its arrow) as large icons, then the first
    /// `small` of its small items as small icons in columns of two (ADR-0006),
    /// and under them the group's name, which opens a menu of all its
    /// commands by name. With neither (narrow window) only the name. A
    /// compact group draws its palette of small toggles in place of the icons.
    pub(super) fn ribbon_group(
        &mut self,
        ui: &mut egui::Ui,
        group: &Toolbar,
        large: usize,
        small: usize,
    ) {
        let z = self.look.sizes;
        let palette = !group.palette.is_empty();
        let pinned = self.session.ribbon_pinned(group);
        let small_items = self.session.ribbon_small(group);
        let large = large.min(if palette { 1 } else { pinned.len() });
        let small = if palette {
            0
        } else {
            small.min(small_items.len())
        };
        let compact = large == 0 && small == 0;
        let large_width = Self::group_icons_width(z, large);
        let icons_width = if palette {
            palette_width(z, group.palette.len())
        } else {
            small_icons_width(z, large_width, small)
        };
        let width = {
            let w = self.group_widths(ui, group);
            if compact {
                w.compact
            } else {
                w.name.max(icons_width)
            }
        };
        let bar = egui::Rect::from_min_size(ui.cursor().min, egui::vec2(width, z.group()));
        self.docking
            .frame
            .bars
            .push((Dock::Ribbon, group.name, bar));
        ui.allocate_ui_with_layout(
            egui::vec2(width, z.group()),
            egui::Layout::top_down(egui::Align::Min),
            |ui| {
                ui.spacing_mut().item_spacing = egui::vec2(RIBBON_GAP, RIBBON_GAP);
                if compact {
                    ui.add_space((z.group() - COMPACT_NAME_HEIGHT) / 2.0);
                    let size = egui::vec2(width, COMPACT_NAME_HEIGHT);
                    let handle = self.group_menu(ui, group, size, false);
                    self.toolbar_handle(&handle, group.name, bar);
                    return;
                }
                // The icons, centred over the name.
                let origin = ui.cursor().min;
                let row = egui::Rect::from_min_size(
                    egui::pos2(origin.x + (width - icons_width) / 2.0, origin.y),
                    egui::vec2(icons_width, z.row()),
                );
                if palette {
                    self.palette_rows(ui, group, row);
                } else {
                    // One scope for all icons, so the name below follows
                    // the row once, however many buttons it holds.
                    let outer = egui::UiBuilder::new()
                        .max_rect(row)
                        .layout(egui::Layout::left_to_right(egui::Align::Center));
                    ui.scope_builder(outer, |ui| {
                        let large_row =
                            egui::Rect::from_min_size(row.min, egui::vec2(large_width, z.row()));
                        let builder = egui::UiBuilder::new()
                            .max_rect(large_row)
                            .layout(egui::Layout::left_to_right(egui::Align::Center));
                        ui.scope_builder(builder, |ui| {
                            ui.spacing_mut().item_spacing.x = RIBBON_GAP;
                            for item in pinned.iter().take(large) {
                                self.ribbon_item(ui, item, z.large, z.large_icon);
                            }
                        });
                        let gap = if large > 0 { RIBBON_GAP } else { 0.0 };
                        let origin = row.min + egui::vec2(large_width + gap, 0.0);
                        self.small_columns(ui, &small_items[..small], origin);
                    });
                }

                let handle = self.group_menu(ui, group, egui::vec2(width, NAME_HEIGHT), true);
                self.toolbar_handle(&handle, group.name, bar);
            },
        );
    }

    /// A ribbon item as a button of `size`: a command, or a family's button
    /// showing its current command.
    fn ribbon_item(&mut self, ui: &mut egui::Ui, item: &Item, size: f32, icon: f32) {
        match item {
            Item::Single(id) => self.tool_sized(ui, id, size, icon),
            Item::Family(f) => {
                let current = self.session.ribbon.current(f);
                self.tool_button(ui, current, Some(f), size, icon);
            }
        }
    }

    /// The small buttons of a group from `origin`: columns of
    /// `PALETTE_ROWS`, filled top to bottom, together as high as a large
    /// button.
    fn small_columns(&mut self, ui: &mut egui::Ui, items: &[Item], origin: egui::Pos2) {
        let z = self.look.sizes;
        for (n, item) in items.iter().enumerate() {
            let (column, row) = (n / PALETTE_ROWS, n % PALETTE_ROWS);
            let at = origin
                + egui::vec2(
                    column as f32 * (z.small + RIBBON_GAP),
                    row as f32 * (z.small + RIBBON_GAP),
                );
            let rect = egui::Rect::from_min_size(at, egui::vec2(z.small, z.small));
            let builder = egui::UiBuilder::new()
                .max_rect(rect)
                .layout(egui::Layout::left_to_right(egui::Align::Center));
            ui.scope_builder(builder, |ui| {
                self.ribbon_item(ui, item, z.small, z.small_icon);
            });
        }
    }

    /// The compact palette: its toggles as small icon buttons in two rows,
    /// together as high as a large button.
    fn palette_rows(&mut self, ui: &mut egui::Ui, group: &Toolbar, area: egui::Rect) {
        let z = self.look.sizes;
        let columns = palette_columns(group.palette.len());
        for (n, ids) in group.palette.chunks(columns).enumerate() {
            let row = egui::Rect::from_min_size(
                area.min + egui::vec2(0.0, n as f32 * (z.small + RIBBON_GAP)),
                egui::vec2(area.width(), z.small),
            );
            let builder = egui::UiBuilder::new()
                .max_rect(row)
                .layout(egui::Layout::left_to_right(egui::Align::Center));
            ui.scope_builder(builder, |ui| {
                ui.spacing_mut().item_spacing.x = RIBBON_GAP;
                for id in ids {
                    self.tool_sized(ui, id, z.small, z.small_icon);
                }
            });
        }
    }

    /// A thin vertical line between ribbon sections.
    fn section_separator(z: look::Sizes, ui: &mut egui::Ui) {
        ui.add_space(SECTION_GAP);
        let (rect, _) =
            ui.allocate_exact_size(egui::vec2(1.0, z.group() * 0.8), egui::Sense::hover());
        let stroke = ui.visuals().widgets.noninteractive.bg_stroke;
        ui.painter().vline(rect.center().x, rect.y_range(), stroke);
        ui.add_space(SECTION_GAP);
    }

    /// The workbench's finish command as a prominent green button.
    fn finish_button(&mut self, ui: &mut egui::Ui, id: &str, width: f32) {
        let z = self.look.sizes;
        let text = RichText::new(tr(self.session.lang, id))
            .strong()
            .color(Color32::WHITE);
        // As high as a group, with the button centred in it (and its text in it).
        let layout = egui::Layout::left_to_right(egui::Align::Center);
        ui.allocate_ui_with_layout(egui::vec2(width, z.group()), layout, |ui| {
            let dark = ui.visuals().dark_mode;
            let widgets = &mut ui.visuals_mut().widgets;
            let green = |r, g, b| Color32::from_rgb(r, g, b);
            // White words need a deeper green beside a light ribbon.
            let [rest, under, down] = match dark {
                true => [green(38, 140, 78), green(52, 168, 96), green(28, 110, 60)],
                false => [green(22, 112, 58), green(26, 126, 66), green(16, 84, 44)],
            };
            widgets.inactive.weak_bg_fill = rest;
            widgets.hovered.weak_bg_fill = under;
            widgets.active.weak_bg_fill = down;
            let button = egui::Button::new(text)
                .corner_radius(6.0)
                .min_size(egui::vec2(width, z.large));
            if ui.add_enabled(self.session.enabled(id), button).clicked() {
                self.run_command(id);
            }
        });
    }

    /// The "more" button after the last group that fits: three painted dots; its
    /// menu lists the hidden groups as sub-menus with their commands.
    fn overflow_button(&mut self, ui: &mut egui::Ui, hidden: &[Toolbar]) {
        let z = self.look.sizes;
        let lang = self.session.lang;
        let label = tr(lang, "ribbon_more");
        // As high as a group; the button itself is centred in it.
        let (slot, _) =
            ui.allocate_exact_size(egui::vec2(OVERFLOW_WIDTH, z.group()), egui::Sense::hover());
        let rect = egui::Rect::from_center_size(
            slot.center(),
            egui::vec2(OVERFLOW_WIDTH, COMPACT_NAME_HEIGHT),
        );
        let resp = ui.interact(
            rect,
            ui.make_persistent_id("ribbon_more"),
            egui::Sense::click(),
        );
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, label));
        if resp.hovered() {
            let fill = ui.visuals().widgets.hovered.weak_bg_fill;
            ui.painter().rect_filled(rect, 4.0, fill);
        }
        let color = ui.visuals().text_color();
        for dx in [-6.0, 0.0, 6.0] {
            ui.painter()
                .circle_filled(rect.center() + egui::vec2(dx, 0.0), 1.8, color);
        }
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
            .show(|ui| {
                // In an analysis they are more than a screen is high.
                egui::ScrollArea::vertical().show(ui, |ui| {
                    for group in hidden {
                        ui.menu_button(self.session.bar_title(group.name), |ui| {
                            self.pin_entries(ui, group)
                        });
                    }
                });
            });
    }

    /// The ribbon: the workbench switcher at the left (workbench_switcher.rs,
    /// the only place a workbench or a tab of one is chosen), then the
    /// toolbars docked in the ribbon (by default the groups of the workbench
    /// shown); at the right end the workbench's finish button. When the
    /// window is too narrow the groups show fewer icons, then the groups that
    /// still do not fit move into an overflow menu (ribbon_plan.rs). The
    /// switcher and the finish button always stay (ADR-0006).
    pub(super) fn ribbon(&mut self, ui: &mut egui::Ui) {
        let z = self.look.sizes;
        let lang = self.session.lang;
        let wb = workbench(self.session.cx.workbench);
        // The toolbars docked in the ribbon that the user did not hide.
        // Loads the current case of an analysis cannot take go into the
        // overflow menu, so that those it can keep their buttons.
        let (aside, groups): (Vec<Toolbar>, Vec<Toolbar>) = (self.session.ribbon_layout())
            .into_iter()
            .partition(|g| self.session.ribbon_sets_aside(g));
        let separator = 2.0 * SECTION_GAP + 1.0;
        let chip = self.switcher_width(ui);
        let finish = wb.finish.map(|id| {
            Self::text_width(ui, tr(lang, id), egui::TextStyle::Body) + 2.0 * FINISH_PADDING + 4.0
        });
        let widths = |list: &[Toolbar]| -> Vec<GroupWidths> {
            list.iter().map(|g| self.group_widths(ui, g)).collect()
        };
        let plan = plan_ribbon(&RibbonWidths {
            chip,
            separator,
            finish: finish.unwrap_or(0.0),
            overflow: OVERFLOW_WIDTH,
            tool: z.large_width,
            gap: RIBBON_GAP,
            small_tool: z.small,
            small_rows: PALETTE_ROWS,
            groups: widths(&groups),
            always_more: !aside.is_empty(),
            available: ui.available_width(),
        });
        let shown = plan.shown.min(groups.len());

        ui.horizontal_top(|ui| {
            ui.set_min_height(z.group());
            ui.spacing_mut().item_spacing.x = 0.0;
            self.workbench_switcher(ui, chip, z.group());
            Self::section_separator(z, ui);
            ui.vertical(|ui| {
                let spacing_y = ui.spacing().item_spacing.y;
                ui.spacing_mut().item_spacing.y = 0.0;
                ui.horizontal_top(|ui| {
                    ui.spacing_mut().item_spacing.y = spacing_y;
                    ui.spacing_mut().item_spacing.x = 0.0;
                    ui.set_min_height(z.group());
                    for (i, group) in groups[..shown].iter().enumerate() {
                        self.ribbon_group(ui, group, plan.large[i], plan.small[i]);
                        Self::section_separator(z, ui);
                    }
                    let hidden = [&groups[shown..], &aside[..]].concat();
                    if !hidden.is_empty() {
                        self.overflow_button(ui, &hidden);
                        Self::section_separator(z, ui);
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Min), |ui| {
                        ui.spacing_mut().item_spacing.x = 0.0;
                        if let (Some(id), Some(width)) = (wb.finish, finish) {
                            self.finish_button(ui, id, width);
                        }
                    });
                });
            });
        });
    }
}
