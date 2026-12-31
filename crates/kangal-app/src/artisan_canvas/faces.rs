// SPDX-License-Identifier: AGPL-3.0-or-later
//! What blocks show and take on their own face on the Artisan canvas
//! (docs/design/artisan-core.md §16): the track of a slider, the switch of
//! a toggle, the entries of a drop-down. The part follows a slider while it
//! is dragged, as long as it keeps up; else it follows when it is let go.

use super::view::{NodeBox, FACE, SELECTED};
use super::*;
use kangal_core::artisan::engine::nodes::{dropdown_items, DROPDOWN, PANEL};
use kangal_core::artisan::engine::{Node, Value};

pub(super) const SLIDER: &str = "input.slider@1";
pub(super) const TOGGLE: &str = "input.boolean@1";

/// An update of the part above this many seconds waits until the slider is
/// let go.
const LIVE: f64 = 0.4;

/// The lines a text panel shows.
const PANEL_LINES: usize = 5;

/// The height of the face of blocks of type `ty`, in graph units.
pub(super) fn height(ty: &str) -> f32 {
    match ty {
        SLIDER | TOGGLE | DROPDOWN => FACE,
        PANEL => FACE + view::LINE * (PANEL_LINES - 1) as f32,
        _ => 0.0,
    }
}

/// The entries of a drop-down, open under its block.
#[derive(Debug)]
pub(super) struct Choice {
    node: NodeId,
    at: Pos2,
}

/// Where the face of a block is on screen: the row under its ports.
fn face_rect(b: &NodeBox, cam: &Camera) -> Rect {
    let bottom = b.rect.bottom() - view::FOOT * cam.zoom;
    let height = b.def.as_ref().map_or(0.0, |d| height(d.id)) * cam.zoom;
    Rect::from_x_y_ranges(b.rect.x_range(), (bottom - height)..=bottom)
        .shrink2(egui::vec2(12.0, 3.0) * cam.zoom)
}

/// The ends and the step of a slider's track.
struct Track {
    lo: f64,
    hi: f64,
    integer: bool,
}

impl Track {
    fn of(node: &Node) -> Option<Track> {
        let number = |name: &str, other: f64| {
            let v = node.options.get(name).and_then(Value::as_number);
            v.unwrap_or(other)
        };
        let t = Track {
            lo: number("soft_min", 0.0),
            hi: number("soft_max", 10.0),
            integer: matches!(node.options.get("integer"), Some(Value::Bool(true))),
        };
        (t.lo.is_finite() && t.hi.is_finite() && t.lo < t.hi).then_some(t)
    }

    /// The value at the share `t` of the track, on a round step: a
    /// thousandth of the range or finer.
    fn at(&self, t: f32) -> f64 {
        let v = self.lo + (self.hi - self.lo) * f64::from(t.clamp(0.0, 1.0));
        let step = if self.integer {
            1.0
        } else {
            10f64.powf(((self.hi - self.lo) / 1000.0).log10().ceil())
        };
        // Divided, not multiplied by the step: 0.1 * 3 is not 0.3.
        let fine = (1.0 / step).round().max(1.0);
        let v = if step < 1.0 {
            (v * fine).round() / fine
        } else {
            (v / step).round() * step
        };
        v.clamp(self.lo, self.hi)
    }

    fn share(&self, v: f64) -> f32 {
        ((v - self.lo) / (self.hi - self.lo)).clamp(0.0, 1.0) as f32
    }
}

/// The value typed on the `value` input of an input block.
fn value(node: &Node) -> Option<&Value> {
    node.constants.get("value").and_then(|v| v.first())
}

fn set_value(node: NodeId, v: Value) -> ArtisanEdit {
    ArtisanEdit::SetConstant {
        node,
        port: "value".into(),
        values: vec![v],
    }
}

/// The type and face of the block under `p`, if the press is on its face.
fn under<'a>(boxes: &'a [NodeBox], cam: &Camera, p: Pos2) -> Option<(&'a NodeBox, Rect)> {
    if cam.zoom < view::NEAR {
        return None; // the face is not drawn
    }
    let b = boxes.iter().rev().find(|b| b.rect.contains(p))?;
    let face = face_rect(b, cam);
    face.contains(p).then_some((b, face))
}

