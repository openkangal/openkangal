// SPDX-License-Identifier: AGPL-3.0-or-later
//! The menus of the Artisan canvas (docs/design/artisan-core.md §11): what a right
//! click on an input, an output, a node or empty canvas offers.

use super::*;

impl ArtisanCanvas {
    /// The menu of what was right-clicked: an input's flags, unwiring and
    /// extracting its values to an input node; publishing an output;
    /// deleting a node.
    pub(super) fn context_menu(
        &mut self,
        ui: &mut egui::Ui,
        lang: Lang,
        graph: &GraphDoc,
        hit: &Hit,
        batches: &mut Vec<Vec<ArtisanEdit>>,
    ) {
        match hit {
            Hit::Input(p) => {
                let Some(node) = graph.graph.node(p.node) else {
                    return;
                };
                let def = home::block(node);
                let Some(spec) = def.as_ref().and_then(|d| d.input(&p.port)) else {
                    return;
                };
                let flags = node.flags.get(&p.port).copied().unwrap_or_default();
                let mut f = flags;
                ui.checkbox(&mut f.graft, tr(lang, "ac_graft"));
                ui.checkbox(&mut f.flatten, tr(lang, "ac_flatten"));
                ui.checkbox(&mut f.simplify, tr(lang, "ac_simplify"));
                ui.checkbox(&mut f.reverse, tr(lang, "ac_reverse"));
                if f != flags {
                    batches.push(vec![ArtisanEdit::SetFlags {
                        node: p.node,
                        port: p.port.clone(),
                        flags: f,
                    }]);
                }
                ui.separator();
                let wired = self.wired_into(graph, p);
                let take_out = || {
                    wired.iter().map(|from| ArtisanEdit::Disconnect {
                        from: from.clone(),
                        to: p.clone(),
                    })
                };
                if ui
                    .add_enabled(
                        !wired.is_empty(),
                        egui::Button::new(tr(lang, "ac_disconnect")),
                    )
                    .clicked()
                {
                    batches.push(take_out().collect());
                    ui.close();
                }
                let is_drawn = matches!(self.home, Some(Home::Diagram(_)));
                if !is_drawn && ui.button(tr(lang, "ac_extract")).clicked() {
                    use kangal_core::artisan::engine::ValueType as T;
                    let ty = match spec.ty {
                        T::Integer => "input.integer@1",
                        T::Bool => "input.boolean@1",
                        T::Text | T::Point | T::Vector | T::Plane => "input.text@1",
                        _ => "input.number@1",
                    };
                    let values = node
                        .constants
                        .get(&p.port)
                        .cloned()
                        .or_else(|| spec.default.clone().map(|d| vec![d]))
                        .unwrap_or_default();
                    let at = view::positions(graph)
                        .get(&p.node)
                        .copied()
                        .unwrap_or(Pos2::ZERO)
                        - egui::vec2(view::NODE_W + 60.0, 0.0);
                    let mut batch = vec![ArtisanEdit::AddNode {
                        ty: ty.into(),
                        at: Some([at.x.round(), at.y.round()]),
                    }];
                    if !values.is_empty() {
                        batch.push(ArtisanEdit::SetConstant {
                            node: NEW,
                            port: "value".into(),
                            values,
                        });
                    }
                    batch.push(ArtisanEdit::Connect {
                        from: PortRef::new(NEW, "value"),
                        to: p.clone(),
                    });
                    batch.extend(take_out());
                    batches.push(batch);
                    ui.close();
                }
            }
            // A design graph hands its values to no part.
            Hit::Output(_) if self.is_design() => {}
            Hit::Output(p) => {
                let name = inspector::unique_name(graph, &p.port);
                for (kind, key) in [
                    (
                        kangal_core::artisan::engine::OutputKind::Number,
                        "ac_publish_number",
                    ),
                    (
                        kangal_core::artisan::engine::OutputKind::Point,
                        "ac_publish_point",
                    ),
                ] {
                    let text = format!("{} {}", tr(lang, "ac_publish"), tr(lang, key));
                    if ui.button(text).clicked() {
                        batches.push(vec![ArtisanEdit::Publish {
                            name: name.clone(),
                            kind,
                            from: p.clone(),
                        }]);
                        ui.close();
                    }
                }
            }
            Hit::Node(n) => {
                self.block_menu(ui, lang, graph, *n, batches);
                if ui.button(tr(lang, "ac_copy")).clicked() {
                    if !self.selected.contains(n) {
                        self.selected = BTreeSet::from([*n]);
                    }
                    if let Some(text) = self.copy(graph) {
                        ui.ctx().copy_text(text);
                    }
                    ui.close();
                }
                if ui.button(tr(lang, "ac_delete")).clicked() {
                    let nodes: Vec<NodeId> = if self.selected.contains(n) {
                        self.selected.iter().copied().collect()
                    } else {
                        vec![*n]
                    };
                    batches.push(
                        nodes
                            .into_iter()
                            .map(|node| ArtisanEdit::RemoveNode { node })
                            .collect(),
                    );
                    ui.close();
                }
            }
            Hit::Empty => {
                self.wire_menu(ui, lang, batches);
                let at = ui
                    .ctx()
                    .input(|i| i.pointer.press_origin())
                    .map_or(Pos2::ZERO, |p| self.cam.to_graph(p));
                if ui
                    .add_enabled(
                        self.clipboard.is_some(),
                        egui::Button::new(tr(lang, "ac_paste")),
                    )
                    .clicked()
                {
                    if let Some(e) = self.paste(None, at) {
                        batches.push(vec![e]);
                    }
                    ui.close();
                }
                let many = graph.graph.nodes.len() > 1;
                let by_wires = egui::Button::new(tr(lang, "aw_by_wires"));
                if ui.add_enabled(many, by_wires).clicked() {
                    batches.push(self.arrange_by_wires(graph, &BTreeSet::new()));
                    ui.close();
                }
                if ui.checkbox(&mut self.times, tr(lang, "aw_times")).clicked() {
                    ui.close();
                }
                if ui.button(tr(lang, "aw_add_note")).clicked() {
                    let place = self.cam.to_screen(at);
                    self.type_label(graph, labels::Label::NewNote(at), place);
                    ui.close();
                }
                if !self.is_design()
                    && ui
                        .button(tr(lang, "ac_from_selection"))
                        .on_hover_text(tr(lang, "ac_from_selection_tip"))
                        .clicked()
                {
                    self.dropped = Some((None, at));
                    ui.close();
                }
            }
        }
    }
}
