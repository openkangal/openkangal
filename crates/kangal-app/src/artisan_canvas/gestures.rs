// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the end of a drag on the Artisan canvas does
//! (docs/design/artisan-core.md §11): wiring, unwiring, moving nodes, selecting
//! by a box.

use super::*;

impl ArtisanCanvas {
    /// A drag ended: report what it did.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn drop(
        &mut self,
        drag: Drag,
        target: &Hit,
        graph: &GraphDoc,
        modifiers: egui::Modifiers,
        pointer: Option<Pos2>,
        boxes: &[NodeBox],
        batches: &mut Vec<Vec<ArtisanEdit>>,
    ) {
        let wired = |from: &PortRef, to: &PortRef| self.wired_into(graph, to).contains(from);
        // Onto input `to` from output `from`: the new wire replaces the
        // input's wires, Shift keeps them, Ctrl takes this wire away.
        let wire_to = |from: &PortRef, to: &PortRef, batch: &mut Vec<ArtisanEdit>| {
            if modifiers.command {
                if wired(from, to) {
                    batch.push(ArtisanEdit::Disconnect {
                        from: from.clone(),
                        to: to.clone(),
                    });
                }
                return;
            }
            let others = self.wired_into(graph, to).into_iter().filter(|w| w != from);
            let take_out = others.filter(|_| !modifiers.shift);
            let take_out = take_out.map(|from| ArtisanEdit::Disconnect {
                from,
                to: to.clone(),
            });
            let connect = (!wired(from, to)).then(|| ArtisanEdit::Connect {
                from: from.clone(),
                to: to.clone(),
            });
            if self.is_fed_back(to) {
                // It takes no other wire as long as it has this one.
                batch.extend(take_out.chain(connect));
            } else {
                batch.extend(connect.into_iter().chain(take_out));
            }
        };
        let mut batch = Vec::new();
        match drag {
            Drag::Wire { from, detached, .. } => match (target, &detached) {
                (Hit::Input(to), Some(d)) if to == d => {}
                (Hit::Input(to), _) => {
                    wire_to(&from, to, &mut batch);
                    if let Some(d) = detached {
                        batch.push(ArtisanEdit::Disconnect { from, to: d });
                    }
                }
                (_, Some(d)) => batch.push(ArtisanEdit::Disconnect {
                    from,
                    to: d.clone(),
                }),
                _ => {}
            },
            Drag::WireBack(to) => {
                if let Hit::Output(from) = target {
                    wire_to(from, &to, &mut batch);
                }
            }
            Drag::Note(i, d) => batch.extend(Self::moved_note(graph, i, d)),
            Drag::Nodes(d) if d != Vec2::ZERO => {
                let at = view::positions(graph);
                for n in &self.selected {
                    if let Some(p) = at.get(n) {
                        let p = *p + d;
                        batch.push(ArtisanEdit::Move {
                            node: *n,
                            at: [p.x.round(), p.y.round()],
                        });
                    }
                }
            }
            Drag::Box { start, additive } => {
                let r = Rect::from_two_pos(start, pointer.unwrap_or(start));
                if !additive {
                    self.selected.clear();
                }
                self.selected
                    .extend(boxes.iter().filter(|b| b.rect.intersects(r)).map(|b| b.id));
            }
            _ => {}
        }
        if !batch.is_empty() {
            batches.push(batch);
        }
    }
}
