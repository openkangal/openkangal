// SPDX-License-Identifier: AGPL-3.0-or-later
//! Notes of the Part (`drw_part_notes`, docs/design/part-notes.md, "In a
//! drawing"): takes the notes on the faces of the parts shown into the views
//! that show them best, each once. What they say stays with the part.

use crate::command::{Command, Cx, Field, FieldValue, Flow, ListRow, Request, SelItem};
use crate::drawing::{self, ItemId, View};
use crate::drawing_dim::{Attach, GdtNote, DEFAULT_OFFSET};
use crate::drawing_part_notes::{best_view, PartNote};
use crate::i18n::Lang;
use glam::DVec2;

const LIST: &str = "f_drw_part_notes";
const TAKE: &str = "f_drw_part_note_take";

struct Offered {
    note: PartNote,
    view: ItemId,
    row: String,
    take: bool,
}

#[derive(Default)]
pub struct PartNotesTool {
    offered: Vec<Offered>,
    /// The notes no view shows.
    unseen: usize,
    chosen: Option<usize>,
}

/// Has a view of document `source` note `id` already?
fn taken(views: &[&View], source: &str, id: u32) -> bool {
    let of = |v: &&&View| v.source.as_deref() == Some(source);
    let has = |n: &GdtNote| matches!(n.attach, Attach::Part { note, .. } if note == id);
    views.iter().filter(of).any(|v| v.gdt.iter().any(has))
}

impl PartNotesTool {
    fn offer(&mut self, cx: &Cx) -> Result<(), &'static str> {
        let d = cx.doc.drawing().ok_or("err_drw_no_drawing")?;
        let views: Vec<&View> = d.views().collect();
        let mut sources: Vec<&str> = Vec::new();
        for id in views.iter().filter_map(|v| v.source.as_deref()) {
            if !sources.contains(&id) {
                sources.push(id);
            }
        }
        for id in sources {
            let Some(source) = cx.drawing.get(id) else {
                continue;
            };
            // Unfolded, the faces are elsewhere.
            let of = |v: &&&View| v.source.as_deref() == Some(id) && !v.look.unfolded;
            for note in source
                .notes
                .iter()
                .filter(|n| !n.stays && !taken(&views, id, n.id))
            {
                let Some(view) = best_view(note, views.iter().filter(of).copied()) else {
                    self.unseen += 1;
                    continue;
                };
                let says = GdtNote {
                    id: 0,
                    kind: note.kind.clone(),
                    attach: Attach::Part {
                        note: note.id,
                        at: [0.0; 2],
                    },
                    at: [0.0; 2],
                    lost: false,
                };
                self.offered.push(Offered {
                    note: note.clone(),
                    view: view.id,
                    row: format!("{}: {}", view.name, says.label()),
                    take: true,
                });
            }
        }
        match (self.offered.is_empty(), self.unseen) {
            (true, 0) => Err("err_drw_no_part_notes"),
            (true, _) => Err("err_drw_part_notes_unseen"),
            _ => Ok(()),
        }
    }
}

impl Command for PartNotesTool {
    fn id(&self) -> &'static str {
        "drw_part_notes"
    }

    fn prompt(&self) -> &'static str {
        "prompt_drw_part_notes"
    }

    fn request(&self) -> Request {
        Request {
            dialog: true,
            ..Default::default()
        }
    }

    fn begin(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        self.offer(cx)?;
        Ok(Flow::Continue)
    }

    fn fields(&self) -> Vec<Field> {
        let mut out = vec![Field {
            key: LIST,
            value: FieldValue::List {
                rows: self.offered.len(),
                selected: self.chosen,
            },
        }];
        let chosen = self.chosen.and_then(|i| self.offered.get(i));
        out.extend(chosen.map(|o| Field {
            key: TAKE,
            value: FieldValue::Bool(o.take),
        }));
        if self.unseen > 0 {
            out.push(Field {
                key: "f_drw_part_notes_unseen",
                value: FieldValue::Count(self.unseen),
            });
        }
        out
    }

    fn rows(&self, _key: &str) -> Vec<ListRow> {
        let one = |o: &Offered| {
            let mark = if o.take { "\u{2022} " } else { "" };
            ListRow {
                key: "",
                items: Vec::new(),
                text: Some(format!("{mark}{}", o.row)),
            }
        };
        self.offered.iter().map(one).collect()
    }

    fn select_row(&mut self, _cx: &mut Cx, _key: &str, row: Option<usize>) {
        self.chosen = row.filter(|i| *i < self.offered.len());
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        let chosen = self.chosen.and_then(|i| self.offered.get_mut(i));
        if let (TAKE, FieldValue::Bool(on), Some(o)) = (key, value, chosen) {
            o.take = on;
        }
    }

    fn text(&self, _key: &str, _lang: Lang) -> String {
        String::new()
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        if !self.offered.iter().any(|o| o.take) {
            return Err("err_drw_part_notes_none");
        }
        cx.doc.checkpoint();
        let d = cx.doc.drawing_mut().ok_or("err_drw_no_drawing")?;
        let mut made = Vec::new();
        for o in self.offered.iter().filter(|o| o.take) {
            let id = d.take_id();
            let Some(v) = d.view_mut(o.view) else {
                continue;
            };
            let foot = v.frame.view_frame().to_plane(o.note.at);
            // One above the other, so that they can be read before they are
            // dragged into place.
            let there = v
                .gdt
                .iter()
                .filter(|n| matches!(n.attach, Attach::Part { .. }));
            let step = (1 + there.count()) as f64;
            let off = DVec2::new(1.0, step) * (DEFAULT_OFFSET / v.scale);
            v.gdt.push(GdtNote {
                id,
                kind: o.note.kind.clone(),
                attach: Attach::Part {
                    note: o.note.id,
                    at: foot.to_array(),
                },
                at: (foot + off).to_array(),
                lost: false,
            });
            made.push(SelItem::Feature(drawing::item(id)));
        }
        cx.selection = made;
        Ok(Flow::Finish)
    }
}
