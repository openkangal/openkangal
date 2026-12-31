// SPDX-License-Identifier: AGPL-3.0-or-later
//! Painting the Artisan canvas (docs/design/artisan-core.md §11): groups, wires,
//! nodes, the wire being drawn, the selection box, messages, hover texts.

use super::*;

impl ArtisanCanvas {
    pub(super) fn paint(
        &self,
        ui: &egui::Ui,
        lang: Lang,
        graph: &GraphDoc,
        boxes: &[NodeBox],
        pointer: Option<Pos2>,
        target: &Hit,
    ) {
        let rect = self.rect;
        let painter = ui.painter_at(rect);
        let visuals = ui.visuals();
        painter.rect_filled(rect, 0.0, visuals.extreme_bg_color);
        node_canvas::paint_grid(
            &painter,
            rect,
            &self.cam,
            visuals.widgets.noninteractive.bg_stroke.color,
        );
        let z = self.cam.zoom;
        self.paint_groups(&painter, graph, boxes, visuals);
        let report = self.report.as_ref().map(|c| &c.report);
        self.paint_wires(&painter, boxes, visuals);
        self.paint_hubs(&painter, lang, visuals);
        // Nodes.
        let cached = tr(lang, "ac_profile_cached");
        for b in boxes {
            let r = report.and_then(|r| r.node(b.id));
            // An input node shows its first value in its header.
            let subtitle = b
                .def
                .as_ref()
                .filter(|d| d.group == kangal_core::artisan::engine::node::Group::Input)
                .and_then(|_| r?.outputs.first())
                // One that stands at its port already is not said twice.
                .filter(|o| o.shown.is_none())
                .and_then(|o| o.first.first().cloned());
            let millis = self
                .profile
                .as_ref()
                .and_then(|p| view::millis_text(p, b.id, cached))
                .or_else(|| view::took_text(r?).filter(|_| self.times))
                .or_else(|| r?.course.clone());
            view::paint_node(
                &painter,
                b,
                &self.cam,
                self.selected.contains(&b.id),
                r,
                millis,
                subtitle,
                visuals,
            );
            if let Some(node) = graph.graph.node(b.id).filter(|_| z >= view::NEAR) {
                faces::paint(&painter, b, node, &self.cam, visuals);
                setting_rows::paint(&painter, b, node, &self.cam, visuals);
            }
        }
        // The wire being drawn, red with the reason where it cannot go.
        let wiring = match &self.drag {
            Drag::Wire { from, start, .. } => {
                let port = view::find_port(boxes, from, true);
                // From where a wire was taken hold of, else from the dot.
                let start = start.map(|p| self.cam.to_screen(p));
                port.map(|p| (p, true, start.unwrap_or(p.at)))
            }
            Drag::WireBack(to) => view::find_port(boxes, to, false).map(|p| (p, false, p.at)),
            _ => None,
        };
        if let (Some((port, from_output, start)), Some(p)) = (wiring, pointer) {
            let other = match (target, from_output) {
                (Hit::Input(r), true) => view::find_port(boxes, r, false),
                (Hit::Output(r), false) => view::find_port(boxes, r, true),
                _ => None,
            };
            let (out, inp) = if from_output {
                (Some(port), other)
            } else {
                (other, Some(port))
            };
            let refused = match (out, inp) {
                (Some(o), Some(i)) if !can_convert_types(o.ty, i.ty) => Some(
                    tr(lang, "ac_cannot_wire")
                        .replacen("{}", &o.name, 1)
                        .replacen("{}", o.ty.name(), 1)
                        .replacen("{}", &format!("{} ({})", i.name, i.ty.name()), 1),
                ),
                _ => None,
            };
            let end = other.map_or(p, |o| o.at);
            let colour = if refused.is_some() {
                view::REFUSED
            } else {
                view::type_colour(port.ty)
            };
            let colour = crate::ink::line(colour, visuals);
            let (a, b) = if from_output {
                (start, end)
            } else {
                (end, start)
            };
            let stroke = Stroke::new((2.0 * z).clamp(1.0, 4.0), colour);
            node_canvas::paint_loose_wire(&painter, a, b, stroke);
            if let Some(text) = refused {
                let font = egui::FontId::proportional(12.0);
                let galley = painter.layout_no_wrap(text, font, Color32::WHITE);
                let at = p + egui::vec2(14.0, 10.0);
                let r = Rect::from_min_size(at, galley.size()).expand(4.0);
                let plate = match visuals.dark_mode {
                    true => view::REFUSED.gamma_multiply(0.9),
                    false => crate::ink::text(view::REFUSED, visuals),
                };
                painter.rect_filled(r, 3.0, plate);
                painter.galley(at, galley, Color32::WHITE);
            }
        }
        if let (Drag::Box { start, .. }, Some(p)) = (&self.drag, pointer) {
            let r = Rect::from_two_pos(*start, p);
            painter.rect_filled(r, 0.0, view::SELECTED.gamma_multiply(0.12));
            painter.rect_stroke(
                r,
                0.0,
                Stroke::new(1.0, crate::ink::line(view::SELECTED, visuals)),
                egui::StrokeKind::Inside,
            );
        }
        if graph.graph.nodes.is_empty() {
            painter.text(
                rect.center(),
                egui::Align2::CENTER_CENTER,
                tr(
                    lang,
                    match self.home {
                        Some(Home::Design(_)) => "graph_start",
                        Some(Home::Diagram(_)) => "blocks_start",
                        _ => "ac_empty_hint",
                    },
                ),
                egui::FontId::proportional(15.0),
                visuals.weak_text_color(),
            );
        }
        if let Some((text, at)) = &self.message {
            let now = ui.input(|i| i.time);
            if now - at < MESSAGE_SECONDS {
                painter.text(
                    rect.left_bottom() + egui::vec2(10.0, -10.0),
                    egui::Align2::LEFT_BOTTOM,
                    text,
                    egui::FontId::proportional(13.0),
                    crate::tree_icons::failed_text(visuals.dark_mode),
                );
                ui.ctx()
                    .request_repaint_after(std::time::Duration::from_millis(500));
            }
        }
    }

