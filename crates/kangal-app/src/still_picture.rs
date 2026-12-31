// SPDX-License-Identifier: AGPL-3.0-or-later
//! The last picture of the window, shown while the workspace is away on a
//! long operation (docs/design/long-operations.md): what was painted, which
//! areas were open and which field had the keyboard, so that the window
//! looks and types on as if nothing had happened when the workspace is back.

use eframe::egui::{self, epaint::ClippedShape, Id, LayerId, Rect};

/// A frame of the window, kept.
pub(super) struct Still {
    shapes: Vec<ClippedShape>,
    areas: Vec<LayerId>,
    focus: Option<Id>,
    pixels_per_point: f32,
    /// When it was taken, in the window's time.
    pub(super) taken: f64,
}

impl Still {
    /// Keeps what this frame painted; called at its end.
    pub(super) fn take(ctx: &egui::Context) -> Still {
        let (order, to_global, areas, focus): (Vec<LayerId>, _, _, _) = ctx.memory(|m| {
            (
                m.layer_ids().collect(),
                m.to_global.clone(),
                m.areas().visible_layer_ids().into_iter().collect(),
                m.focused(),
            )
        });
        let mut painted = ctx.graphics(Clone::clone);
        Still {
            shapes: painted.drain(&order, &to_global),
            areas,
            focus,
            pixels_per_point: ctx.pixels_per_point(),
            taken: ctx.input(|i| i.time),
        }
    }

    /// Paints the picture behind everything of this frame, and keeps the
    /// open areas open (they would fade in again) and the keyboard where it
    /// was.
    pub(super) fn show(&self, ctx: &egui::Context) {
        if self.pixels_per_point == ctx.pixels_per_point() {
            ctx.graphics_mut(|g| {
                let list = g.entry(LayerId::background());
                for shape in &self.shapes {
                    let at = list.add(shape.clip_rect, egui::Shape::Noop);
                    list.mutate_shape(at, |s| *s = shape.clone());
                }
            });
        }
        for &layer in &self.areas {
            if let Some(state) = egui::AreaState::load(ctx, layer.id) {
                ctx.memory_mut(|m| m.areas_mut().set_state(layer, state));
            }
        }
        if let Some(id) = self.focus {
            ctx.check_for_id_clash(id, Rect::NOTHING, "field");
        }
    }
}
