// SPDX-License-Identifier: AGPL-3.0-or-later
//! The specification tree of a product (docs/design/assembly.md,
//! product-tree.md): the rows come from the workspace
//! (`Workspace::product_tree`), `product_lines` arranges them; this file
//! draws the lines and reports clicks. A click selects the component, a
//! double-click on an instance makes its document active, one on a
//! component of the product's own makes it the active product (underlined;
//! the top row makes the top active again), the contextual menu offers
//! Rename Instance and Delete. A part's own tree below its instance is
//! read-only; instances start collapsed. Folds and groups:
//! product_many.rs.

use super::App;
use eframe::egui::{self, Color32, RichText};
use kangal_core::doc::FeatureId;
use kangal_core::i18n::tr;
use kangal_core::product::{component_of, constraint_item, constraint_of, root_item, view_id};
use kangal_core::product_lines::{arrange, branches, keys, Ask, Branch, Line, What};
use kangal_core::workspace::assembly::{ProductRow, RowKind};
use std::collections::HashSet;

/// A tree of up to this many lines is drawn whole: the keyboard and whoever
/// reads the window without looking at it reach every line. A longer one is
/// drawn as far as it is in sight.
const ALL_DRAWN: usize = 200;
/// From this many components on the filter's box stands above the tree.
const MANY: usize = 40;

/// What a click on `row` selects.
pub(super) fn item_of(row: &ProductRow) -> Option<FeatureId> {
    match row.kind {
        RowKind::Constraint { id, .. } => Some(constraint_item(id)),
        RowKind::Kinematic { id, .. } => Some(constraint_item(id)),
        // The top row stands for the product itself: the target New Part
        // and the others wait for.
        RowKind::Product if row.depth == 0 => Some(root_item()),
        _ => row.component.map(|c| view_id(c, 0)),
    }
}

/// Does `row` stand for `item`, and not for a feature of it?
fn stands_for(row: &ProductRow, item: FeatureId) -> bool {
    let own = row.path.is_empty() && !matches!(row.kind, RowKind::Feature { .. });
    own && item_of(row) == Some(item)
}

/// The item of the row a selected id belongs to: a component for each of its
/// solids.
fn row_item(id: FeatureId) -> FeatureId {
    match constraint_of(id) {
        Some(_) => id,
        None if id == root_item() => id,
        None => view_id(component_of(id), 0),
    }
}

impl App {
    /// What `product_lines` asks of the window, given to `f`.
    fn asked<R>(&self, f: impl FnOnce(&Ask) -> R) -> R {
        let selected = self.session.cx.selected_features();
        let selected: HashSet<FeatureId> = selected.map(row_item).collect();
        let interface = self.session.interface();
        f(&Ask {
            look: interface.product_look(),
            lang: self.session.lang,
            remembered: &|key| self.collapsed.contains(&Some(FeatureId(key))),
            chosen: &|row| item_of(row).is_some_and(|id| selected.contains(&id)),
            typed: interface.tree_filter().unwrap_or(""),
        })
    }

    /// Remembers that `branch` is `open`.
    pub(super) fn set_branch(&mut self, branch: Branch, open: bool) {
        let shut = keys::closed(branch.key);
        for key in [branch.key, shut] {
            self.collapsed.remove(&Some(FeatureId(key)));
        }
        if open != branch.starts_open {
            let key = if open { branch.key } else { shut };
            self.collapsed.insert(Some(FeatureId(key)));
        }
    }

    /// Opens and closes the branches as the last tree command said
    /// (tree_view.rs).
    fn follow_product_action(&mut self, rows: &[ProductRow]) {
        let Some(action) = self.session.take_tree_action() else {
            return;
        };
        for (depth, branch) in self.asked(|ask| branches(rows, ask)) {
            self.set_branch(branch, action.opens(depth));
        }
    }

