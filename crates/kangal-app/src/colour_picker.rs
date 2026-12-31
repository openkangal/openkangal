// SPDX-License-Identifier: AGPL-3.0-or-later
//! The colour picker (docs/design/graphic-properties.md "Colour picker"): the
//! cell of a `FieldValue::Colour` row in any dialog. A swatch with the
//! colour's `#RRGGBB`; a click opens the picker under it: a saturation-value
//! square and a hue bar, R, G, B and hex fields, a row of the standard colours
//! and a row of the colours used last, and Default where the row offers it.
//! Every change is reported as a `Colour` value through the generic dialog
//! path; the session decides what it means.

use eframe::egui::{self, ecolor::Hsva, Color32, Rect, Sense, Shape, Stroke, Vec2};
use kangal_core::command::FieldValue;
use kangal_core::graphics::STANDARD_COLOURS;
use kangal_core::i18n::{tr, Lang};
use kangal_core::options::{hex, parse_hex};

/// How many colours the "last used" row keeps.
const RECENT: usize = 8;
/// Side of the saturation-value square, points.
const SQUARE: f32 = 132.0;
/// Width of the hue bar.
const HUE_BAR: f32 = 16.0;
/// Side of a swatch in the rows of standard and last used colours.
const CHIP: f32 = 16.0;

/// The colours used last, newest first (per window, not stored).
#[derive(Clone, Debug, Default)]
pub struct Recent(pub Vec<[u8; 3]>);

impl Recent {
    pub fn add(&mut self, c: [u8; 3]) {
        self.0.retain(|x| *x != c);
        self.0.insert(0, c);
        self.0.truncate(RECENT);
    }
}

fn color(c: [u8; 3]) -> Color32 {
    Color32::from_rgb(c[0], c[1], c[2])
}

/// The accessible name of the swatch of row `label`.
pub fn swatch_label(lang: Lang, label: &str) -> String {
    format!("{label}: {}", tr(lang, "gp_pick"))
}

/// The picker's own state while open: the HSV being edited (the hue of a
/// grey would be lost in RGB) and the hex text being typed.
#[derive(Clone, Debug)]
struct Open {
    hsva: Hsva,
    text: String,
    /// The pass it was last drawn in: a picker not drawn in the pass before
    /// (its dialog closed) opens closed again.
    pass: u64,
}

