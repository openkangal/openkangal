// SPDX-License-Identifier: AGPL-3.0-or-later
//! The words on the Artisan canvas (docs/design/artisan-core.md §16): names
//! of blocks, titles and colours of groups, and notes; typed in a small box
//! where they stand.

use super::*;
use kangal_core::artisan::engine::graph::Group;
use kangal_core::artisan::engine::nodes::PANEL;
use kangal_core::artisan::engine::Value;
use kangal_core::artisan_layout_edits::LayoutEdit;

/// The colours offered for a group.
const COLOURS: [[u8; 3]; 6] = [
    [70, 120, 190],
    [90, 150, 90],
    [190, 130, 50],
    [170, 80, 80],
    [130, 90, 170],
    [110, 110, 120],
];
/// The size of a note's text, in graph units.
const NOTE: f32 = 13.0;

/// What a text on the canvas belongs to.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Label {
    Name(NodeId),
    /// The text of a text panel.
    Text(NodeId),
    /// The value of a setting on the face of a cluster, by its place there.
    Setting(NodeId, usize),
    Group(usize),
    Note(usize),
    /// A note not written yet, at a place in graph units.
    NewNote(Pos2),
}

/// A text being typed.
#[derive(Debug)]
pub(super) struct Typing {
    of: Label,
    text: String,
    at: Pos2,
    fresh: bool,
}

fn layout(change: LayoutEdit) -> ArtisanEdit {
    ArtisanEdit::Layout { change }
}

/// The group's frame on screen: round its blocks.
fn frame(g: &Group, boxes: &[NodeBox], zoom: f32) -> Option<Rect> {
    let of = boxes.iter().filter(|b| g.nodes.contains(&b.id));
    let r = of.map(|b| b.rect).reduce(|a, b| a.union(b))?;
    Some(r.expand(12.0 * zoom))
}

/// Where the title of a group is: a strip over its frame.
fn title(frame: Rect, zoom: f32) -> Rect {
    let height = (18.0 * zoom).max(view::FAR_TEXT + 3.0);
    Rect::from_min_size(
        frame.left_top() - egui::vec2(0.0, height),
        egui::vec2(frame.width(), height),
    )
}

impl ArtisanCanvas {
    /// Paints the groups, under the blocks.
    pub(super) fn paint_groups(
        &self,
        painter: &egui::Painter,
        graph: &GraphDoc,
        boxes: &[NodeBox],
        visuals: &egui::Visuals,
    ) {
        let z = self.cam.zoom;
        for g in &graph.layout.groups {
            let Some(r) = frame(g, boxes, z) else {
                continue;
            };
            let [red, green, blue] = g.colour.unwrap_or(COLOURS[5]);
            let c = Color32::from_rgb(red, green, blue);
            painter.rect_filled(r, 6.0 * z, c.gamma_multiply(0.25));
            painter.rect_stroke(
                r,
                6.0 * z,
                Stroke::new(1.0, c.gamma_multiply(0.7)),
                egui::StrokeKind::Inside,
            );
            painter.text(
                title(r, z).left_center() + egui::vec2(6.0 * z, 0.0),
                egui::Align2::LEFT_CENTER,
                &g.name,
                egui::FontId::proportional((13.0 * z).max(view::FAR_TEXT)),
                crate::ink::text(c, visuals),
            );
        }
    }

    /// Paints the notes and remembers where they are.
    pub(super) fn paint_notes(&mut self, ui: &egui::Ui, graph: &GraphDoc) {
        let painter = ui.painter_at(self.rect);
        let z = self.cam.zoom;
        self.notes.clear();
        for (i, note) in graph.layout.notes.iter().enumerate() {
            let moved = match self.drag {
                Drag::Note(k, d) if k == i => d,
                _ => Vec2::ZERO,
            };
            let at = egui::pos2(note.at[0], note.at[1]) + moved;
            let at = self.cam.to_screen(at);
            let font = egui::FontId::proportional(NOTE * z);
            let galley = painter.layout_no_wrap(note.text.clone(), font, ui.visuals().text_color());
            let r = Rect::from_min_size(at, galley.size()).expand(5.0 * z);
            let paper = Color32::from_rgb(235, 205, 90);
            painter.rect_filled(r, 3.0 * z, paper.gamma_multiply(0.18));
            let edge = [r.left_top(), r.left_bottom()];
            painter.line_segment(edge, Stroke::new(3.0 * z, paper));
            painter.galley(at, galley, ui.visuals().text_color());
            self.notes.push(r);
        }
    }

    /// The group title or note under `p`.
    pub(super) fn label_at(&self, graph: &GraphDoc, boxes: &[NodeBox], p: Pos2) -> Option<Label> {
        if let Some(i) = self.notes.iter().rposition(|r| r.contains(p)) {
            return Some(Label::Note(i));
        }
        let z = self.cam.zoom;
        let mut groups = graph.layout.groups.iter();
        let on_title = |g: &Group| frame(g, boxes, z).is_some_and(|r| title(r, z).contains(p));
        groups.position(on_title).map(Label::Group)
    }

