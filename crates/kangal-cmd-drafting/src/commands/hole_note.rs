// SPDX-License-Identifier: AGPL-3.0-or-later
//! Hole Note (`drw_hole_note`, docs/design/shop-notes.md): a click on a hole,
//! seen from above or from the side, writes all the shop needs of it. The
//! rows that say what it writes are those of Annotation Properties too.

use super::click_refusal::after_click;
use super::dim_rows::{edit, flag};
use super::drawing_annots::{
    add, default_at, need_drawing, point_request, to_owner, view_of, Owner,
};
use super::drawing_dims::{edge_at, previewed, slanted};
use super::kept_rows;
use crate::command::{more_heading, Command, Cx, Field, FieldValue, Flow, Request};
use crate::drafting_symbols::Style;
use crate::drawing::ItemId;
use crate::drawing_annot::{AnnotKind, Annotation, Target};
use crate::drawing_hole::{self as holes, HoleNoteLook, HoleSpec, NotePart};
use crate::drawing_true::REFUSED;
use glam::DVec2;
use kangal_kernel::draw2d::Stroke;

const SAYS: &str = "f_drw_hole_says";
const CLASS: &str = "f_drw_hole_class";
const AFTER: &str = "f_drw_hole_after";
const PARTS: [(&str, NotePart); 5] = [
    ("f_drw_hole_count", NotePart::Count),
    ("f_drw_hole_tolerance", NotePart::Tolerance),
    ("f_drw_hole_depth", NotePart::Depth),
    ("f_drw_hole_core", NotePart::Core),
    ("f_drw_hole_head", NotePart::Head),
];

/// Can the note of `h` say `part`?
fn has(h: &HoleSpec, part: NotePart) -> bool {
    match part {
        NotePart::Count => h.count > 1,
        NotePart::Tolerance => h.tolerance != Default::default(),
        NotePart::Depth => {
            h.depth.is_some() || h.thread.as_ref().is_some_and(|t| t.depth.is_some())
        }
        NotePart::Core => h.thread.is_some() && !h.through,
        NotePart::Head => h.head.is_some(),
    }
}

/// The rows of a note about `h`: only those that change what it says.
pub(super) fn fields(look: &HoleNoteLook, h: &HoleSpec, out: &mut Vec<Field>) {
    out.push(Field {
        key: SAYS,
        value: FieldValue::Text,
    });
    if h.feature.is_empty() {
        out.push(Field {
            key: "f_drw_hole_from",
            value: FieldValue::Info("info_drw_hole_measured"),
        });
    }
    if h.thread.is_some() {
        out.push(edit(CLASS));
    }
    let parts = PARTS.into_iter().filter(|(_, part)| has(h, *part));
    out.extend(parts.map(|(key, part)| flag(key, look.shows(part))));
    out.push(more_heading());
    if h.through {
        out.push(flag("f_drw_hole_through", look.through));
    }
    if h.head.is_some() {
        out.push(flag("f_drw_hole_head_first", look.head_first));
    }
    out.push(edit(AFTER));
}

pub(super) fn set(look: &mut HoleNoteLook, key: &str, value: &FieldValue) {
    let FieldValue::Bool(on) = value else {
        return;
    };
    match key {
        "f_drw_hole_through" => look.through = *on,
        "f_drw_hole_head_first" => look.head_first = *on,
        _ => {
            if let Some((_, part)) = PARTS.iter().find(|(k, _)| *k == key) {
                look.show(*part, *on);
            }
        }
    }
}

pub(super) fn text(look: &HoleNoteLook, h: &HoleSpec, key: &str, words: &Style) -> String {
    match key {
        SAYS => h.note(look, words),
        CLASS => look.class.clone(),
        AFTER => look.after.clone(),
        _ => String::new(),
    }
}

pub(super) fn set_text(look: &mut HoleNoteLook, key: &str, text: &str) {
    match key {
        CLASS => look.class = text.trim().to_owned(),
        AFTER => look.after = text.trim().to_owned(),
        _ => {}
    }
}