    /// The row to bring into sight, and whether into the middle: the one of
    /// Center Graph, whose branch opens, or what was selected since the last
    /// frame.
    fn product_target(&mut self, rows: &[ProductRow]) -> Option<(FeatureId, bool)> {
        let selected = self.session.cx.selected_features().next().map(row_item);
        let before = std::mem::replace(&mut self.tree_seen, selected);
        let Some(focus) = self.session.cx.tree_focus.take().map(row_item) else {
            let item = selected.filter(|_| selected != before)?;
            return Some((item, false));
        };
        let at = rows.iter().position(|r| stands_for(r, focus))?;
        let mut depth = rows[at].depth;
        for row in rows[..at].iter().rev() {
            if row.depth < depth {
                depth = row.depth;
                self.collapsed
                    .extend(keys::of_row(row).map(|k| Some(FeatureId(k))));
            }
        }
        Some((focus, true))
    }

    /// The tree of the active product.
    pub(super) fn product_tree(&mut self, ui: &mut egui::Ui) {
        let zoom = self.tree_scale();
        let (text_size, indent, box_size) = (14.0 * zoom, 18.0 * zoom, 11.0 * zoom);
        let additive = ui.input(crate::viewport::adds_to_selection);
        ui.spacing_mut().item_spacing.y = 2.0 * zoom;
        self.write_on_view(ui);
        // Edited inside another product: its row is above (in-context.md).
        self.context_row(ui, text_size);
        let rows = self.session.product_tree();
        self.tree_finder.many = rows.iter().filter(|r| r.names.is_some()).count() >= MANY;
        self.follow_product_action(&rows);
        let mut target = self.product_target(&rows);
        let lines = self.asked(|ask| arrange(&rows, ask));
        if lines.is_empty() {
            self.nothing_found(ui, text_size);
        }
        self.take_first_line(&rows, &lines);

        // Every line is as high as the one drawn last.
        let known = self.tree_room.line.filter(|l| l.0 == text_size);
        let mut height = known.map_or(ui.spacing().interact_size.y, |l| l.1);
        let sight = ui.clip_rect().y_range();
        for line in &lines {
            let sought = match (line.what, target) {
                (What::Row(i), Some((item, _))) => stands_for(&rows[i], item),
                _ => false,
            };
            let top = ui.cursor().top();
            let out_of_sight = top > sight.max || top + height < sight.min;
            if lines.len() > ALL_DRAWN && out_of_sight && !sought {
                ui.allocate_space(egui::vec2(0.0, height));
                continue;
            }
            let drawn = ui.horizontal(|ui| {
                self.branch_lines(ui, line.depth, indent, box_size);
                ui.add_space(line.depth as f32 * indent);
                self.product_toggle(ui, line.branch, box_size);
                match line.what {
                    What::Row(i) => self.product_row(ui, &rows[i], line, text_size, additive),
                    _ => self.many_row(ui, &rows, line, text_size),
                }
            });
            height = drawn.response.rect.height();
            self.tree_room.line = Some((text_size, height));
            if let Some((_, middle)) = target.take_if(|_| sought) {
                let align = middle.then_some(egui::Align::Center);
                drawn.response.scroll_to_me(align);
            }
        }
    }

    /// Enter in the filter's box: the first row found is selected.
    fn take_first_line(&mut self, rows: &[ProductRow], lines: &[Line]) {
        if !self.takes_first_found() {
            return;
        }
        let first = lines.iter().find(|l| l.found).map(|l| match l.what {
            What::Row(i) => i,
            _ => l.rows[0],
        });
        if let Some(item) = first.and_then(|i| item_of(&rows[i])) {
            self.session.click(item, false);
        }
    }