    /// What a drag that starts on a label does: a note moves, the title of
    /// a group moves its blocks.
    pub(super) fn drag_label(
        &mut self,
        graph: &GraphDoc,
        boxes: &[NodeBox],
        p: Pos2,
    ) -> Option<Drag> {
        if view::hit(boxes, p) != Hit::Empty {
            return None;
        }
        match self.label_at(graph, boxes, p)? {
            Label::Note(i) => Some(Drag::Note(i, Vec2::ZERO)),
            Label::Group(i) => {
                self.selected = graph.layout.groups[i].nodes.iter().copied().collect();
                Some(Drag::Nodes(Vec2::ZERO))
            }
            _ => None,
        }
    }

    /// The edit that ends the drag of a note.
    pub(super) fn moved_note(graph: &GraphDoc, index: usize, d: Vec2) -> Option<ArtisanEdit> {
        let note = graph.layout.notes.get(index)?;
        Some(layout(LayoutEdit::SetNote {
            index,
            text: note.text.clone(),
            at: [(note.at[0] + d.x).round(), (note.at[1] + d.y).round()],
        }))
    }

    /// A double-click: on the header of a block or on a label it types the
    /// name, on empty canvas it opens the finder.
    pub(super) fn double_click(&mut self, graph: &GraphDoc, boxes: &[NodeBox], p: Pos2) {
        match view::hit(boxes, p) {
            Hit::Empty => match self.label_at(graph, boxes, p) {
                Some(label) => self.type_label(graph, label, p),
                None => self.finder = Some(finder::Finder::new(self.cam.to_graph(p), p)),
            },
            Hit::Node(n) => {
                let header = view::HEADER * self.cam.zoom;
                let table = graph.graph.node(n).is_some_and(catalogue_ui::has_table);
                let Some(b) = boxes.iter().find(|b| b.id == n) else {
                    return;
                };
                if p.y < b.rect.top() + header {
                    self.type_label(graph, Label::Name(n), b.rect.left_top());
                } else if b.def.as_ref().is_some_and(|d| d.id == PANEL) {
                    self.type_label(graph, Label::Text(n), b.rect.left_top());
                } else if table {
                    self.open_catalogue(n);
                } else if graph.graph.node(n).is_some_and(macro_ui::has_macro) {
                    self.open_macro(graph, n);
                } else if graph.graph.node(n).is_some_and(within::is_cluster)
                    && self.setting_at(boxes, graph, p).is_none()
                {
                    self.enter(n);
                }
            }
            _ => {}
        }
    }

    /// The entries of a block's menu that name, group, order and show it.
    pub(super) fn block_menu(
        &mut self,
        ui: &mut egui::Ui,
        lang: Lang,
        graph: &GraphDoc,
        node: NodeId,
        batches: &mut Vec<Vec<ArtisanEdit>>,
    ) {
        if !self.selected.contains(&node) {
            self.selected = BTreeSet::from([node]);
        }
        if ui.button(tr(lang, "aw_rename")).clicked() {
            let at = self.boxes.iter().find(|b| b.id == node);
            let at = at.map_or(self.rect.center(), |b| b.rect.left_top());
            self.type_label(graph, Label::Name(node), at);
            ui.close();
        }
        if ui.button(tr(lang, "aw_group_selection")).clicked() {
            batches.push(vec![self.group_selection(lang, graph)]);
            ui.close();
        }
        self.reuse_menu(ui, lang, graph, node, batches);
        if self.selected.len() > 1 {
            ui.separator();
            for (order, key) in arrange::Order::ALL {
                if ui.button(tr(lang, key)).clicked() {
                    batches.push(self.arrange(graph, order));
                    ui.close();
                }
            }
            if ui.button(tr(lang, "aw_by_wires")).clicked() {
                batches.push(self.arrange_by_wires(graph, &self.selected));
                ui.close();
            }
        }
        ui.separator();
    }

    /// Opens the box that types `label` at `at` on screen.
    pub(super) fn type_label(&mut self, graph: &GraphDoc, label: Label, at: Pos2) {
        let text = match label {
            Label::Name(n) => graph.layout.names.get(&n).cloned(),
            Label::Text(n) => graph.graph.node(n).map(faces::panel_text),
            Label::Setting(n, k) => {
                let node = graph.graph.node(n);
                let own = node.and_then(|n| setting_rows::setting(n, k));
                own.map(|(_, v)| v.to_string())
            }
            Label::Group(i) => graph.layout.groups.get(i).map(|g| g.name.clone()),
            Label::Note(i) => graph.layout.notes.get(i).map(|n| n.text.clone()),
            Label::NewNote(_) => None,
        };
        self.typing = Some(Typing {
            of: label,
            text: text.unwrap_or_default(),
            at,
            fresh: true,
        });
    }