/// The hole under `p` (sheet mm): its view, the edge clicked and its data.
pub(super) fn hole_at(
    cx: &Cx,
    p: DVec2,
) -> Result<Option<(ItemId, Target, HoleSpec)>, &'static str> {
    let Some((view, edge, near)) = edge_at(cx, p, None) else {
        return Ok(None);
    };
    let v = view_of(cx, view).ok_or("err_drw_no_view")?;
    if slanted(cx, view) {
        return Err(REFUSED);
    }
    let src = v.source.as_deref().ok_or("err_drw_hole_none")?;
    let src = cx.drawing.get(src).ok_or("err_drw_source_closed")?;
    let shown = src.shown(v.look.unfolded);
    let known = holes::at(&shown.holes, v, &edge, near, None).map(|h| h.spec.clone());
    let hole = known.or_else(|| {
        let solids: Vec<_> = shown.solids.iter().collect();
        holes::measured(v, &edge, &solids)
    });
    let hole = hole.ok_or("err_drw_hole_none")?;
    let near = near.to_array();
    Ok(Some((view, Target::Edge { edge, near }, hole)))
}

#[derive(Default)]
pub struct HoleNoteTool {
    hole: Option<(ItemId, Target, HoleSpec)>,
    look: HoleNoteLook,
    words: Style,
    hover: Option<DVec2>,
    /// Why the last click could not make it (`Command::take_refusal`).
    refused: Option<&'static str>,
}

/// What the next note says as the last one did.
const KEPT: &[&str] = &["f_drw_hole_through", "f_drw_hole_head_first"];

impl HoleNoteTool {
    fn kind(&self) -> Option<(ItemId, AnnotKind)> {
        let (view, target, hole) = self.hole.clone()?;
        let look = self.look.clone();
        let kind = AnnotKind::HoleNote {
            target,
            look,
            hole,
            was: None,
        };
        Some((view, kind))
    }

    fn place(&mut self, cx: &mut Cx, at: Option<DVec2>) -> Result<Flow, &'static str> {
        let (view, kind) = self.kind().ok_or("err_drw_hole_pick")?;
        let owner = Owner::View(view);
        let target = self.hole.as_ref().map(|h| h.1.point()).unwrap_or_default();
        let at = at.unwrap_or_else(|| default_at(cx, owner, target));
        kept_rows::remember(cx, self, KEPT);
        add(cx, owner, kind, at)
    }
}

impl Command for HoleNoteTool {
    fn id(&self) -> &'static str {
        "drw_hole_note"
    }

    fn prompt(&self) -> &'static str {
        match self.hole {
            Some(_) => "prompt_drw_note_place",
            None => "prompt_drw_hole_note",
        }
    }

    fn request(&self) -> Request {
        point_request()
    }

    fn begin(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        kept_rows::recall(cx, self, KEPT);
        need_drawing(cx)
    }

    fn fields(&self) -> Vec<Field> {
        let mut out = vec![Field {
            key: "f_drw_hole_picked",
            value: FieldValue::Count(usize::from(self.hole.is_some())),
        }];
        if let Some((.., hole)) = &self.hole {
            fields(&self.look, hole, &mut out);
        }
        out
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        set(&mut self.look, key, &value);
    }

    fn text(&self, key: &str, _lang: crate::i18n::Lang) -> String {
        let hole = self.hole.as_ref().map(|(.., h)| h);
        hole.map_or(String::new(), |h| text(&self.look, h, key, &self.words))
    }

    fn set_text(&mut self, _cx: &mut Cx, key: &str, text: &str) -> Result<(), &'static str> {
        set_text(&mut self.look, key, text);
        Ok(())
    }

    fn point(&mut self, cx: &mut Cx, p: DVec2) -> Flow {
        if let Some((view, ..)) = &self.hole {
            let at = to_owner(cx, Owner::View(*view), p);
            let made = self.place(cx, Some(at));
            return after_click(&mut self.refused, made);
        }
        match hole_at(cx, p) {
            Ok(found) => {
                if let Some(v) = found.as_ref().and_then(|(id, ..)| view_of(cx, *id)) {
                    self.words = v.words();
                }
                self.hole = found;
            }
            Err(why) => self.refused = Some(why),
        }
        Flow::Continue
    }

    fn take_refusal(&mut self) -> Option<&'static str> {
        self.refused.take()
    }

    fn sheet_hover(&mut self, _cx: &Cx, p: DVec2) {
        self.hover = Some(p);
    }

    fn sheet_preview(&self, cx: &Cx) -> Vec<Stroke> {
        let (Some((view, kind)), Some(p)) = (self.kind(), self.hover) else {
            return Vec::new();
        };
        let Some(v) = view_of(cx, view) else {
            return Vec::new();
        };
        let a = Annotation {
            id: 0,
            kind,
            at: v.from_sheet(p).to_array(),
            lost: false,
            pen: None,
        };
        previewed(crate::drawing_annot::view_strokes(v, &a))
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        self.place(cx, None)
    }
}
