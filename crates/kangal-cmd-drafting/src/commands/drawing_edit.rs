// SPDX-License-Identifier: AGPL-3.0-or-later
//! Editing what is placed on a drawing (docs/design/drafting.md section 13):
//! Annotation Properties (the text of a text, a balloon, a roughness symbol, a
//! tolerance frame or datum, the fill of an area) and Renumber Balloons.

use super::balloon_rows::{more_of, more_text};
use super::{frame_rows, hole_note, line_rows, surface_rows};
use crate::command::{
    more_heading, Command, Cx, Field, FieldValue, Flow, Pick, Request, SelFilter, SelItem,
};
use crate::drafting_symbols::Style;
use crate::drawing::{self, ItemId};
use crate::drawing_annot::{AnnotKind, StoredProcess};
use crate::drawing_block::StoredPen;
use crate::drawing_dim::{self as dd, NoteKind};
use glam::DVec2;

fn edit(key: &'static str) -> Field {
    Field {
        key,
        value: FieldValue::Edit,
    }
}

/// The annotation or tolerance note of the active sheet under sheet point
/// `p` (within the pick tolerance of its strokes' box), the smallest.
pub(super) fn note_at(cx: &Cx, p: DVec2) -> Option<ItemId> {
    let d = cx.doc.drawing()?;
    let m = DVec2::splat(dd::PICK_TOLERANCE);
    let sheet = d.active();
    let mut found: Vec<(ItemId, (DVec2, DVec2))> = Vec::new();
    for v in &sheet.views {
        for a in &v.annotations {
            if let Some(b) = dd::bounds(&crate::drawing_annot::view_strokes(v, a)) {
                found.push((a.id, b));
            }
        }
        for n in &v.gdt {
            if let Some(b) = dd::bounds(&dd::note_strokes(v, n)) {
                found.push((n.id, b));
            }
        }
    }
    for a in &sheet.annotations {
        if let Some(b) = dd::bounds(&crate::drawing_annot::sheet_strokes(sheet, a)) {
            found.push((a.id, b));
        }
    }
    found
        .into_iter()
        .filter(|(_, (lo, hi))| p.cmpge(*lo - m).all() && p.cmple(*hi + m).all())
        .min_by(|a, b| {
            let s = |(lo, hi): (DVec2, DVec2)| (hi - lo).x * (hi - lo).y;
            s(a.1).total_cmp(&s(b.1))
        })
        .map(|(id, _)| id)
}

/// What a note being edited says.
#[derive(Clone, Debug, PartialEq)]
enum Edited {
    Annot(AnnotKind),
    Gdt(NoteKind),
}

/// What note `id` of the drawing says.
fn edited(cx: &Cx, id: ItemId) -> Option<Edited> {
    let d = cx.doc.drawing()?;
    if let Some(v) = d.annotation_view(id) {
        if let Some(n) = v.gdt.iter().find(|n| n.id == id) {
            return Some(Edited::Gdt(n.kind.clone()));
        }
        return v
            .annotations
            .iter()
            .find(|a| a.id == id)
            .map(|a| Edited::Annot(a.kind.clone()));
    }
    d.sheets
        .iter()
        .flat_map(|s| s.annotations.iter())
        .find(|a| a.id == id)
        .map(|a| Edited::Annot(a.kind.clone()))
}

/// Does the drawing hold note `id` (an annotation of a view or sheet, or
/// a tolerance frame or datum)?
pub(crate) fn is_note(cx: &Cx, id: ItemId) -> bool {
    cx.doc.drawing().is_some_and(|d| d.has_note(id))
}

/// `drw_note_properties`: text editing of a placed annotation. A
/// pick (or a double-click on the sheet) opens what the note says, OK
/// writes it back as one undo step.
#[derive(Default)]
pub struct NoteProperties {
    note: Option<ItemId>,
    kind: Option<Edited>,
    /// Area fill: the hatch kept while Solid is chosen.
    hatch: Option<[f64; 2]>,
    /// What a drawn line, circle or arc is drawn with.
    pen: Option<StoredPen>,
    /// What the values of its view are written with.
    words: Style,
    /// The datums of the drawing.
    letters: Vec<crate::part_notes::frame_check::Known>,
    /// It says what a note of the part says.
    of_part: bool,
}

