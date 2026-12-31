// SPDX-License-Identifier: AGPL-3.0-or-later
//! The specification tree floating over the view and the menu of a feature.

use super::*;
use kangal_core::artisan_workbench::Source;
use kangal_core::command::SelItem;
use kangal_core::organisation::group_of_row;

impl App {
    /// The specification tree, drawn over the 3D view: branches
    /// with expand / collapse boxes, Ctrl + wheel to zoom it, a contextual menu.
    pub(super) fn tree(&mut self, ui: &mut egui::Ui) {
        self.follow_selection();
        self.tree_finder.many = false;
        // A product has a tree of its own (product_tree.rs).
        if self.session.is_product() {
            return self.product_tree(ui);
        }
        // A drawing too (drawing_tree.rs).
        if self.session.is_drawing() {
            return self.drawing_tree(ui);
        }
        // And an analysis (analysis_tree.rs).
        if self.session.is_analysis() {
            return self.analysis_tree(ui);
        }
        // A design graph is all on its canvas.
        if self.session.is_design_graph() {
            return;
        }
        let zoom = self.tree_scale();
        let (text_size, indent, box_size) = (14.0 * zoom, 18.0 * zoom, 11.0 * zoom);
        let additive = ui.input(crate::viewport::adds_to_selection);
        ui.spacing_mut().item_spacing.y = 2.0 * zoom;
        self.write_on_view(ui);

        // The part node, then the features (`None` is the part node); an
        // axis system has its axes and planes below it (features.md §18).
        let mut rows: Vec<(Option<FeatureId>, usize)> = vec![(None, 0)];
        let mut parts: Vec<Option<kangal_core::reference::FramePart>> = vec![None];
        // The Parameters and Relations nodes come after the origin planes
        // (tree_params.rs).
        let mut params: Vec<Option<tree_params::ParamNode>> = vec![None];
        // A sketch has its axis, geometry and constraints below it
        // (kangal_core::sketch_tree).
        let mut sketch_nodes: Vec<Option<(kangal_core::sketch_tree::SketchNode, String)>> =
            vec![None];
        // A material applied to the part or a body (materials.md): a row
        // below the body, and the part's at the end of the part.
        let mut materials: Vec<Option<kangal_core::material::Target>> = vec![None];
        let features = self.session.cx.doc.tree_with_groups();
        let planes =
            features
                .iter()
                .take_while(|(id, depth)| {
                    *depth == 1
                        && self.session.cx.doc.feature(*id).is_some_and(|f| {
                            matches!(f.kind, kangal_core::doc::FeatureKind::Plane(_))
                        })
                })
                .count();
        let param_rows = tree_params::rows(&self.session);
        for (at, (id, depth)) in features.into_iter().enumerate() {
            if at == planes {
                for &(node, depth) in &param_rows {
                    rows.push((node.folder_key().flatten(), depth));
                    parts.push(None);
                    params.push(Some(node));
                    sketch_nodes.push(None);
                    materials.push(None);
                }
            }
            rows.push((Some(id), depth));
            parts.push(None);
            params.push(None);
            sketch_nodes.push(None);
            materials.push(None);
            let body = kangal_core::material::Target::Body(id);
            if self.session.cx.doc.state.materials.own(body).is_some() {
                rows.push((Some(id), depth + 1));
                parts.push(None);
                params.push(None);
                sketch_nodes.push(None);
                materials.push(Some(body));
            }
            if let Some(sketch) = self.session.cx.doc.sketch(id) {
                for row in kangal_core::sketch_tree::rows(sketch, self.session.lang) {
                    rows.push((Some(id), depth + row.depth));
                    parts.push(None);
                    params.push(None);
                    sketch_nodes.push(Some((row.node, row.name)));
                    materials.push(None);
                }
            }
            let system =
                self.session.cx.doc.feature(id).is_some_and(|f| {
                    matches!(f.kind, kangal_core::doc::FeatureKind::AxisSystem(_))
                });
            if system {
                for part in kangal_core::reference::FramePart::TREE {
                    rows.push((Some(id), depth + 1));
                    parts.push(Some(part));
                    params.push(None);
                    sketch_nodes.push(None);
                    materials.push(None);
                }
            }
        }
        if rows.len() == planes + 1 {
            for &(node, depth) in &param_rows {
                rows.push((node.folder_key().flatten(), depth));
                parts.push(None);
                params.push(Some(node));
                sketch_nodes.push(None);
                materials.push(None);
            }
        }
        if self.session.cx.doc.state.materials.part.is_some() {
            rows.push((None, 1));
            parts.push(None);
            params.push(None);
            sketch_nodes.push(None);
            materials.push(Some(kangal_core::material::Target::Part));
        }
        // What the user wants listed and in what order (tree_view.rs).
        let order = self.arranged_rows(&rows, |i| tree_view::RowParts {
            frame: parts[i].is_some(),
            param: params[i],
            sketch: sketch_nodes[i].as_ref(),
            material: materials[i].is_some(),
        });
        let rows: Vec<_> = order.iter().map(|&i| rows[i]).collect();
        self.follow_tree_action(&rows);
        // Center Graph: open every branch above the feature and scroll to it.
        let focus = self.session.cx.tree_focus.take();
        if let Some(i) = rows.iter().position(|r| r.0 == focus && focus.is_some()) {
            let mut depth = rows[i].1;
            for (id, d) in rows[..i].iter().rev() {
                if *d < depth {
                    self.collapsed.remove(id);
                    depth = *d;
                }
            }
        }

        // What the filter leaves, with the branches that lead there.
        let found = self.part_rows_found(rows.iter().zip(&order).map(|(&(id, depth), &i)| {
            let own = sketch_nodes[i].as_ref().map(|(_, name)| name.clone());
            let param = params[i].map(|node| tree_params::text(&self.session, node));
            let part = parts[i].is_some() || materials[i].is_some();
            (depth, id.filter(|_| !part), own.or(param))
        }));
        if self.takes_first_found() {
            let id = found.first().and_then(|row| rows[row].0);
            if let Some(id) = id.filter(|id| self.session.cx.doc.feature(*id).is_some()) {
                self.session.click(id, false);
            }
        }
        if found.filters() && found.first().is_none() {
            self.nothing_found(ui, text_size);
        }

        // A part edited in context: the product's row on top; a
        // double-click on it goes back to the product (in-context.md).
        let in_context = self.context_row(ui, text_size);
        let indent_by = if in_context { 1 } else { 0 };
        let mut below_collapsed: Option<usize> = None;
        for (row, &(id, depth)) in rows.iter().enumerate() {
            if !found.shows(row) {
                continue;
            }
            let i = order[row];
            let depth = depth + indent_by;
            if let Some(d) = below_collapsed {
                if depth > d {
                    continue;
                }
                below_collapsed = None;
            }
            let has_children = rows.get(row + 1).is_some_and(|next| next.1 > depth);
            let part = parts[i];
            let param = params[i];
            let material = materials[i];
            let sketch_node = sketch_nodes[i].clone();
            // A sketch opens closed: its rows show once its
            // box is clicked; the rows under it have no box of their own.
            let is_sketch = sketch_node.is_none()
                && part.is_none()
                && param.is_none()
                && id.is_some_and(|f| self.session.cx.doc.sketch(f).is_some());
            let collapsed = has_children
                && !found.opens(row)
                && if is_sketch {
                    !id.is_some_and(|f| self.expanded_sketches.contains(&f))
                } else {
                    sketch_node.is_none() && self.collapsed.contains(&id)
                };
            if collapsed {
                below_collapsed = Some(depth);
            }
            ui.horizontal(|ui| {
                self.branch_lines(ui, depth, indent, box_size);
                ui.add_space(depth as f32 * indent);
                let toggles = has_children && part.is_none() && sketch_node.is_none();
                self.tree_toggle(ui, id, toggles, collapsed, box_size);
                if let Some(target) = material {
                    self.material_row(ui, target, text_size);
                    return;
                }
                if let Some(node) = param {
                    self.param_row(ui, node, text_size);
                    return;
                }
                if let (Some((node, name)), Some(sketch)) = (&sketch_node, id) {
                    self.sketch_child_row(ui, sketch, *node, name, text_size, additive);
                    return;
                }
                match id {
                    Some(system) if part.is_some() => {
                        if let Some(part) = part {
                            let frame = kangal_core::reference::FrameRef::of(system, part);
                            self.frame_row(ui, frame, text_size, additive);
                        }
                    }
                    None => {
                        let (rect, _) = ui.allocate_exact_size(
                            egui::vec2(text_size, text_size),
                            egui::Sense::hover(),
                        );
                        crate::tree_icons::paint(
                            ui.painter(),
                            rect,
                            crate::tree_icons::PART,
                            ui.visuals().text_color(),
                            crate::tree_icons::Marks::default(),
                        );
                        let name = &self.session.cx.doc.state.name;
                        let name = self.fitted(ui, name, text_size);
                        let text = RichText::new(&name.text).size(text_size);
                        name.told(ui.label(self.root_name(ui, text, false)));
                        self.vault_label(ui, text_size);
                    }
                    Some(id) if group_of_row(id).is_some() => {
                        self.group_tree_row(ui, id, text_size, additive);
                    }
                    Some(id) => {
                        let resp = self.tree_row(ui, id, text_size, additive);
                        if focus == Some(id) {
                            resp.scroll_to_me(Some(egui::Align::Center));
                        }
                    }
                }
            });
        }
        self.tree_drag_ends(ui);
    }

