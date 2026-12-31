// SPDX-License-Identifier: AGPL-3.0-or-later
//! Replicate Note (`drw_note_replicate`, docs/design/drafting.md, "Notes
//! made again"): a placed text, balloon or symbol is put on every further
//! edge that is clicked, as far from it as the first stands from its own.
//! A text takes the values its `<name>`s have in the view it is put in, so
//! one linked text serves as the template of all.

use super::drawing_annots::{
    add, bom_label, frame_of, linked_values, next_balloon, owner_at, target_at, to_owner, Owner,
};
use super::drawing_dims::slanted;
use super::drawing_edit::note_at;
use super::hole_note::hole_at;
use crate::command::{Command, Cx, Field, FieldValue, Flow, Pick, Request, SelItem};
use crate::drawing::{self, ItemId};
use crate::drawing_annot::{AnnotKind, Annotation, Target};
use crate::drawing_true::REFUSED;
use glam::DVec2;

#[derive(Default)]
pub struct ReplicateNote {
    note: Option<ItemId>,
    made: usize,
    refused: Option<&'static str>,
}

/// Annotation `id` and what it belongs to.
fn annotation(cx: &Cx, id: ItemId) -> Option<(Owner, &Annotation)> {
    let d = cx.doc.drawing()?;
    let of_views = d.views().find_map(|v| {
        let a = v.annotations.iter().find(|a| a.id == id)?;
        Some((Owner::View(v.id), a))
    });
    of_views.or_else(|| {
        let a = d.active().annotations.iter().find(|a| a.id == id)?;
        Some((Owner::Sheet, a))
    })
}

/// Can it be put somewhere else as it is?
fn repeats(kind: &AnnotKind) -> bool {
    matches!(
        kind,
        AnnotKind::Text { .. }
            | AnnotKind::Balloon { .. }
            | AnnotKind::Roughness { .. }
            | AnnotKind::DatumTarget { .. }
            | AnnotKind::Weld { .. }
            | AnnotKind::HoleNote { .. }
            | AnnotKind::Coordinate { .. }
    )
}

/// What the note points at; a text without a leader points at nothing.
fn target_of(kind: &mut AnnotKind) -> Option<&mut Target> {
    match kind {
        AnnotKind::Text { leader, .. } => leader.as_mut(),
        AnnotKind::Balloon { target, .. }
        | AnnotKind::Roughness { target, .. }
        | AnnotKind::DatumTarget { target, .. }
        | AnnotKind::Weld { target, .. }
        | AnnotKind::HoleNote { target, .. }
        | AnnotKind::Coordinate { target } => Some(target),
        _ => None,
    }
}

/// `A1` after `A`: the letters of `label` with the next number none of the
/// drawing's datum targets has.
fn next_label(cx: &Cx, label: &str) -> String {
    let letters = label.trim_end_matches(|c: char| c.is_ascii_digit());
    let numbers = |a: &Annotation| match &a.kind {
        AnnotKind::DatumTarget { label, .. } => label.strip_prefix(letters)?.parse::<u32>().ok(),
        _ => None,
    };
    let views = cx.doc.drawing().into_iter().flat_map(|d| d.views());
    let used = views.flat_map(|v| v.annotations.iter().filter_map(numbers));
    format!("{letters}{}", used.max().unwrap_or(0) + 1)
}

impl ReplicateNote {
    fn take(&mut self, cx: &Cx, id: ItemId) {
        match annotation(cx, id) {
            Some((_, a)) if repeats(&a.kind) => {
                self.note = Some(id);
                self.made = 0;
            }
            _ => self.refused = Some("err_drw_replicate_kind"),
        }
    }