/// Draws the value cell of a colour row and returns the new value when the
/// user changed it.
pub fn colour_cell(
    ui: &mut egui::Ui,
    lang: Lang,
    recent: &mut Recent,
    id: egui::Id,
    label: &str,
    value: FieldValue,
) -> Option<FieldValue> {
    let FieldValue::Colour {
        rgb,
        default,
        mixed,
        can_default,
    } = value
    else {
        return None;
    };
    let set = |rgb: [u8; 3]| FieldValue::Colour {
        rgb,
        default: false,
        mixed: false,
        can_default,
    };
    let mut out = None;
    let pass = ui.ctx().cumulative_pass_nr();
    let mut open: Option<Open> = ui
        .data(|d| d.get_temp::<Option<Open>>(id))
        .flatten()
        .filter(|o| o.pass + 1 >= pass);
    ui.vertical(|ui| {
        ui.horizontal(|ui| {
            let (rect, resp) = ui.allocate_exact_size(Vec2::new(40.0, 18.0), Sense::click());
            let text = if mixed {
                tr(lang, "gp_mixed").to_owned()
            } else if default {
                format!("{} ({})", tr(lang, "gp_default"), hex(rgb))
            } else {
                hex(rgb)
            };
            resp.widget_info(|| {
                egui::WidgetInfo::labeled(egui::Role::Button, true, swatch_label(lang, label))
            });
            let painter = ui.painter();
            painter.rect_filled(rect, 3.0, color(rgb));
            painter.rect_stroke(
                rect,
                3.0,
                Stroke::new(1.0, ui.visuals().widgets.noninteractive.fg_stroke.color),
                egui::StrokeKind::Inside,
            );
            if mixed {
                // Diagonal hatching: the selection has several colours.
                let s = Stroke::new(1.0, Color32::from_black_alpha(140));
                for k in 0..5 {
                    let x = rect.left() + 8.0 * k as f32;
                    painter.line_segment(
                        [
                            egui::pos2(x, rect.bottom()),
                            egui::pos2(x + 16.0, rect.top()),
                        ],
                        s,
                    );
                }
            }
            ui.label(text);
            if resp.clicked() {
                open = match open.take() {
                    Some(_) => None,
                    None => Some(Open {
                        hsva: Hsva::from_srgb(rgb),
                        text: hex(rgb),
                        pass,
                    }),
                };
            }
        });
        let Some(state) = open.as_mut() else {
            return;
        };
        // Follow a colour changed elsewhere (an undo, the other rows).
        if state.hsva.to_srgb() != rgb {
            state.hsva = Hsva::from_srgb(rgb);
            state.text = hex(rgb);
        }
        let mut changed: Option<[u8; 3]> = None;
        let mut done = false;
        ui.horizontal(|ui| {
            // Saturation (x) and value (y) of the current hue.
            let (sq, resp) = ui.allocate_exact_size(Vec2::splat(SQUARE), Sense::click_and_drag());
            paint_square(ui.painter(), sq, state.hsva.h);
            let at = egui::pos2(
                sq.left() + state.hsva.s * sq.width(),
                sq.top() + (1.0 - state.hsva.v) * sq.height(),
            );
            ui.painter()
                .circle_stroke(at, 4.0, Stroke::new(1.5, Color32::WHITE));
            if let Some(p) = resp.interact_pointer_pos() {
                if resp.dragged() || resp.clicked() {
                    state.hsva.s = ((p.x - sq.left()) / sq.width()).clamp(0.0, 1.0);
                    state.hsva.v = 1.0 - ((p.y - sq.top()) / sq.height()).clamp(0.0, 1.0);
                    changed = Some(state.hsva.to_srgb());
                }
            }
            done |= resp.drag_stopped() || resp.clicked();
            // The hue.
            let (bar, resp) =
                ui.allocate_exact_size(Vec2::new(HUE_BAR, SQUARE), Sense::click_and_drag());
            paint_hue(ui.painter(), bar);
            let y = bar.top() + state.hsva.h * bar.height();
            ui.painter().line_segment(
                [
                    egui::pos2(bar.left() - 2.0, y),
                    egui::pos2(bar.right() + 2.0, y),
                ],
                Stroke::new(2.0, Color32::WHITE),
            );
            if let Some(p) = resp.interact_pointer_pos() {
                if resp.dragged() || resp.clicked() {
                    state.hsva.h = ((p.y - bar.top()) / bar.height()).clamp(0.0, 0.999);
                    changed = Some(state.hsva.to_srgb());
                }
            }
            done |= resp.drag_stopped() || resp.clicked();
            // R, G, B and hex.
            ui.vertical(|ui| {
                let mut c = rgb;
                for (i, name) in ["R", "G", "B"].into_iter().enumerate() {
                    ui.horizontal(|ui| {
                        ui.label(name);
                        let r = ui.add(egui::DragValue::new(&mut c[i]).range(0..=255));
                        if r.changed() {
                            changed = Some(c);
                        }
                        done |= r.drag_stopped() || r.lost_focus();
                    });
                }
            });
        });
        // Hex, and back to the inherited colour.
        ui.horizontal(|ui| {
            let r = ui.add(
                egui::TextEdit::singleline(&mut state.text)
                    .desired_width(70.0)
                    .font(egui::TextStyle::Monospace),
            );
            if r.lost_focus() {
                match parse_hex(&state.text) {
                    Some(c) => {
                        changed = Some(c);
                        done = true;
                    }
                    None => state.text = hex(rgb),
                }
            }
            if can_default
                && ui
                    .add_enabled(!default, egui::Button::new(tr(lang, "gp_default")))
                    .clicked()
            {
                out = Some(FieldValue::Colour {
                    rgb,
                    default: true,
                    mixed: false,
                    can_default,
                });
            }
        });
        // The standard colours, then the last used ones.
        let mut chips = |ui: &mut egui::Ui, colours: &[[u8; 3]], prefix: &str| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 3.0;
                for c in colours {
                    let (r, resp) = ui.allocate_exact_size(Vec2::splat(CHIP), Sense::click());
                    ui.painter().rect_filled(r, 2.0, color(*c));
                    let ring = if *c == rgb && !default {
                        Stroke::new(2.0, Color32::WHITE)
                    } else {
                        Stroke::new(1.0, Color32::from_gray(90))
                    };
                    ui.painter()
                        .rect_stroke(r, 2.0, ring, egui::StrokeKind::Outside);
                    let name = format!("{prefix}{}", hex(*c));
                    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &name));
                    if resp.clicked() {
                        changed = Some(*c);
                        done = true;
                    }
                }
            });
        };
        let standard: Vec<[u8; 3]> = STANDARD_COLOURS.iter().map(|(_, c)| *c).collect();
        chips(ui, &standard, "");
        if !recent.0.is_empty() {
            ui.label(egui::RichText::new(tr(lang, "gp_recent")).small().weak());
            let last = recent.0.clone();
            let prefix = format!("{}: ", tr(lang, "gp_recent"));
            chips(ui, &last, &prefix);
        }
        if let Some(c) = changed {
            state.hsva = if Hsva::from_srgb(c).to_srgb() == state.hsva.to_srgb() {
                state.hsva
            } else {
                Hsva::from_srgb(c)
            };
            state.text = hex(c);
            if c != rgb || default || mixed {
                out = Some(set(c));
            }
        }
        if done {
            if let Some(FieldValue::Colour {
                rgb,
                default: false,
                ..
            }) = out.or(changed.map(set))
            {
                recent.add(rgb);
            }
        }
    });
    if let Some(o) = open.as_mut() {
        o.pass = pass;
    }
    ui.data_mut(|d| d.insert_temp(id, open));
    out
}