/// The pen of note `id`, when it is a line, a circle or an arc.
fn pen_of(cx: &Cx, id: ItemId) -> Option<StoredPen> {
    let d = cx.doc.drawing()?;
    let in_view = d.annotation_view(id).map(|v| &v.annotations);
    let of_sheet = d.sheets.iter().map(|s| &s.annotations);
    let mut all = in_view.into_iter().chain(of_sheet).flatten();
    let a = all.find(|a| a.id == id && a.takes_pen())?;
    Some(StoredPen::of(&a.pen()))
}

/// Gives line, circle or arc `id` a pen, in the undo step that is open.
pub(super) fn set_pen(cx: &mut Cx, id: ItemId, pen: StoredPen) {
    let Some(d) = cx.doc.drawing_mut() else {
        return;
    };
    let in_view = d.annotation_view_mut(id);
    let in_view = in_view.and_then(|v| v.annotations.iter_mut().find(|a| a.id == id));
    if let Some(a) = in_view {
        a.pen = Some(pen);
    } else if let Some(a) = d.sheet_annotation_mut(id) {
        a.pen = Some(pen);
    }
}

impl NoteProperties {
    pub fn new() -> Self {
        Self::default()
    }

    fn take(&mut self, cx: &Cx, id: ItemId) -> bool {
        let Some(kind) = edited(cx, id) else {
            return false;
        };
        if let Edited::Annot(AnnotKind::AreaFill { pattern, .. }) = &kind {
            self.hatch = *pattern;
        }
        self.note = Some(id);
        self.kind = Some(kind);
        self.pen = pen_of(cx, id);
        let view = cx.doc.drawing().and_then(|d| d.annotation_view(id));
        self.words = view.map(|v| v.words()).unwrap_or_default();
        self.letters = frame_rows::letters(cx);
        let note = view.and_then(|v| v.gdt.iter().find(|n| n.id == id));
        self.of_part = note.is_some_and(|n| matches!(n.attach, dd::Attach::Part { .. }));
        true
    }

    fn check(&self) -> Result<(), &'static str> {
        match &self.kind {
            Some(Edited::Annot(AnnotKind::Text { text, .. } | AnnotKind::Balloon { text, .. }))
                if text.trim().is_empty() =>
            {
                Err("err_drw_text_empty")
            }
            Some(Edited::Gdt(_)) if self.of_part => Err("err_drw_note_of_part"),
            Some(Edited::Gdt(kind)) => frame_rows::check(kind),
            _ => Ok(()),
        }
    }
}

