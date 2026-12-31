// SPDX-License-Identifier: AGPL-3.0-or-later
//! Feedback wires of a design graph on the canvas
//! (docs/design/design-loop.md, "Closed loops"): a wire that would close a
//! circle is offered as one that carries the value of the round before.

use super::*;
use kangal_core::artisan::engine::Value;
use kangal_core::design_loop::LoopEdit;

/// A wire that would close a circle, waiting for its first value.
#[derive(Debug)]
pub(super) struct Offer {
    from: PortRef,
    to: PortRef,
    start: String,
    fresh: bool,
}

impl ArtisanCanvas {
    /// The outputs wired into `to`, over the rounds too.
    pub(super) fn wired_into(&self, graph: &GraphDoc, to: &PortRef) -> Vec<PortRef> {
        let wires = graph.graph.wires.iter();
        let own = wires.filter(|w| w.to == *to).map(|w| &w.from);
        let back = self.feedback.iter().filter(|f| f.to == *to);
        own.chain(back.map(|f| &f.from)).cloned().collect()
    }

    /// Whether what goes into `to` comes from the round before.
    pub(super) fn is_fed_back(&self, to: &PortRef) -> bool {
        self.feedback.iter().any(|f| f.to == *to)
    }

    /// Offers `e`, a wire the graph refused, as a feedback wire if it would
    /// close a circle. The value in the input now is the first one.
    pub(super) fn offer_back(&mut self, session: &Session, e: &ArtisanEdit) -> bool {
        let ArtisanEdit::Connect { from, to } = e else {
            return false;
        };
        if !session.graph_closes_circle(from, to) {
            return false;
        }
        let node = session.design_graph().ok();
        let node = node.and_then(|own| own.graph.graph().node(to.node));
        let typed = node.and_then(|n| n.constants.get(&to.port)?.first());
        self.offer = Some(Offer {
            from: from.clone(),
            to: to.clone(),
            start: typed.map_or_else(String::new, Value::to_string),
            fresh: true,
        });
        true
    }

    /// The offer at its input: a first value and a button.
    pub(super) fn show_offer(&mut self, ui: &egui::Ui, session: &mut Session, now: f64) {
        let Some(offer) = &mut self.offer else {
            return;
        };
        let lang = session.lang;
        let at = view::find_port(&self.boxes, &offer.to, false).map(|p| p.at);
        let at = at.unwrap_or(self.rect.center()) + egui::vec2(-60.0, 14.0);
        let (mut make, mut leave) = (false, false);
        let area = egui::Area::new(egui::Id::unique("artisan_feedback"))
            .order(egui::Order::Foreground)
            .fixed_pos(at)
            .show(ui.ctx(), |ui| {
                egui::Frame::popup(ui.style()).show(ui, |ui| {
                    ui.set_max_width(260.0);
                    ui.label(tr(lang, "graph_offer_back"));
                    ui.horizontal(|ui| {
                        let label = ui.label(tr(lang, "graph_offer_start")).id;
                        let line = egui::TextEdit::singleline(&mut offer.start);
                        let line = ui.add(line.desired_width(70.0)).labelled_by(label);
                        if std::mem::take(&mut offer.fresh) {
                            line.request_focus();
                        }
                        make = ui.button(tr(lang, "graph_offer_make")).clicked();
                    });
                });
            });
        make |= ui.input(|i| i.key_pressed(Key::Enter));
        leave |= ui.input(|i| i.key_pressed(Key::Escape));
        leave |= ui.input(|i| i.pointer.any_pressed()) && !area.response.contains_pointer();
        if make {
            let start = offer.start.trim();
            let start = (!start.is_empty()).then(|| Value::Text(start.to_owned()));
            let edit = LoopEdit::ConnectBack {
                from: offer.from.clone(),
                to: offer.to.clone(),
                start: start.into_iter().collect(),
            };
            match session.graph_edit(&edit) {
                Ok(_) => leave = true,
                Err(why) => self.message = Some((why, now)),
            }
        }
        if leave {
            self.offer = None;
        }
    }
}