    /// The edit that writes the typed text.
    fn written(t: Typing, graph: &GraphDoc) -> Option<ArtisanEdit> {
        let text = t.text;
        if let Label::Text(node) = t.of {
            return Some(ArtisanEdit::SetOption {
                node,
                name: "text".into(),
                value: Value::Text(text),
            });
        }
        if let Label::Setting(id, k) = t.of {
            let node = graph.graph.node(id)?;
            let (name, now) = setting_rows::setting(node, k)?;
            return setting_rows::typed(node, &name, &now, &text);
        }
        Some(layout(match t.of {
            Label::Name(node) => LayoutEdit::Name { node, name: text },
            Label::Group(index) => LayoutEdit::SetGroup {
                index,
                name: text,
                colour: graph.layout.groups.get(index)?.colour,
            },
            Label::Note(index) => LayoutEdit::SetNote {
                index,
                text,
                at: graph.layout.notes.get(index)?.at,
            },
            Label::NewNote(at) if !text.trim().is_empty() => LayoutEdit::AddNote {
                text,
                at: [at.x.round(), at.y.round()],
            },
            Label::NewNote(_) | Label::Text(_) | Label::Setting(..) => return None,
        }))
    }

    /// The box a text is typed in: Enter or a click beside it writes it,
    /// Esc leaves it as it was.
    pub(super) fn show_typing(
        &mut self,
        ui: &egui::Ui,
        graph: &GraphDoc,
        batches: &mut Vec<Vec<ArtisanEdit>>,
    ) {
        let Some(t) = &mut self.typing else {
            return;
        };
        let note = matches!(t.of, Label::Note(_) | Label::NewNote(_) | Label::Text(_));
        let resp = egui::Area::new(egui::Id::unique("artisan_typing"))
            .order(egui::Order::Foreground)
            .fixed_pos(t.at)
            .show(ui.ctx(), |ui| {
                let edit = if note {
                    egui::TextEdit::multiline(&mut t.text).desired_rows(3)
                } else {
                    egui::TextEdit::singleline(&mut t.text)
                };
                ui.add(edit.desired_width(220.0))
            })
            .inner;
        if std::mem::take(&mut t.fresh) {
            resp.request_focus();
            return;
        }
        if !resp.lost_focus() {
            return;
        }
        let t = self.typing.take().expect("being typed");
        if !ui.input(|i| i.key_pressed(Key::Escape)) {
            batches.extend(Self::written(t, graph).map(|e| vec![e]));
        }
    }

    /// The edit that puts the selected blocks into a new group.
    pub(super) fn group_selection(&self, lang: Lang, graph: &GraphDoc) -> ArtisanEdit {
        let count = graph.layout.groups.len();
        layout(LayoutEdit::Group {
            name: format!("{} {}", tr(lang, "aw_group"), count + 1),
            nodes: self.selected.iter().copied().collect(),
            colour: Some(COLOURS[count % COLOURS.len()]),
        })
    }

    /// The menu of a group's title or a note.
    pub(super) fn label_menu(
        &mut self,
        ui: &mut egui::Ui,
        lang: Lang,
        graph: &GraphDoc,
        label: Label,
        batches: &mut Vec<Vec<ArtisanEdit>>,
    ) {
        if ui.button(tr(lang, "aw_edit_text")).clicked() {
            let at = ui.min_rect().left_top();
            self.type_label(graph, label, at);
            ui.close();
        }
        let remove = match label {
            Label::Group(index) => {
                self.colour_buttons(ui, graph, index, batches);
                ("aw_ungroup", LayoutEdit::Ungroup { index })
            }
            Label::Note(index) => {
                let gone = LayoutEdit::SetNote {
                    index,
                    text: String::new(),
                    at: [0.0, 0.0],
                };
                ("aw_remove_note", gone)
            }
            Label::Name(_) | Label::Text(_) | Label::Setting(..) | Label::NewNote(_) => return,
        };
        if ui.button(tr(lang, remove.0)).clicked() {
            batches.push(vec![layout(remove.1)]);
            ui.close();
        }
    }

    fn colour_buttons(
        &self,
        ui: &mut egui::Ui,
        graph: &GraphDoc,
        index: usize,
        batches: &mut Vec<Vec<ArtisanEdit>>,
    ) {
        let Some(group) = graph.layout.groups.get(index) else {
            return;
        };
        ui.horizontal(|ui| {
            for c in COLOURS {
                let fill = Color32::from_rgb(c[0], c[1], c[2]);
                let size = Vec2::splat(18.0);
                if ui
                    .add(egui::Button::new("").fill(fill).min_size(size))
                    .clicked()
                {
                    batches.push(vec![layout(LayoutEdit::SetGroup {
                        index,
                        name: group.name.clone(),
                        colour: Some(c),
                    })]);
                    ui.close();
                }
            }
        });
    }
}