    /// Puts the note at `p` (sheet mm).
    fn put(&self, cx: &mut Cx, p: DVec2) -> Result<(), &'static str> {
        let id = self.note.ok_or("err_drw_replicate_none")?;
        let (from, a) = annotation(cx, id).ok_or("err_drw_replicate_none")?;
        let Annotation { mut kind, at, .. } = a.clone();
        let at = DVec2::from_array(at);
        let coordinates = matches!(kind, AnnotKind::Coordinate { .. });
        // A note of another hole says what that one is.
        let other = match kind {
            AnnotKind::HoleNote { .. } => Some(hole_at(cx, p)?.ok_or("err_drw_hole_pick")?),
            _ => None,
        };
        let (owner, place) = match target_of(&mut kind) {
            Some(target) => {
                let there = match &other {
                    Some((view, target, _)) => Some((*view, target.clone())),
                    None => target_at(cx, p),
                };
                let (view, new) = there.ok_or("err_drw_replicate_edge")?;
                if coordinates && slanted(cx, view) {
                    return Err(REFUSED);
                }
                let owner = Owner::View(view);
                // As far on paper as the first from its own edge.
                let off = (at - target.point()) * frame_of(cx, from).0 / frame_of(cx, owner).0;
                let place = new.point() + off;
                *target = new;
                (owner, place)
            }
            None => {
                let owner = owner_at(cx, p);
                (owner, to_owner(cx, owner, p))
            }
        };
        match &mut kind {
            AnnotKind::HoleNote { hole, was, .. } => {
                if let Some((_, _, now)) = other {
                    *hole = now;
                }
                *was = None;
            }
            AnnotKind::Text { text, links, .. } => *links = linked_values(cx, owner, text),
            AnnotKind::Balloon {
                text,
                target,
                part,
                more,
            } => {
                // What stands beside the first is there with the next one again.
                more.clear();
                let found = match (owner, &*target) {
                    (Owner::View(id), Target::Edge { edge, .. }) => {
                        let view = cx.doc.drawing().and_then(|d| d.view(id));
                        view.and_then(|(_, v)| bom_label(cx, v, edge))
                    }
                    _ => None,
                };
                (*text, *part) = match found {
                    Some((label, key)) => (label, Some(key)),
                    None => (next_balloon(cx).to_string(), None),
                };
            }
            AnnotKind::DatumTarget { label, .. } => *label = next_label(cx, label),
            _ => {}
        }
        add(cx, owner, kind, place).map(|_| ())
    }
}

impl Command for ReplicateNote {
    fn id(&self) -> &'static str {
        "drw_note_replicate"
    }

    fn prompt(&self) -> &'static str {
        if self.note.is_some() {
            "prompt_drw_replicate_to"
        } else {
            "prompt_drw_replicate"
        }
    }

    fn request(&self) -> Request {
        Request {
            pick: None,
            point: true,
            dialog: true,
        }
    }

    fn held(&self) -> Vec<SelItem> {
        let item = |id| SelItem::Feature(drawing::item(id));
        self.note.map(item).into_iter().collect()
    }

    fn begin(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        cx.doc.drawing().ok_or("err_drw_no_drawing")?;
        let selected = cx.selection.iter().find_map(|s| match s {
            SelItem::Feature(f) => annotation(cx, f.0).map(|_| f.0),
            _ => None,
        });
        if let Some(id) = selected {
            self.take(cx, id);
        }
        Ok(Flow::Continue)
    }

    fn fields(&self) -> Vec<Field> {
        vec![
            Field {
                key: "f_drw_replicate",
                value: FieldValue::Slot {
                    filled: self.note.map(|id| Pick::Feature(drawing::item(id))),
                    active: self.note.is_none(),
                },
            },
            Field {
                key: "f_drw_replicate_made",
                value: FieldValue::Count(self.made),
            },
        ]
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        if let ("f_drw_replicate", FieldValue::Slot { filled: None, .. }) = (key, value) {
            self.note = None;
        }
    }

    fn point(&mut self, cx: &mut Cx, p: DVec2) -> Flow {
        self.refused = None;
        if self.note.is_none() {
            if let Some(id) = note_at(cx, p) {
                self.take(cx, id);
            }
            return Flow::Continue;
        }
        match self.put(cx, p) {
            Ok(()) => self.made += 1,
            Err(why) => self.refused = Some(why),
        }
        Flow::Continue
    }

    fn take_refusal(&mut self) -> Option<&'static str> {
        self.refused.take()
    }

    fn ok(&mut self, _cx: &mut Cx) -> Result<Flow, &'static str> {
        Ok(Flow::Finish)
    }
}