    /// What is under the cursor, on hover: a node's summary and state, a
    /// port's type and its values.
    pub(super) fn tooltip(
        &self,
        resp: egui::Response,
        lang: Lang,
        graph: &GraphDoc,
        boxes: &[NodeBox],
        hit: &Hit,
    ) {
        let report = self.report.as_ref().map(|c| &c.report);
        let text = match hit {
            Hit::Node(n) => {
                let Some(b) = boxes.iter().find(|b| b.id == *n) else {
                    return;
                };
                let mut t = match &b.def {
                    Some(d) => format!("{} #{}\n{}", d.title, n, d.summary),
                    None => tr(lang, "ac_missing_type").replacen("{}", &b.title, 1),
                };
                // On the block and round it there may be room for a part of them.
                let own = report.and_then(|r| r.node(*n));
                if let Some(label) = own.and_then(|r| r.label.as_ref()) {
                    t.insert_str(0, &format!("{label}\n"));
                }
                if let Some(place) = own.and_then(|r| r.caption.as_ref()) {
                    t.push('\n');
                    t.push_str(place);
                }
                if let Some(course) = own.and_then(|r| r.course.as_ref()) {
                    t.push('\n');
                    t.push_str(course);
                }
                if let Some(s) = own.and_then(view::state_text) {
                    t.push_str("\n\n");
                    t.push_str(&s);
                }
                t
            }
            Hit::Output(p) | Hit::Input(p) => {
                let output = matches!(hit, Hit::Output(_));
                let Some(port) = view::find_port(boxes, p, output) else {
                    return;
                };
                let mut t = format!(
                    "{}: {} ({})\n{}",
                    port.named(),
                    port.ty.name(),
                    view::access_name(port.access),
                    port.summary
                );
                // The values on the port: its own, or those wired into it.
                let sources: Vec<PortRef> = if output {
                    vec![p.clone()]
                } else {
                    self.wired_into(graph, p)
                };
                let own = report.and_then(|r| r.node(p.node));
                let typed = own.and_then(|r| r.typed.iter().find(|t| t.0 == p.port));
                if let Some((_, value)) = typed.filter(|_| !output) {
                    t.push('\n');
                    t.push_str(value);
                }
                if !output && self.is_fed_back(p) {
                    t.push('\n');
                    t.push_str(tr(lang, "graph_from_before"));
                }
                for s in sources {
                    if let Some(pre) = report.and_then(|r| r.output(&s)) {
                        t.push('\n');
                        t.push_str(&pre.line());
                    }
                }
                t
            }
            Hit::Empty => {
                let lines = resp.hover_pos().and_then(|p| self.design_at(p));
                let Some(lines) = lines else { return };
                format!("{}\n\n{}", lines.join("\n"), tr(lang, "graph_design_tip"))
            }
        };
        resp.on_hover_text_at_pointer(text);
    }
}
