// SPDX-License-Identifier: AGPL-3.0-or-later
//! The sections kept with a product, and where two parts overlap in a cut
//! (docs/design/assembly.md, "Kept sections"). The window works on copies of
//! the kept ones; OK writes them.

use super::hold::Hold;
use super::Sectioning;
use crate::clash::thread_wall;
use crate::command::{Cx, Field, FieldValue, ListRow, Pick, SelItem, Shaded};
use crate::commands::asm_pick::{choose_stored, Chosen};
use crate::kept_cuts::{free_name, overlap_pieces, Across, KeptCut, Overlap};
use crate::product::{constraint_item, part_of, view_id};
use glam::{DVec2, DVec3};
use kangal_kernel::hlr::ViewFrame;
use std::sync::Arc;

/// Parts that overlap by no more than this, mm, only touch: the band of Check
/// Clash.
const BAND: f64 = 2.0 * crate::clash::DEFAULT_SAG;
/// The colour of an overlap.
const RED: [u8; 3] = [230, 40, 40];
/// The number of one that is not kept yet.
const NEW: u64 = u64::MAX;

/// The kept sections in the window.
#[derive(Default)]
pub(super) struct Kept {
    list: Vec<KeptCut>,
    /// The one the window shows and changes.
    at: Option<usize>,
    name: String,
    /// Why the element the plane stands on is not found.
    pub(super) lost: Option<&'static str>,
}

/// Two parts and what they have in common in the cuts.
pub(super) struct Over {
    parts: [u64; 2],
    names: [String; 2],
    seen: Overlap,
}

type Loops = Vec<Vec<DVec2>>;

impl Sectioning {
    /// Takes up what is kept, and the one selected in the tree.
    pub(super) fn begin_kept(&mut self, cx: &Cx) {
        let cuts = cx.doc.product().map(|p| p.sections.clone());
        self.sections.list = cuts.unwrap_or_default();
        let clicked = |c: &KeptCut| {
            let row = SelItem::Feature(constraint_item(c.id));
            cx.selection.contains(&row)
        };
        if let Some(at) = self.sections.list.iter().position(clicked) {
            self.take_up(cx, at);
        }
    }

    /// Shows kept section `at`.
    pub(super) fn take_up(&mut self, cx: &Cx, at: usize) {
        let Some(cut) = self.sections.list.get(at).cloned() else {
            return;
        };
        self.sections.at = Some(at);
        self.sections.lost = None;
        self.sections.name = cut.name;
        self.element = None;
        match cut.across {
            Across::Axis(axis) => self.plane = axis.min(2),
            Across::Element(reference) => {
                let found = choose_stored(cx, &reference);
                self.sections.lost = found.as_ref().err().copied();
                self.element = Some(match found {
                    Ok((chosen, _)) => chosen,
                    Err(_) => Chosen {
                        item: SelItem::Feature(view_id(reference.component, 0)),
                        reference,
                        element: None,
                    },
                });
            }
        }
        (self.at, self.tilt) = (cut.at, cut.tilt);
        (self.planes, self.slice) = (i64::from(cut.planes), cut.slice);
        if cut.step != 0.0 {
            self.step = cut.step;
        }
        (self.open, self.flip) = (cut.open, cut.flip);
        self.hold = Hold::from_kept(cut.held);
        self.picking = false;
        self.dirty = true;
    }

    /// The section in the window as it is kept.
    fn as_kept(&self, id: u64, name: String) -> KeptCut {
        let planes = u32::try_from(self.planes).unwrap_or(1).max(1);
        KeptCut {
            id,
            name,
            across: match &self.element {
                Some(c) => Across::Element(c.reference.clone()),
                None => Across::Axis(self.plane),
            },
            at: self.at,
            tilt: self.tilt,
            planes,
            step: if planes > 1 { self.step } else { 0.0 },
            open: self.open,
            flip: self.flip,
            slice: self.slice,
            held: self.hold.as_kept(),
        }
    }

    /// Writes the window into the kept section it shows.
    pub(super) fn put(&mut self) {
        let Some(at) = self.sections.at else {
            return;
        };
        let name = self.sections.name.clone();
        if let Some(id) = self.sections.list.get(at).map(|c| c.id) {
            self.sections.list[at] = self.as_kept(id, name);
        }
    }

    pub(super) fn keep_new(&mut self) {
        let taken = self.sections.list.iter().map(|c| c.name.as_str());
        let name = free_name("Section", taken);
        let cut = self.as_kept(NEW, name.clone());
        self.sections.list.push(cut);
        self.sections.at = Some(self.sections.list.len() - 1);
        self.sections.name = name;
    }

    /// The one shown is kept no more; the window goes on with its plane.
    pub(super) fn drop_kept(&mut self) {
        if let Some(at) = self.sections.at.take() {
            self.sections.list.remove(at);
        }
    }