/// The saturation-value square of hue `h`: white top left, the pure hue top
/// right, black at the bottom.
fn paint_square(painter: &egui::Painter, rect: Rect, h: f32) {
    const N: usize = 12;
    let mut mesh = egui::Mesh::default();
    for j in 0..=N {
        for i in 0..=N {
            let (s, v) = (i as f32 / N as f32, 1.0 - j as f32 / N as f32);
            let c = Hsva::new(h, s, v, 1.0).to_srgb();
            mesh.colored_vertex(
                egui::pos2(
                    rect.left() + s * rect.width(),
                    rect.top() + (1.0 - v) * rect.height(),
                ),
                color(c),
            );
        }
    }
    let w = (N + 1) as u32;
    for j in 0..N as u32 {
        for i in 0..N as u32 {
            let a = j * w + i;
            mesh.add_triangle(a, a + 1, a + w);
            mesh.add_triangle(a + 1, a + w + 1, a + w);
        }
    }
    painter.add(Shape::mesh(mesh));
}

/// The hue bar, red at the top through the hues back to red.
fn paint_hue(painter: &egui::Painter, rect: Rect) {
    const N: usize = 24;
    let mut mesh = egui::Mesh::default();
    for k in 0..=N {
        let h = k as f32 / N as f32;
        let c = color(Hsva::new(h.min(0.999), 1.0, 1.0, 1.0).to_srgb());
        let y = rect.top() + h * rect.height();
        mesh.colored_vertex(egui::pos2(rect.left(), y), c);
        mesh.colored_vertex(egui::pos2(rect.right(), y), c);
    }
    for k in 0..N as u32 {
        let a = 2 * k;
        mesh.add_triangle(a, a + 1, a + 2);
        mesh.add_triangle(a + 1, a + 3, a + 2);
    }
    painter.add(Shape::mesh(mesh));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_last_used_colours_keep_eight_newest_first_without_repeats() {
        let mut r = Recent::default();
        for i in 0..10u8 {
            r.add([i, 0, 0]);
        }
        assert_eq!(r.0.len(), RECENT);
        assert_eq!(r.0[0], [9, 0, 0]);
        r.add([5, 0, 0]);
        assert_eq!(r.0[0], [5, 0, 0]);
        assert_eq!(r.0.iter().filter(|c| **c == [5, 0, 0]).count(), 1);
    }

    #[test]
    fn hsv_round_trips_the_standard_colours() {
        for (_, c) in STANDARD_COLOURS {
            assert_eq!(Hsva::from_srgb(*c).to_srgb(), *c);
        }
    }
}