    /// The expand / collapse box of a line.
    fn product_toggle(&mut self, ui: &mut egui::Ui, branch: Option<Branch>, size: f32) {
        let sense = if branch.is_some() {
            egui::Sense::click()
        } else {
            egui::Sense::hover()
        };
        let (rect, resp) = ui.allocate_exact_size(egui::vec2(size, size), sense);
        let Some(branch) = branch else { return };
        let open = branch.open;
        let lang = self.session.lang;
        let label = tr(lang, if open { "collapse" } else { "expand" }).to_owned();
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &label));
        let stroke = egui::Stroke::new(1.0, ui.visuals().text_color());
        let painter = ui.painter();
        painter.rect_stroke(rect.shrink(1.0), 1.0, stroke, egui::StrokeKind::Inside);
        let m = rect.center();
        let arm = size * 0.25;
        painter.line_segment([m - egui::vec2(arm, 0.0), m + egui::vec2(arm, 0.0)], stroke);
        if !open {
            painter.line_segment([m - egui::vec2(0.0, arm), m + egui::vec2(0.0, arm)], stroke);
        }
        if resp.clicked() {
            self.set_branch(branch, !open);
        }
    }

    /// One row: icon and text; selectable when it stands for a component.
    fn product_row(
        &mut self,
        ui: &mut egui::Ui,
        row: &ProductRow,
        line: &Line,
        text_size: f32,
        additive: bool,
    ) {
        let icon = match row.kind {
            RowKind::Product => "new_product",
            RowKind::Part => crate::tree_icons::PART,
            RowKind::Component => "asm_new_component",
            RowKind::Constraints => "asm_coincidence",
            RowKind::Constraint { command, .. } => command,
            RowKind::Kinematic { icon, .. } => icon,
            RowKind::Feature { document, feature } => self
                .session
                .document(document)
                .and_then(|s| s.cx.doc.feature(feature))
                .map_or(crate::tree_icons::FALLBACK, |f| {
                    crate::tree_icons::icon_id(&f.kind)
                }),
        };
        let name = self.fitted(ui, &line.text, text_size);
        let mut text = RichText::new(&name.text).size(text_size);
        // The active product is underlined.
        if row.active {
            text = text.underline();
        }
        // A constraint row stands for the constraint (a selection of its
        // own); the others for their component.
        let constraint = match row.kind {
            RowKind::Constraint { id, state, .. } => Some((id, state)),
            RowKind::Kinematic { id, .. } => Some((id, "")),
            _ => None,
        };
        let root = row.depth == 0 && matches!(row.kind, RowKind::Product);
        let shown = item_of(row);
        let selected = match constraint {
            Some(_) => shown.is_some_and(|id| self.session.cx.is_selected(id)),
            None => {
                shown.is_some_and(|id| self.session.cx.involves(id))
                    && !matches!(row.kind, RowKind::Feature { .. })
            }
        };
        let state = constraint.map_or("", |(_, s)| s);
        let is_dim = matches!(row.kind, RowKind::Feature { .. }) || row.hidden;
        if row.depth == 0 {
            text = self.root_name(ui, text, selected);
        }
        if (is_dim || state == "inactive") && !selected {
            text = text.weak();
        }
        if row.problem.is_some() {
            text = text.color(crate::tree_icons::failed_text(self.tree_is_dark(ui)));
        }
        // A component whose document has a newer iteration in the vault.
        let newer = self.newer_of(row);
        // What a closed branch keeps back is told on its row.
        let marks = crate::tree_icons::Marks {
            failed: row.problem.is_some() || line.inside.failed > 0,
            deactivated: state == "inactive",
            to_update: state == "not_satisfied" || newer.is_some() || line.inside.waiting > 0,
            ..Default::default()
        };
        let fixed = row.fixed;
        let atom = egui::Atom::paint(egui::vec2(text_size, text_size), move |ui, args| {
            let fg = if selected {
                ui.visuals().selection.stroke.color
            } else {
                ui.visuals().text_color()
            };
            crate::tree_icons::paint(ui.painter(), args.rect, icon, fg, marks);
            // Fix Component: an anchor over the lower right of the icon.
            if fixed {
                paint_anchor(ui.painter(), args.rect, crate::ink::is_dark(fg));
            }
        });
        let resp = ui.add(egui::Button::selectable(selected, (atom, text)));
        let resp = match &row.names {
            Some(names) => {
                let resp = resp.accessible_name(&row.text);
                if name.is_cut() || names.short.is_some() {
                    resp.on_hover_text(format!("{}\n{}", names.part_number, names.instance))
                } else {
                    resp
                }
            }
            None => name.told(resp),
        };
        if row.depth == 0 {
            self.vault_label(ui, text_size);
        }
        if matches!(row.kind, RowKind::Constraints) {
            resp.context_menu(|ui| self.leave_out_constraints(ui));
        }
        let inside = self.inside_text(&line.inside);
        let lang = self.session.lang;
        let resp = match &row.problem {
            Some(problem) => resp.on_hover_text(problem),
            None if newer.is_some() => {
                let label = newer.unwrap_or_default();
                resp.on_hover_text(tr(lang, "vault_newer_revision").replace("{}", &label))
            }
            None if !inside.is_empty() => resp.on_hover_text(inside),
            None if row.fixed => resp.on_hover_text(tr(lang, "asm_fixed")),
            None if row.hidden => resp.on_hover_text(tr(lang, "asm_is_hidden")),
            None if row.flexible => resp.on_hover_text(tr(lang, "asm_is_flexible")),
            None if !state.is_empty() => {
                let mut hover = tr(lang, &format!("asm_state_{state}")).to_owned();
                let status = &self.session.cx.constraints.status;
                if let Some(r) = constraint
                    .and_then(|(id, _)| status.residual(id))
                    .filter(|_| state == "not_satisfied")
                {
                    hover += &format!(" ({r:.6})");
                }
                resp.on_hover_text(hover)
            }
            None => match row
                .component
                .and_then(|c| self.session.cx.constraints.status.dof(c))
            {
                Some(dof) => {
                    resp.on_hover_text(tr(lang, "asm_dof").replace("{}", &dof.to_string()))
                }
                None => resp,
            },
        };
        use super::long_ops::Kind::{Command, Value};
        if resp.double_clicked() || resp.triple_clicked() {
            if let Some(id) = shown.filter(|_| constraint.is_some()) {
                // Edit Constraint.
                let edit = match row.kind {
                    RowKind::Kinematic { edit, .. } => edit,
                    _ => "asm_constraint_edit",
                };
                self.event(Command, edit, move |ws| {
                    ws.click(id, false);
                    ws.run(edit);
                });
            } else if root {
                // The product at the top becomes the active one again.
                self.event(Command, "", |ws| {
                    ws.activate_product(None);
                });
            } else if let Some(c) = row.component {
                let path = row.path.clone();
                self.event(Command, "definition", move |ws| {
                    ws.open_inside(c, &path);
                });
            }
        } else if resp.clicked() && !self.pick_datum(row) {
            match shown {
                Some(id) => self.event(Value, "", move |ws| ws.click(id, additive)),
                None => self.event(Value, "", |ws| ws.click_empty()),
            }
        }
        if let Some(id) = shown.filter(|_| !root) {
            resp.context_menu(|ui| {
                if !self.session.cx.is_selected(id) && self.session.active_id().is_none() {
                    self.session.click(id, false);
                }
                let commands: &[&str] = if let RowKind::Kinematic { edit, .. } = row.kind {
                    match edit {
                        "asm_drill" => &["asm_drill", "delete"],
                        "asm_weld" => &["asm_weld", "asm_weld_list", "delete"],
                        "kin_joint_edit" => &["kin_joint_edit", "delete"],
                        "asm_row_edit" => &["asm_row_edit", "asm_update", "delete"],
                        "kin_analysis" => {
                            &["kin_analysis", "kin_simulation", "kin_fixed", "delete"]
                        }
                        "asm_clash" => &["asm_clash", "delete"],
                        "asm_sectioning" => &["asm_sectioning", "delete"],
                        _ => &["asm_taking_apart", "delete"],
                    }
                } else if constraint.is_some() {
                    &["asm_constraint_edit", "asm_constraint_toggle", "delete"]
                } else {
                    &[
                        "asm_rename",
                        "asm_fix",
                        "asm_flexible",
                        "asm_loading",
                        "compass_edit",
                        "asm_set_free",
                        "delete",
                    ]
                };
                for command in commands {
                    self.command(ui, command);
                }
                // On the row itself, whatever is selected: a component that
                // hides a face is put away while a constraint waits for it.
                if let Some(c) = row.component.filter(|_| constraint.is_none()) {
                    let label = tr(self.session.lang, "hide_show");
                    if ui.button(label).clicked() {
                        self.session.hide_show_components(&[c]);
                        ui.close();
                    }
                }
            });
        }
    }
}