    /// Is there one that would be lost without OK?
    pub(super) fn has_new(&self) -> bool {
        self.sections.list.iter().any(|c| c.id == NEW)
    }

    /// Writes the list into the product, one undo step.
    pub(super) fn write_kept(&mut self, cx: &mut Cx) {
        self.put();
        let list = std::mem::take(&mut self.sections.list);
        let same = cx.doc.product().is_none_or(|p| p.sections == list);
        if same {
            return;
        }
        cx.doc.checkpoint();
        if let Some(p) = cx.doc.product_mut() {
            p.sections.retain(|c| list.iter().any(|k| k.id == c.id));
            for cut in list {
                p.keep_cut(cut);
            }
        }
    }

    pub(super) fn kept_fields(&self) -> Vec<Field> {
        let row = |key, value| Field { key, value };
        let mut out = Vec::new();
        if !self.sections.list.is_empty() {
            let value = FieldValue::List {
                rows: self.sections.list.len(),
                selected: self.sections.at,
            };
            out.push(row("f_sec_kept", value));
        }
        if self.sections.at.is_some() {
            out.push(row("f_sec_name", FieldValue::Edit));
        }
        out
    }

    pub(super) fn kept_buttons(&self) -> Vec<Field> {
        let button = |key| Field {
            key,
            value: FieldValue::Button { enabled: true },
        };
        let mut out = vec![button("f_sec_keep")];
        if self.sections.at.is_some() {
            out.push(button("f_sec_delete"));
        }
        out
    }

    pub(super) fn kept_rows(&self) -> Vec<ListRow> {
        let name = |(i, c): (usize, &KeptCut)| {
            let shown = self.sections.at == Some(i);
            ListRow::plain(if shown {
                self.sections.name.clone()
            } else {
                c.name.clone()
            })
        };
        self.sections.list.iter().enumerate().map(name).collect()
    }

    pub(super) fn kept_name(&self) -> String {
        self.sections.name.clone()
    }

    pub(super) fn set_kept_name(&mut self, text: &str) {
        if !text.trim().is_empty() {
            text.trim().clone_into(&mut self.sections.name);
        }
    }

    /// Looks where the parts cut by the plane `frame` overlap. `faces`: the
    /// loops of each part.
    pub(super) fn find_overlaps(&mut self, cx: &Cx, frame: &ViewFrame, faces: &[(u64, Loops)]) {
        let parts = &cx.constraints.parts;
        let name = |c: u64| parts.get(&c).map_or_else(String::new, |p| p.name.clone());
        let to_3d = |p: DVec2| frame.origin + frame.x * p.x + frame.y * p.y;
        for (i, (a, loops_a)) in faces.iter().enumerate() {
            for (b, loops_b) in &faces[i + 1..] {
                let mut pieces: Vec<[DVec3; 4]> = Vec::new();
                let seen = overlap_pieces(loops_a, loops_b, &mut |q| pieces.push(q.map(to_3d)));
                if seen.width <= BAND {
                    continue;
                }
                // A screw drawn as a plain cylinder is that much wider than its
                // hole.
                let wall = thread_wall(&cx.build.shapes, &cx.constraints.threads, *a, *b);
                if seen.width <= wall + 0.05 {
                    continue;
                }
                for [p, q, r, s] in pieces {
                    self.red
                        .extend([([p, q, r], [RED; 3]), ([p, r, s], [RED; 3])]);
                }
                let known = self.over.iter_mut().find(|o| o.parts == [*a, *b]);
                match known {
                    Some(o) => {
                        o.seen.area += seen.area;
                        o.seen.width = o.seen.width.max(seen.width);
                    }
                    None => self.over.push(Over {
                        parts: [*a, *b],
                        names: [name(*a), name(*b)],
                        seen,
                    }),
                }
            }
        }
    }

    pub(super) fn overlap_rows(&self) -> Vec<ListRow> {
        let number = |v| crate::command::number_text(v, 2);
        let row = |o: &Over| ListRow {
            key: "asm_sec_over",
            items: o
                .parts
                .map(|c| Pick::Feature(crate::doc::FeatureId(c)))
                .into(),
            text: Some(format!(
                "{} - {}, {} mm², {} mm",
                o.names[0],
                o.names[1],
                number(o.seen.area),
                number(o.seen.width)
            )),
        };
        self.over.iter().map(row).collect()
    }

    pub(super) fn red_faces(&self) -> Arc<Vec<Shaded>> {
        Arc::new(self.red.clone())
    }
}

/// `faces` of the bodies of one part belong together.
pub(super) fn by_part(cut: Vec<(crate::doc::FeatureId, Loops)>) -> Vec<(u64, Loops)> {
    let mut out: Vec<(u64, Loops)> = Vec::new();
    for (f, loops) in cut {
        let part = part_of(f);
        match out.iter_mut().find(|p| p.0 == part) {
            Some(known) => known.1.extend(loops),
            None => out.push((part, loops)),
        }
    }
    out
}
