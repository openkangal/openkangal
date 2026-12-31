// SPDX-License-Identifier: AGPL-3.0-or-later
//! The settings a closed cluster shows on its face (docs/design/
//! artisan-core.md §19): a line for each with its value. A click turns a
//! switch over, opens a list, or lets the value be typed.

use super::labels::Label;
use super::view::{NodeBox, FOOT, LINE};
use super::*;
use kangal_core::artisan::engine::angle::read;
use kangal_core::artisan::engine::{Node, Value, ValueType};
use kangal_core::artisan_cluster::Definition;
use kangal_core::artisan_report::{short_value, Choice};
use kangal_core::session_catalogue::item_choices;

/// Of a longer list only these are drawn: the search finds the others.
const MOST_DRAWN: usize = 200;
/// The characters of a line that fit the block.
const CHARS: usize = 28;

/// The list of a setting, open under its line.
#[derive(Debug, Default)]
pub(super) struct Settings {
    open: Option<Open>,
}

#[derive(Debug)]
struct Open {
    node: NodeId,
    name: String,
    all: Vec<Choice>,
    at: Pos2,
    words: String,
    fresh: bool,
}

impl Settings {
    pub(super) fn close(&mut self) {
        self.open = None;
    }
}

fn count(n: &Node) -> usize {
    Definition::of(n).map_or(0, |d| d.settings.len())
}

/// The room of the settings of `n`, in graph units.
pub(super) fn height(n: &Node) -> f32 {
    match count(n) {
        0 => 0.0,
        k => LINE * k as f32 + FOOT,
    }
}

/// The settings of `n` with what they are set to.
fn values(n: &Node) -> Vec<(String, Value)> {
    let (Some(d), Some(def)) = (Definition::of(n), home::block(n)) else {
        return Vec::new();
    };
    // One the block inside no longer has keeps its line, empty.
    let of = |name: &String| {
        let own = def.options.iter().find(|o| o.name == name);
        let v = n.options.get(name).or_else(|| own.map(|o| &o.default));
        let v = v.cloned().unwrap_or(Value::Text(String::new()));
        (name.clone(), v)
    };
    d.settings.iter().map(|s| of(&s.name)).collect()
}

/// Line `k` of the settings of block `b` on screen.
fn line(b: &NodeBox, of: usize, k: usize, zoom: f32) -> Rect {
    let bottom = b.rect.bottom() - (FOOT + LINE * (of - 1 - k) as f32) * zoom;
    let line = Rect::from_x_y_ranges(b.rect.x_range(), (bottom - LINE * zoom)..=bottom);
    line.shrink2(egui::vec2(8.0, 0.5) * zoom)
}

fn cut(text: String) -> String {
    match text.chars().count() > CHARS {
        true => format!("{}...", text.chars().take(CHARS - 3).collect::<String>()),
        false => text,
    }
}

pub(super) fn paint(
    painter: &egui::Painter,
    b: &NodeBox,
    n: &Node,
    cam: &Camera,
    visuals: &egui::Visuals,
) {
    let all = values(n);
    let font = egui::FontId::proportional(10.5 * cam.zoom);
    let quiet = visuals.widgets.inactive.bg_fill;
    for (k, (name, value)) in all.iter().enumerate() {
        let r = line(b, all.len(), k, cam.zoom);
        painter.rect_filled(r, 2.0 * cam.zoom, quiet);
        let value = match value {
            Value::Text(t) if t.is_empty() => "-".to_owned(),
            Value::Bool(on) => if *on { "on" } else { "off" }.to_owned(),
            v => short_value(v),
        };
        painter.text(
            r.left_center() + egui::vec2(4.0 * cam.zoom, 0.0),
            egui::Align2::LEFT_CENTER,
            cut(format!("{name}: {value}")),
            font.clone(),
            visuals.text_color(),
        );
    }
}

fn set(node: NodeId, name: &str, value: Value) -> ArtisanEdit {
    ArtisanEdit::SetOption {
        node,
        name: name.to_owned(),
        value,
    }
}