impl Command for NoteProperties {
    fn id(&self) -> &'static str {
        "drw_note_properties"
    }

    fn prompt(&self) -> &'static str {
        "prompt_drw_pick_note"
    }

    fn request(&self) -> Request {
        Request {
            pick: Some(SelFilter::DrawingNote),
            point: self.note.is_none(),
            dialog: true,
        }
    }

    fn begin(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        cx.doc.drawing().ok_or("err_drw_no_drawing")?;
        // A note selected before takes the box.
        let picked = cx.selection.iter().find_map(|s| match s {
            SelItem::Feature(f) if is_note(cx, f.0) => Some(f.0),
            _ => None,
        });
        if let Some(id) = picked {
            self.take(cx, id);
        }
        Ok(Flow::Continue)
    }

    fn held(&self) -> Vec<SelItem> {
        self.note
            .map(|id| SelItem::Feature(drawing::item(id)))
            .into_iter()
            .collect()
    }

    fn multiline(&self, key: &str) -> bool {
        key == "f_drw_text"
    }

    fn refined(&self) -> bool {
        matches!(
            &self.kind,
            Some(Edited::Gdt(NoteKind::Frame { all_around, second, marks, above, below, ball_zone, .. }))
                if *all_around
                    || *ball_zone
                    || second.is_some()
                    || !(marks.is_empty() && above.is_empty() && below.is_empty())
        ) || matches!(
            &self.kind,
            Some(Edited::Annot(AnnotKind::Roughness { b, d, e, .. }))
                if !(b.is_empty() && d.is_empty() && e.is_empty())
        ) || matches!(
            &self.kind,
            Some(Edited::Annot(AnnotKind::HoleNote { look, .. }))
                if look.through || look.head_first || !look.after.is_empty()
        )
    }

    fn fields(&self) -> Vec<Field> {
        let mut out = vec![Field {
            key: "f_drw_note",
            value: FieldValue::Slot {
                filled: self.note.map(|id| Pick::Feature(drawing::item(id))),
                active: true,
            },
        }];
        let Some(kind) = &self.kind else {
            return out;
        };
        match kind {
            Edited::Annot(AnnotKind::Text {
                frame,
                height,
                width,
                ..
            }) => {
                out.push(edit("f_drw_text"));
                out.push(Field {
                    key: "f_drw_text_frame",
                    value: FieldValue::Choice {
                        options: crate::drawing_annot::TextFrame::KEYS,
                        selected: frame.index(),
                    },
                });
                out.push(Field {
                    key: "f_drw_text_height",
                    value: FieldValue::Length(*height),
                });
                out.push(Field {
                    key: "f_drw_text_width",
                    value: FieldValue::Length(*width),
                });
            }
            Edited::Annot(AnnotKind::Balloon { .. }) => {
                out.extend([edit("f_drw_balloon_text"), edit("f_drw_balloon_more")])
            }
            Edited::Annot(AnnotKind::HoleNote { look, hole, .. }) => {
                hole_note::fields(look, hole, &mut out)
            }
            Edited::Annot(AnnotKind::GeneralRoughness { process, .. }) => out.extend([
                surface_rows::process_row(*process),
                edit("f_drw_rough_general"),
            ]),
            Edited::Annot(AnnotKind::Roughness {
                process,
                all_around,
                leader,
                ..
            }) => {
                out.push(surface_rows::process_row(*process));
                out.push(edit("f_drw_rough_a"));
                out.push(edit("f_drw_rough_c"));
                out.push(Field {
                    key: "f_drw_rough_all_around",
                    value: FieldValue::Bool(*all_around),
                });
                out.push(Field {
                    key: "f_drw_rough_leader",
                    value: FieldValue::Bool(*leader),
                });
                out.push(more_heading());
                out.extend(surface_rows::MORE.map(edit));
            }
            Edited::Annot(AnnotKind::AreaFill { pattern, .. }) => {
                out.push(Field {
                    key: "f_drw_fill",
                    value: FieldValue::Choice {
                        options: &["drw_fill_hatch", "drw_fill_solid"],
                        selected: usize::from(pattern.is_none()),
                    },
                });
                if let Some([angle, spacing]) = pattern {
                    out.push(Field {
                        key: "f_drw_fill_angle",
                        value: FieldValue::Angle(angle.to_radians()),
                    });
                    out.push(Field {
                        key: "f_drw_fill_spacing",
                        value: FieldValue::Length(*spacing),
                    });
                }
            }
            Edited::Gdt(kind) => {
                frame_rows::fields(kind, &mut out);
                out.extend(frame_rows::wrong_row(kind, &self.letters).filter(|_| !self.of_part));
            }
            Edited::Annot(_) if self.pen.is_some() => {
                out.extend(self.pen.iter().flat_map(line_rows::fields));
            }
            Edited::Annot(_) => out.push(Field {
                key: "f_drw_note_kind",
                value: FieldValue::Info("info_drw_note_nothing"),
            }),
        }
        out
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        if let ("f_drw_note", FieldValue::Slot { filled: None, .. }) = (key, &value) {
            self.note = None;
            self.kind = None;
            self.pen = None;
            return;
        }
        if let Some(pen) = &mut self.pen {
            line_rows::set(pen, key, &value);
            return;
        }
        let hatch = &mut self.hatch;
        match (self.kind.as_mut(), key, value) {
            (Some(Edited::Annot(AnnotKind::HoleNote { look, .. })), _, value) => {
                hole_note::set(look, key, &value)
            }
            (
                Some(Edited::Annot(
                    AnnotKind::Roughness { process, .. }
                    | AnnotKind::GeneralRoughness { process, .. },
                )),
                "f_drw_rough_process",
                FieldValue::Choice { selected, .. },
            ) => *process = StoredProcess::ALL[selected.min(2)],
            (
                Some(Edited::Annot(AnnotKind::Roughness { all_around, .. })),
                "f_drw_rough_all_around",
                FieldValue::Bool(b),
            ) => *all_around = b,
            (
                Some(Edited::Annot(AnnotKind::Roughness { leader, .. })),
                "f_drw_rough_leader",
                FieldValue::Bool(b),
            ) => *leader = b,
            (
                Some(Edited::Annot(AnnotKind::Text { frame, .. })),
                "f_drw_text_frame",
                FieldValue::Choice { selected, .. },
            ) => {
                let all = crate::drawing_annot::TextFrame::ALL;
                *frame = all[selected.min(all.len() - 1)]
            }
            (
                Some(Edited::Annot(AnnotKind::AreaFill { pattern, .. })),
                "f_drw_fill",
                FieldValue::Choice { selected, .. },
            ) => {
                if selected == 1 {
                    *hatch = pattern.or(*hatch);
                    *pattern = None;
                } else if pattern.is_none() {
                    *pattern = Some(hatch.unwrap_or([45.0, 2.5]));
                }
            }
            (
                Some(Edited::Annot(AnnotKind::AreaFill {
                    pattern: Some(p), ..
                })),
                "f_drw_fill_angle",
                FieldValue::Angle(a),
            ) => p[0] = a.to_degrees(),
            (
                Some(Edited::Annot(AnnotKind::AreaFill {
                    pattern: Some(p), ..
                })),
                "f_drw_fill_spacing",
                FieldValue::Length(s),
            ) if s > 0.0 => p[1] = s.max(0.2),
            (
                Some(Edited::Annot(AnnotKind::Text { height, .. })),
                "f_drw_text_height",
                FieldValue::Length(h),
            ) => *height = h.max(0.0),
            (
                Some(Edited::Annot(AnnotKind::Text { width, .. })),
                "f_drw_text_width",
                FieldValue::Length(w),
            ) => *width = w.max(0.0),
            (Some(Edited::Gdt(kind)), _, value) => frame_rows::set_field(kind, key, value),
            _ => {}
        }
    }

    fn text(&self, key: &str, lang: crate::i18n::Lang) -> String {
        match (&self.kind, key) {
            (Some(Edited::Annot(AnnotKind::HoleNote { look, hole, .. })), _) => {
                hole_note::text(look, hole, key, &self.words)
            }
            (Some(Edited::Annot(AnnotKind::Text { text, .. })), "f_drw_text")
            | (Some(Edited::Annot(AnnotKind::Balloon { text, .. })), "f_drw_balloon_text") => {
                text.clone()
            }
            (Some(Edited::Annot(AnnotKind::Balloon { more, .. })), "f_drw_balloon_more") => {
                more_text(more)
            }
            (Some(Edited::Gdt(kind)), frame_rows::WRONG) => {
                frame_rows::wrong_text(kind, &self.letters, lang)
            }
            (Some(Edited::Gdt(kind)), _) => frame_rows::text(kind, key),
            (Some(Edited::Annot(kind)), _) => {
                let mut kind = kind.clone();
                surface_rows::cell(&mut kind, key)
                    .cloned()
                    .unwrap_or_default()
            }
            _ => String::new(),
        }
    }

    fn set_text(&mut self, cx: &mut Cx, key: &str, text: &str) -> Result<(), &'static str> {
        let t = text.to_owned();
        match (self.kind.as_mut(), key) {
            (Some(Edited::Annot(AnnotKind::HoleNote { look, .. })), _) => {
                hole_note::set_text(look, key, text)
            }
            (Some(Edited::Annot(AnnotKind::Text { text, .. })), "f_drw_text") => {
                *text = t.trim_end().to_owned()
            }
            (Some(Edited::Annot(AnnotKind::Balloon { text, part, .. })), "f_drw_balloon_text") => {
                // A text typed is no longer the number of its part.
                if t.trim_end() != text.as_str() {
                    *part = None;
                }
                *text = t.trim_end().to_owned();
            }
            (Some(Edited::Annot(AnnotKind::Balloon { more, .. })), "f_drw_balloon_more") => {
                let d = cx.doc.drawing();
                let view = self.note.and_then(|id| d?.annotation_view(id));
                *more = more_of(cx, view.map(|v| v.id), text);
            }
            (Some(Edited::Gdt(kind)), _) => frame_rows::set_text(kind, key, text)?,
            (Some(Edited::Annot(kind)), _) => {
                if let Some(cell) = surface_rows::cell(kind, key) {
                    *cell = t;
                }
            }
            _ => {}
        }
        Ok(())
    }

    fn pick(&mut self, cx: &mut Cx, item: &SelItem) -> Flow {
        if let SelItem::Feature(f) = item {
            self.take(cx, f.0);
        }
        Flow::Continue
    }

    fn point(&mut self, cx: &mut Cx, p: DVec2) -> Flow {
        if let Some(id) = note_at(cx, p) {
            self.take(cx, id);
        }
        Flow::Continue
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        let id = self.note.ok_or("err_drw_no_note")?;
        let kind = self.kind.clone().ok_or("err_drw_no_note")?;
        self.check()?;
        if let Some(pen) = self.pen.filter(|p| pen_of(cx, id) != Some(*p)) {
            cx.doc.checkpoint();
            set_pen(cx, id, pen);
            cx.selection = vec![SelItem::Feature(drawing::item(id))];
            return Ok(Flow::Finish);
        }
        if edited(cx, id).as_ref() == Some(&kind) {
            return Ok(Flow::Finish);
        }
        // What its `<name>`s link to, from its view's 3D.
        let links = cx
            .doc
            .drawing()
            .and_then(|d| d.annotation_view(id))
            .and_then(|v| cx.drawing.get(v.source.as_deref()?))
            .map(|r| r.links.clone());
        cx.doc.checkpoint();
        let d = cx.doc.drawing_mut().ok_or("err_drw_no_drawing")?;
        match kind {
            Edited::Gdt(k) => {
                if let Some(n) = d
                    .annotation_view_mut(id)
                    .and_then(|v| v.gdt.iter_mut().find(|n| n.id == id))
                {
                    n.kind = k;
                }
            }
            Edited::Annot(k) => {
                if let Some(a) = d
                    .annotation_view_mut(id)
                    .and_then(|v| v.annotations.iter_mut().find(|a| a.id == id))
                {
                    a.kind = k;
                    if let (Some(v), Some(links)) = (d.annotation_view_mut(id), links) {
                        crate::drawing_annot::refresh_links(v, &links);
                    }
                } else if let Some(a) = d.sheet_annotation_mut(id) {
                    a.kind = k;
                }
            }
        }
        cx.selection = vec![SelItem::Feature(drawing::item(id))];
        Ok(Flow::Finish)
    }
}