impl ArtisanCanvas {
    /// The slider whose track is under `p`.
    pub(super) fn slider_at(&self, boxes: &[NodeBox], graph: &GraphDoc, p: Pos2) -> Option<NodeId> {
        let (b, _) = under(boxes, &self.cam, p)?;
        // One driven by a wire is not dragged.
        let wired = graph.graph.wires.iter().any(|w| w.to.node == b.id);
        (b.def.as_ref()?.id == SLIDER && !wired).then_some(b.id)
    }

    /// The slider being dragged follows the pointer; the part follows it
    /// while it keeps up.
    pub(super) fn slide(
        &mut self,
        ui: &egui::Ui,
        graph: &GraphDoc,
        boxes: &[NodeBox],
        batches: &mut Vec<Vec<ArtisanEdit>>,
    ) {
        let Drag::Slide(id) = self.drag else {
            return;
        };
        let (at, down) = ui.input(|i| (i.pointer.latest_pos(), i.pointer.primary_down()));
        let node = graph.graph.node(id);
        let found = boxes.iter().find(|b| b.id == id).zip(node);
        if let (Some((b, node)), Some(p)) = (found, at) {
            let face = face_rect(b, &self.cam);
            if let Some(track) = Track::of(node) {
                let v = track.at((p.x - face.left()) / face.width());
                if value(node).and_then(Value::as_number) != Some(v) {
                    batches.push(vec![set_value(id, Value::Number(v))]);
                }
            }
        }
        if !down {
            self.drag = Drag::None;
            // What was held back while it was dragged.
            self.update_asked |= std::mem::take(&mut self.update_held);
        }
    }

    /// Whether the part waits with its update until the slider is let go.
    pub(super) fn holds_update(&self) -> bool {
        matches!(self.drag, Drag::Slide(_)) && self.last_update > LIVE
    }

    /// Whether the update asked for belongs to a slider being dragged: it
    /// shows no progress dialog.
    pub(crate) fn is_live(&self) -> bool {
        matches!(self.drag, Drag::Slide(_))
    }

    /// How long the last update of the part took, in seconds.
    pub(crate) fn note_update(&mut self, seconds: f64) {
        self.last_update = seconds;
    }

    /// A click at `p`: a toggle turns over, a drop-down opens. True when it
    /// was on a face.
    pub(super) fn click_face(
        &mut self,
        boxes: &[NodeBox],
        graph: &GraphDoc,
        p: Pos2,
        batches: &mut Vec<Vec<ArtisanEdit>>,
    ) -> bool {
        let Some((b, face)) = under(boxes, &self.cam, p) else {
            return false;
        };
        let Some(node) = graph.graph.node(b.id) else {
            return false;
        };
        match node.ty.as_str() {
            TOGGLE => {
                let on = matches!(value(node), Some(Value::Bool(true)));
                batches.push(vec![set_value(b.id, Value::Bool(!on))]);
            }
            DROPDOWN => {
                self.choice = Some(Choice {
                    node: b.id,
                    at: face.left_bottom(),
                });
            }
            _ => {}
        }
        true
    }

    /// The entries of an open drop-down; a click on one chooses it.
    pub(super) fn show_choice(
        &mut self,
        ui: &egui::Ui,
        graph: &GraphDoc,
        batches: &mut Vec<Vec<ArtisanEdit>>,
    ) {
        let Some(c) = &self.choice else {
            return;
        };
        let Some(node) = graph.graph.node(c.node) else {
            self.choice = None;
            return;
        };
        let (items, selected) = entries(node);
        let mut chosen = None;
        let area = egui::Area::new(egui::Id::unique("artisan_choice"))
            .order(egui::Order::Foreground)
            .fixed_pos(c.at)
            .show(ui.ctx(), |ui| {
                egui::Frame::popup(ui.style()).show(ui, |ui| {
                    for name in &items {
                        if ui.selectable_label(*name == selected, name).clicked() {
                            chosen = Some(name.clone());
                        }
                    }
                });
            });
        if let Some(name) = chosen {
            batches.push(vec![ArtisanEdit::SetOption {
                node: c.node,
                name: "selected".into(),
                value: Value::Text(name),
            }]);
            self.choice = None;
        } else if ui.input(|i| i.key_pressed(Key::Escape) || i.pointer.any_pressed())
            && !area.response.contains_pointer()
        {
            self.choice = None;
        }
    }
}

