// SPDX-License-Identifier: AGPL-3.0-or-later
//! The rows below a feature in the specification tree of a part: the
//! material of a body, what a sketch holds, the axes and planes of an axis
//! system; and which rows of a part the filter leaves.

use super::*;
use kangal_core::organisation::group_of_row;
use kangal_core::product_lines::find::Found;

impl App {
    /// The rows of a part the filter leaves: each with its depth, the
    /// feature or group it stands for and a text that is not the name of
    /// that.
    pub(super) fn part_rows_found(
        &self,
        rows: impl Iterator<Item = (usize, Option<FeatureId>, Option<String>)>,
    ) -> Found {
        if self.session.interface().tree_filter().is_none() {
            return Found::default();
        }
        let doc = &self.session.cx.doc;
        let group = |id| doc.state.organisation.group(group_of_row(id)?);
        let name = |id| match doc.feature(id) {
            // Its remark is searched with it.
            Some(f) => Some(match doc.state.remark(id) {
                Some(remark) => format!("{} {remark}", f.name),
                None => f.name.clone(),
            }),
            None => group(id).map(|g| g.name.clone()),
        };
        let texts: Vec<_> = rows
            .map(|(depth, id, text)| (depth, text.or_else(|| id.and_then(name))))
            .collect();
        self.tree_found(texts.iter().map(|(depth, t)| (*depth, t.as_deref())))
    }

    /// The material of the part or of a body (materials.md): its colour and
    /// name; a double-click opens Apply Material on it.
    pub(super) fn material_row(
        &mut self,
        ui: &mut egui::Ui,
        target: kangal_core::material::Target,
        text_size: f32,
    ) {
        let Some(m) = self.session.cx.doc.state.materials.own(target).cloned() else {
            return;
        };
        let (rect, _) =
            ui.allocate_exact_size(egui::vec2(text_size, text_size), egui::Sense::hover());
        let [r, g, b] = m.color;
        ui.painter().circle_filled(
            rect.center(),
            text_size * 0.36,
            egui::Color32::from_rgb(r, g, b),
        );
        ui.painter().circle_stroke(
            rect.center(),
            text_size * 0.36,
            egui::Stroke::new(1.0, ui.visuals().text_color()),
        );
        let name = self.fitted(ui, &m.name, text_size * 0.93);
        let text = RichText::new(&name.text).size(text_size * 0.93);
        let resp = name.told(ui.add(egui::Button::selectable(false, text)));
        if resp.double_clicked() || resp.triple_clicked() {
            self.session.edit_material(target);
        }
    }

    /// A row under a sketch: its axis, an element, a constraint or a group.
    /// While the sketch is edited a click selects the element or constraint (a
    /// double-click on a dimension opens its definition); otherwise a click
    /// selects the sketch and a double-click edits it.
    pub(super) fn sketch_child_row(
        &mut self,
        ui: &mut egui::Ui,
        sketch: FeatureId,
        node: kangal_core::sketch_tree::SketchNode,
        name: &str,
        text_size: f32,
        additive: bool,
    ) {
        use kangal_core::command::SelItem;
        use kangal_core::sketch_tree::SketchNode;
        let editing = self.session.cx.active_sketch == Some(sketch);
        let item = match node {
            SketchNode::Element(id) | SketchNode::UseEdge(id) => {
                Some(SelItem::Element { sketch, id })
            }
            SketchNode::Constraint(id) => Some(SelItem::Constraint { sketch, id }),
            _ => None,
        };
        let selected = item.is_some_and(|i| self.session.cx.selection.contains(&i));
        let name = self.fitted(ui, name, text_size * 0.93);
        let mut text = RichText::new(&name.text).size(text_size * 0.93);
        if node.is_group() && !selected {
            text = text.weak();
        }
        let resp = name.told(ui.add(egui::Button::selectable(selected, text)));
        let double = resp.double_clicked() || resp.triple_clicked();
        if !editing {
            if double {
                self.open_feature(sketch);
            } else if resp.clicked() {
                self.event(super::long_ops::Kind::Value, "", move |ws| {
                    ws.click(sketch, additive);
                });
            }
            return;
        }
        match node {
            SketchNode::Element(id) | SketchNode::UseEdge(id) if resp.clicked() => {
                self.session.click_element(id, additive)
            }
            SketchNode::Constraint(id) if double => self.session.edit_constraint(id),
            SketchNode::Constraint(id) if resp.clicked() => {
                self.session.click_constraint(id, additive)
            }
            _ => {}
        }
    }

    /// A part of an axis system below it in the tree (its X, Y, Z axes and
    /// xy, yz, zx planes): selectable like the feature, offered to the
    /// running command; a double-click edits the axis system.
    pub(super) fn frame_row(
        &mut self,
        ui: &mut egui::Ui,
        frame: kangal_core::reference::FrameRef,
        text_size: f32,
        additive: bool,
    ) {
        let lang = self.session.lang;
        let item = kangal_core::command::SelItem::Frame(frame);
        let selected =
            self.session.cx.selection.contains(&item) || self.session.cx.held.contains(&item);
        let icon = crate::tree_icons::frame_icon(frame.part);
        let text = RichText::new(tr(lang, frame.part.name_key())).size(text_size);
        let atom = egui::Atom::paint(egui::vec2(text_size, text_size), move |ui, args| {
            let fg = if selected {
                ui.visuals().selection.stroke.color
            } else {
                ui.visuals().text_color()
            };
            crate::tree_icons::paint(
                ui.painter(),
                args.rect,
                icon,
                fg,
                crate::tree_icons::Marks::default(),
            );
        });
        let resp = ui.add(egui::Button::selectable(selected, (atom, text)));
        if resp.double_clicked() || resp.triple_clicked() {
            if let Some(system) = frame.system {
                self.open_feature(system);
            }
        } else if resp.clicked() {
            self.event(super::long_ops::Kind::Value, "", move |ws| {
                ws.click_frame(frame, additive);
            });
        }
    }
}