// ---- Renumber Balloons ----------------------------------------------------------------------

/// How Renumber Balloons orders the balloons.
pub const RENUMBER_KEYS: &[&str] = &["drw_renum_clockwise", "drw_renum_rows", "drw_renum_bom"];

/// One balloon of a view: its id, where it is (sheet mm), the view's
/// centre and its bill of material row.
struct Placed {
    id: ItemId,
    view: ItemId,
    at: DVec2,
    centre: DVec2,
    /// What its part's row says, and the key of the part.
    row: Option<(String, String)>,
}

fn balloons(cx: &Cx, views: &[ItemId]) -> Vec<Placed> {
    let Some(d) = cx.doc.drawing() else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for v in d.active().views.iter() {
        if !views.is_empty() && !views.contains(&v.id) {
            continue;
        }
        let (lo, hi) = crate::drawing_display::view_rect(v, &cx.drawing);
        let src = v.source.as_deref().and_then(|s| cx.drawing.get(s));
        for a in &v.annotations {
            let AnnotKind::Balloon { target, .. } = &a.kind else {
                continue;
            };
            let row = match (target, src) {
                (crate::drawing_annot::Target::Edge { edge, .. }, Some(src)) => {
                    src.balloon(edge.edge[0])
                }
                _ => None,
            };
            out.push(Placed {
                id: a.id,
                view: v.id,
                at: v.to_sheet(a.at()),
                centre: (lo + hi) / 2.0,
                row,
            });
        }
    }
    out
}