impl App {
    /// A click on the row of a plane, axis or point of a part while a
    /// constraint waits for an element: that is picked. False otherwise.
    fn pick_datum(&mut self, row: &ProductRow) -> bool {
        row.element()
            .is_some_and(|element| self.session.pick_element(&element))
    }

    /// The row of the product a part is edited in, above the part's own
    /// tree (in-context.md): a double-click on it goes back to the
    /// product and Assembly Design. False when the part is not edited in
    /// context.
    pub(super) fn context_row(&mut self, ui: &mut egui::Ui, text_size: f32) -> bool {
        let Some(name) = self.session.context_name().map(str::to_owned) else {
            return false;
        };
        let lang = self.session.lang;
        ui.horizontal(|ui| {
            let atom = egui::Atom::paint(egui::vec2(text_size, text_size), move |ui, args| {
                crate::tree_icons::paint(
                    ui.painter(),
                    args.rect,
                    "new_product",
                    ui.visuals().text_color(),
                    crate::tree_icons::Marks::default(),
                );
            });
            let text = RichText::new(name).size(text_size).strong();
            let resp = ui
                .add(egui::Button::selectable(false, (atom, text)))
                .on_hover_text(tr(lang, "ctx_back_hint"));
            if resp.double_clicked() || resp.triple_clicked() {
                self.event(super::long_ops::Kind::Command, "", |ws| {
                    ws.leave_context();
                });
            }
        });
        true
    }
}