/// The value typed for a setting whose value is `now`.
pub(super) fn typed(n: &Node, name: &str, now: &Value, text: &str) -> Option<ArtisanEdit> {
    let text = Value::Text(text.trim().to_owned());
    let def = home::block(n);
    let own = def.as_ref()?.options.iter().find(|o| o.name == name);
    let value = match now.ty() {
        ValueType::Text | ValueType::Any => text,
        ty => read(&text, ty, own.map_or("", |o| o.summary)).ok()?,
    };
    Some(set(n.id, name, value))
}

/// Setting `k` of `n`: its name and what it is set to.
pub(super) fn setting(n: &Node, k: usize) -> Option<(String, Value)> {
    values(n).into_iter().nth(k)
}

impl ArtisanCanvas {
    /// The setting under `p`: its block, its place there, and its line.
    pub(super) fn setting_at(
        &self,
        boxes: &[NodeBox],
        graph: &GraphDoc,
        p: Pos2,
    ) -> Option<(NodeId, usize, Rect)> {
        let zoom = self.cam.zoom;
        if zoom < view::NEAR {
            return None; // the lines are not drawn
        }
        let b = boxes.iter().rev().find(|b| b.rect.contains(p))?;
        let of = count(graph.graph.node(b.id)?);
        let mut lines = (0..of).map(|k| (b.id, k, line(b, of, k, zoom)));
        lines.find(|(_, _, r)| r.contains(p))
    }

    /// A click at `p`: true when it was on a setting.
    pub(super) fn click_setting(
        &mut self,
        boxes: &[NodeBox],
        graph: &GraphDoc,
        p: Pos2,
        batches: &mut Vec<Vec<ArtisanEdit>>,
    ) -> bool {
        let Some((id, k, rect)) = self.setting_at(boxes, graph, p) else {
            return false;
        };
        let node = graph.graph.node(id);
        let Some((n, (name, value))) = node.and_then(|n| Some((n, setting(n, k)?))) else {
            return false;
        };
        let place = rect.left_bottom();
        let choices = item_choices(n, &name);
        if let Value::Bool(on) = value {
            batches.push(vec![set(n.id, &name, Value::Bool(!on))]);
        } else if choices.is_empty() {
            self.type_label(graph, Label::Setting(n.id, k), place);
        } else {
            self.settings.open = Some(Open {
                node: n.id,
                name,
                all: choices,
                at: place,
                words: String::new(),
                fresh: true,
            });
        }
        true
    }

    /// The list of a setting, while it is open.
    pub(super) fn show_settings(
        &mut self,
        ui: &egui::Ui,
        lang: Lang,
        batches: &mut Vec<Vec<ArtisanEdit>>,
    ) {
        let Some(open) = &mut self.settings.open else {
            return;
        };
        let mut chosen = None;
        let area = egui::Area::new(egui::Id::unique("artisan_setting"))
            .order(egui::Order::Foreground)
            .fixed_pos(open.at)
            .show(ui.ctx(), |ui| {
                egui::Frame::popup(ui.style()).show(ui, |ui| {
                    let hint = tr(lang, "graph_search");
                    let line = egui::TextEdit::singleline(&mut open.words).hint_text(hint);
                    let line = ui.add(line.desired_width(200.0));
                    if open.fresh {
                        line.request_focus();
                    }
                    let scroll = egui::ScrollArea::vertical().max_height(260.0);
                    scroll.show(ui, |ui| {
                        let words = open.words.to_lowercase();
                        let fits = |c: &&Choice| {
                            let name = c.name.to_lowercase();
                            words.split_whitespace().all(|w| name.contains(w))
                        };
                        for c in open.all.iter().filter(fits).take(MOST_DRAWN) {
                            if ui.selectable_label(false, &c.name).clicked() {
                                chosen = Some(c.value.clone());
                            }
                        }
                    });
                })
            });
        let was_fresh = std::mem::take(&mut open.fresh);
        if let Some(value) = chosen {
            batches.push(vec![set(open.node, &open.name, Value::Text(value))]);
            self.settings.close();
            return;
        }
        let leaves = ui.input(|i| i.key_pressed(Key::Escape) || i.pointer.any_pressed());
        if leaves && !was_fresh && !area.response.contains_pointer() {
            self.settings.close();
        }
    }
}