/// The names of a drop-down's entries, and the one chosen.
fn entries(node: &Node) -> (Vec<String>, String) {
    let def = home::block(node);
    let text = |name: &str| -> String {
        let given = node.options.get(name);
        let default = || {
            def.as_ref()?
                .options
                .iter()
                .find(|o| o.name == name)
                .map(|o| &o.default)
        };
        match given.or_else(default) {
            Some(Value::Text(t)) => t.clone(),
            _ => String::new(),
        }
    };
    let items: Vec<String> = dropdown_items(&text("items"))
        .into_iter()
        .map(|(name, _)| name)
        .collect();
    let selected = Some(text("selected").trim().to_owned())
        .filter(|s| !s.is_empty())
        .or_else(|| items.first().cloned())
        .unwrap_or_default();
    (items, selected)
}

/// Paints the face of a block, if it has one.
pub(super) fn paint(
    painter: &egui::Painter,
    b: &NodeBox,
    node: &Node,
    cam: &Camera,
    visuals: &egui::Visuals,
) {
    let z = cam.zoom;
    let face = face_rect(b, cam);
    let quiet = visuals.widgets.inactive.bg_fill;
    let text = visuals.text_color();
    match node.ty.as_str() {
        SLIDER => {
            let Some(track) = Track::of(node) else {
                return;
            };
            let share = value(node)
                .and_then(Value::as_number)
                .map_or(0.0, |v| track.share(v));
            let x = egui::lerp(face.x_range(), share);
            let at = egui::pos2(x, face.center().y);
            let line = |to: f32, c| {
                let ends = [face.left_center(), egui::pos2(to, at.y)];
                painter.line_segment(ends, Stroke::new(4.0 * z, c));
            };
            line(face.right(), quiet);
            let accent = crate::ink::line(SELECTED, visuals);
            line(x, accent);
            painter.circle(
                at,
                6.0 * z,
                visuals.window_fill,
                Stroke::new(2.0 * z, accent),
            );
        }
        TOGGLE => {
            let on = matches!(value(node), Some(Value::Bool(true)));
            let size = egui::vec2(30.0, 14.0) * z;
            let switch = Rect::from_center_size(face.center(), size);
            let (fill, x) = if on {
                (
                    crate::ink::line(SELECTED, visuals),
                    switch.right() - 7.0 * z,
                )
            } else {
                (quiet, switch.left() + 7.0 * z)
            };
            painter.rect_filled(switch, 7.0 * z, fill);
            painter.circle_filled(egui::pos2(x, switch.center().y), 5.5 * z, text);
        }
        DROPDOWN => {
            painter.rect_filled(face, 3.0 * z, quiet);
            let font = egui::FontId::proportional(11.0 * z);
            painter.text(
                face.left_center() + egui::vec2(6.0 * z, 0.0),
                egui::Align2::LEFT_CENTER,
                entries(node).1,
                font,
                text,
            );
            let tip = face.right_center() - egui::vec2(10.0 * z, -2.0 * z);
            let arrow = [
                tip + egui::vec2(-4.0, -4.0) * z,
                tip,
                tip + egui::vec2(4.0, -4.0) * z,
            ];
            painter.line(arrow.to_vec(), Stroke::new(1.5 * z, text));
        }
        PANEL => {
            painter.rect_filled(face, 3.0 * z, quiet.gamma_multiply(0.5));
            let font = egui::FontId::monospace(10.5 * z);
            for (k, line) in panel_text(node).lines().take(PANEL_LINES).enumerate() {
                let at = face.left_top() + egui::vec2(4.0, 2.0 + view::LINE * k as f32) * z;
                let line: String = line.chars().take(24).collect();
                painter.text(at, egui::Align2::LEFT_TOP, line, font.clone(), text);
            }
        }
        _ => {}
    }
}

/// What a text panel holds.
pub(super) fn panel_text(node: &Node) -> String {
    match node.options.get("text") {
        Some(Value::Text(t)) => t.clone(),
        _ => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_track_gives_round_values_and_keeps_its_ends() {
        let t = Track {
            lo: 60.0,
            hi: 300.0,
            integer: false,
        };
        assert_eq!((t.at(-1.0), t.at(2.0)), (60.0, 300.0));
        assert_eq!(t.at(0.5), 180.0);
        assert_eq!(t.at(0.12345), 90.0);
        let small = Track {
            lo: 0.0,
            hi: 1.0,
            integer: false,
        };
        assert_eq!(small.at(0.30004), 0.3);
        let whole = Track {
            lo: 3.0,
            hi: 24.0,
            integer: true,
        };
        assert_eq!(whole.at(0.33), 10.0);
        assert!((t.share(180.0) - 0.5).abs() < 1e-6);
    }
}