/// The anchor of a fixed component, in the lower right quarter of `rect`.
/// Its plate is deeper where the icon is drawn on a light ground.
pub(super) fn paint_anchor(painter: &egui::Painter, rect: egui::Rect, on_light: bool) {
    let color = Color32::from_rgb(90, 160, 240);
    let plate = if on_light { 220 } else { 140 };
    let size = rect.width() * 0.55;
    let r = egui::Rect::from_min_size(rect.max - egui::vec2(size, size), egui::vec2(size, size));
    painter.rect_filled(r.expand(1.0), 2.0, Color32::from_black_alpha(plate));
    let stroke = egui::Stroke::new(1.3, color);
    let (c, w, h) = (r.center(), r.width(), r.height());
    let top = egui::pos2(c.x, r.top() + h * 0.22);
    painter.circle_stroke(top, w * 0.12, stroke);
    let bottom = egui::pos2(c.x, r.bottom() - h * 0.12);
    painter.line_segment([top + egui::vec2(0.0, w * 0.12), bottom], stroke);
    painter.line_segment(
        [
            egui::pos2(r.left() + w * 0.3, top.y + h * 0.2),
            egui::pos2(r.right() - w * 0.3, top.y + h * 0.2),
        ],
        stroke,
    );
    let arc: Vec<egui::Pos2> = (0..=10)
        .map(|k| {
            let t = std::f32::consts::PI * (k as f32 / 10.0);
            // A U from the left fluke through the bottom to the right one.
            bottom + egui::vec2(-t.cos() * w * 0.32, -(1.0 - t.sin()) * h * 0.25)
        })
        .collect();
    painter.add(egui::Shape::line(arc, stroke));
}