/// `drw_renumber_balloons`: numbers the balloons of the picked views (all
/// views of the sheet when none is picked) again from 1, clockwise round
/// each view from twelve o'clock, by rows (top to bottom, left to
/// right), or to their component's row of the bill of material.
#[derive(Default)]
pub struct RenumberBalloons {
    views: Vec<ItemId>,
    order: usize,
}

impl RenumberBalloons {
    pub fn new() -> Self {
        Self::default()
    }
}

impl Command for RenumberBalloons {
    fn id(&self) -> &'static str {
        "drw_renumber_balloons"
    }

    fn prompt(&self) -> &'static str {
        "prompt_drw_renumber"
    }

    fn request(&self) -> Request {
        Request {
            pick: Some(SelFilter::DrawingView),
            point: false,
            dialog: true,
        }
    }

    fn reads_selection(&self) -> bool {
        true
    }

    fn begin(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        let d = cx.doc.drawing().ok_or("err_drw_no_drawing")?;
        self.views = cx
            .selection
            .iter()
            .filter_map(|s| match s {
                SelItem::Feature(f) if d.view(f.0).is_some() => Some(f.0),
                _ => None,
            })
            .collect();
        Ok(Flow::Continue)
    }

    fn held(&self) -> Vec<SelItem> {
        self.views
            .iter()
            .map(|id| SelItem::Feature(drawing::item(*id)))
            .collect()
    }

    fn fields(&self) -> Vec<Field> {
        vec![
            Field {
                key: "f_drw_gen_views",
                value: FieldValue::Slot {
                    filled: match self.views.as_slice() {
                        [] => None,
                        [one] => Some(Pick::Feature(drawing::item(*one))),
                        many => Some(Pick::Several(many.len())),
                    },
                    active: true,
                },
            },
            Field {
                key: "f_drw_renumber_order",
                value: FieldValue::Choice {
                    options: RENUMBER_KEYS,
                    selected: self.order,
                },
            },
        ]
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        match (key, value) {
            ("f_drw_gen_views", FieldValue::Slot { filled: None, .. }) => self.views.clear(),
            ("f_drw_renumber_order", FieldValue::Choice { selected, .. }) => {
                self.order = selected.min(RENUMBER_KEYS.len() - 1)
            }
            _ => {}
        }
    }

    fn pick(&mut self, _cx: &mut Cx, item: &SelItem) -> Flow {
        if let SelItem::Feature(f) = item {
            match self.views.iter().position(|v| *v == f.0) {
                Some(i) => {
                    self.views.remove(i);
                }
                None => self.views.push(f.0),
            }
        }
        Flow::Continue
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        let mut found = balloons(cx, &self.views);
        if found.is_empty() {
            return Err("err_drw_none_to_renumber");
        }
        let numbers: Vec<(ItemId, String, Option<String>)> = match self.order {
            2 => {
                // Each balloon on a component of a bill of material gets
                // its row; the others keep their number.
                found
                    .iter()
                    .filter_map(|b| b.row.clone().map(|(n, part)| (b.id, n, Some(part))))
                    .collect()
            }
            order => {
                // Views in sheet order (top to bottom, left to right),
                // the balloons of each in the order chosen.
                found.sort_by(|a, b| {
                    let row = |p: &Placed| (-p.centre.y, p.centre.x, p.view);
                    let (ra, rb) = (row(a), row(b));
                    ra.0.total_cmp(&rb.0)
                        .then(ra.1.total_cmp(&rb.1))
                        .then(ra.2.cmp(&rb.2))
                        .then_with(|| {
                            if order == 0 {
                                // Clockwise from twelve o'clock.
                                let ang = |p: &Placed| {
                                    let d = p.at - p.centre;
                                    (d.x.atan2(d.y)).rem_euclid(std::f64::consts::TAU)
                                };
                                ang(a).total_cmp(&ang(b))
                            } else {
                                // By rows of 5 paper mm, left to right.
                                let band = |p: &Placed| (-p.at.y / 5.0).round();
                                band(a).total_cmp(&band(b)).then(a.at.x.total_cmp(&b.at.x))
                            }
                        })
                });
                found
                    .iter()
                    .enumerate()
                    .map(|(i, b)| (b.id, (i + 1).to_string(), None))
                    .collect()
            }
        };
        let d = cx.doc.drawing().ok_or("err_drw_no_drawing")?;
        let changed: Vec<(ItemId, String, Option<String>)> = numbers
            .into_iter()
            .filter(|(id, n, of)| {
                d.annotation_view(*id)
                    .and_then(|v| v.annotations.iter().find(|a| a.id == *id))
                    .is_some_and(
                        |a| !matches!(&a.kind, AnnotKind::Balloon { text, part, .. } if text == n && part == of),
                    )
            })
            .collect();
        cx.note = Some(("note_drw_renumbered", changed.len().to_string()));
        if changed.is_empty() {
            return Ok(Flow::Finish);
        }
        cx.doc.checkpoint();
        let d = cx.doc.drawing_mut().ok_or("err_drw_no_drawing")?;
        for (id, n, of) in changed {
            if let Some(AnnotKind::Balloon { text, part, .. }) = d
                .annotation_view_mut(id)
                .and_then(|v| v.annotations.iter_mut().find(|a| a.id == id))
                .map(|a| &mut a.kind)
            {
                *text = n;
                *part = of;
            }
        }
        Ok(Flow::Finish)
    }
}