    /// The expand / collapse box in front of a tree node with children.
    fn tree_toggle(
        &mut self,
        ui: &mut egui::Ui,
        id: Option<FeatureId>,
        has_children: bool,
        collapsed: bool,
        size: f32,
    ) {
        let sense = if has_children {
            egui::Sense::click()
        } else {
            egui::Sense::hover()
        };
        let (rect, resp) = ui.allocate_exact_size(egui::vec2(size, size), sense);
        if !has_children {
            return;
        }
        let lang = self.session.lang;
        let name = match id.and_then(|id| self.session.cx.doc.feature(id)) {
            Some(f) => f.name.clone(),
            None if id == tree_params::ParamNode::Parameters.folder_key().flatten() => {
                tr(lang, "tree_parameters").to_owned()
            }
            None if id == tree_params::ParamNode::Relations.folder_key().flatten() => {
                tr(lang, "tree_relations").to_owned()
            }
            None if id.and_then(tree_params::folder_of_row).is_some() => {
                let folder = id.and_then(tree_params::folder_of_row);
                folder.map_or_else(String::new, |f| tree_params::text(&self.session, f))
            }
            None => {
                let organisation = &self.session.cx.doc.state.organisation;
                id.and_then(group_of_row)
                    .and_then(|g| organisation.group(g))
                    .map_or(&self.session.cx.doc.state.name, |g| &g.name)
                    .clone()
            }
        };
        let label = format!(
            "{} {name}",
            tr(lang, if collapsed { "expand" } else { "collapse" })
        );
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &label));
        let color = ui.visuals().text_color();
        let painter = ui.painter();
        let stroke = egui::Stroke::new(1.0, color);
        painter.rect_stroke(rect.shrink(1.0), 1.0, stroke, egui::StrokeKind::Inside);
        let c = rect.center();
        let arm = size * 0.25;
        painter.line_segment([c - egui::vec2(arm, 0.0), c + egui::vec2(arm, 0.0)], stroke);
        if collapsed {
            painter.line_segment([c - egui::vec2(0.0, arm), c + egui::vec2(0.0, arm)], stroke);
        }
        if resp.clicked() {
            if let Some(sketch) = id.filter(|&f| self.session.cx.doc.sketch(f).is_some()) {
                // Sketches open closed: the set holds the open ones.
                if collapsed {
                    self.expanded_sketches.insert(sketch);
                } else {
                    self.expanded_sketches.remove(&sketch);
                }
            } else if collapsed {
                self.collapsed.remove(&id);
            } else {
                self.collapsed.insert(id);
            }
        }
    }

    /// One feature of the tree: selectable, double-click edits, right-click
    /// opens the contextual menu.
    pub(super) fn tree_row(
        &mut self,
        ui: &mut egui::Ui,
        id: FeatureId,
        text_size: f32,
        additive: bool,
    ) -> egui::Response {
        let lang = self.session.lang;
        let Some(f) = self.session.cx.doc.feature(id) else {
            return ui.label("");
        };
        let failed = self.session.tree_failure(id);
        // A warning keeps the result (Session::tree_warning): drawn yellow,
        // where a failure is red.
        let warned = self.session.tree_warning(id);
        let selected = self.session.cx.involves(id);
        let name = self.fitted(ui, &f.name, text_size);
        // A dot behind the name: there is a remark, told at the row.
        let remark = self.session.cx.doc.state.remark(id).map(str::to_owned);
        let shown = match remark {
            Some(_) => format!("{} \u{2022}", name.text),
            None => name.text.clone(),
        };
        let mut text = RichText::new(shown).size(text_size);
        if f.hidden && !selected {
            text = text.weak();
        }
        // Tree operations (features.md §15): a deactivated feature is struck
        // through and dimmed; one after a mid-body In Work Object is greyed
        // in italics (not applied, not failed).
        let quiet = match self.tree_is_dark(ui) {
            true => Color32::GRAY,
            false => Color32::from_gray(90),
        };
        let deactivated = f.deactivated;
        let not_applied = self.session.cx.build.not_applied.contains(&id);
        if deactivated {
            text = text.strikethrough().color(quiet);
        } else if not_applied {
            text = text.italics().color(quiet);
        }
        // The sketch being edited and the In Work Object are underlined.
        if self.session.cx.underlined(id) {
            text = text.underline();
        }
        if failed.is_some() {
            text = text.color(crate::tree_icons::failed_text(self.tree_is_dark(ui)));
        } else if warned.is_some() {
            text = text.color(crate::tree_icons::warned_text(self.tree_is_dark(ui)));
        }
        // The icon of the kind, with the state marks (tree_icons.rs). It is
        // part of the row: clicking it is clicking the row.
        let icon = crate::tree_icons::icon_id(&f.kind);
        // Manual update, or not reached by the update after a failure: both
        // wait for an update, with the same amber mark.
        let not_updated = self.session.cx.build.not_updated.contains(&id);
        let to_update = self.session.to_update().contains(&id) || not_updated;
        let marks = crate::tree_icons::Marks {
            failed: failed.is_some(),
            warned: warned.is_some(),
            deactivated,
            not_applied,
            hidden: f.hidden,
            to_update,
        };
        let atom = egui::Atom::paint(egui::vec2(text_size, text_size), move |ui, args| {
            let fg = if selected {
                ui.visuals().selection.stroke.color
            } else {
                ui.visuals().text_color()
            };
            crate::tree_icons::paint(ui.painter(), args.rect, icon, fg, marks);
        });
        let resp = name.told(ui.add(egui::Button::selectable(selected, (atom, text))));
        let resp = match failed.or(warned) {
            Some(text) => resp.on_hover_text(self.session.said(&text)),
            None if not_updated && self.session.waits_for_geometry() => {
                resp.on_hover_text(tr(lang, "tree_computing"))
            }
            None if not_updated && self.session.update_interrupted() => {
                resp.on_hover_text(tr(lang, "tree_interrupted"))
            }
            None if not_updated => resp.on_hover_text(tr(lang, "tree_not_updated")),
            None if to_update => resp.on_hover_text(tr(lang, "tree_to_update")),
            None if deactivated => resp.on_hover_text(tr(lang, "tree_deactivated")),
            None if not_applied => resp.on_hover_text(tr(lang, "tree_not_applied")),
            None => resp,
        };
        let resp = match remark {
            Some(text) => resp.on_hover_text(self.session.said(&text)),
            None => resp,
        };
        if resp.double_clicked() || resp.triple_clicked() {
            self.open_feature(id);
        } else if resp.clicked() {
            self.event(super::long_ops::Kind::Value, "", move |ws| {
                ws.click(id, additive);
            });
        }
        self.carry_from(
            &resp,
            Source::Item(kangal_core::command::SelItem::Feature(id)),
        );
        self.tree_drag_row(&resp, id);
        resp.context_menu(|ui| {
            let own = SelItem::Feature(id);
            let sketch = self.session.has_outline(&own).then_some(own);
            self.outline_entry(ui, sketch);
            self.feature_menu(ui, id);
        });
        resp
    }

    /// The contextual menu of feature `id`, opened on its tree row or on one
    /// of its faces, edges or vertices in the 3D view.
    /// Outline as DXF of the flat face or the sketch the menu is opened on.
    pub(super) fn outline_entry(&mut self, ui: &mut egui::Ui, item: Option<SelItem>) {
        let Some(item) = item else {
            return;
        };
        let text = tr(self.session.lang, kangal_core::session::outline::COMMAND);
        let idle = self.session.active_id().is_none();
        if ui.add_enabled(idle, egui::Button::new(text)).clicked() {
            self.session.outline_of(item);
            ui.close();
        }
        ui.separator();
    }

    pub(super) fn feature_menu(&mut self, ui: &mut egui::Ui, id: FeatureId) {
        let lang = self.session.lang;
        let Some(editable) = self
            .session
            .cx
            .doc
            .feature(id)
            .map(|f| f.kind.is_editable())
        else {
            ui.close();
            return;
        };
        // The contextual menu acts on the object under the cursor.
        if !self.session.cx.is_selected(id) && self.session.active_id().is_none() {
            self.session.click(id, false);
        }
        for entry in tree_menu() {
            match *entry {
                TreeMenuEntry::Command(command) => {
                    self.command(ui, command);
                }
                TreeMenuEntry::Separator => {
                    ui.separator();
                }
                TreeMenuEntry::Definition => {
                    if ui
                        .add_enabled(editable, egui::Button::new(tr(lang, "definition")))
                        .clicked()
                    {
                        self.open_feature(id);
                    }
                }
            }
        }
        if self.session.cx.doc.plugin_result(id).is_some() {
            ui.separator();
            self.command(ui, "result_alone");
            self.command(ui, "result_release");
        }
        ui.separator();
        self.commands_menu(ui, "select_neighbours", &kangal_core::session::NEIGHBOURS);
        self.commands_menu(ui, "menu_visibility", visibility_menu_commands());
        self.command(ui, "group");
        self.command(ui, "ungroup");
        // A graph opens in its canvas (G2).
        if self.session.artisan(id).is_ok() {
            ui.separator();
            if ui.button(tr(lang, "artisan_edit_graph")).clicked() {
                self.session.open_graph(id);
                ui.close();
            }
        } else if self.artisan_canvas.is_open() {
            ui.separator();
            if ui.button(tr(lang, "aw_to_graph")).clicked() {
                self.artisan_canvas
                    .drop_source(Source::Dimensions(id), None);
                ui.close();
            }
        }
    }
}
