// SPDX-License-Identifier: AGPL-3.0-or-later
//! Note on Faces (`part_note`, docs/design/part-notes.md): a size, a
//! tolerance frame, a datum, a surface texture or a text on faces of the
//! part. The window lists the notes there are; a row chosen is changed, none
//! chosen makes a new one.

mod planes;
mod says;

use crate::command::{
    more_heading, Command, Cx, Field, FieldValue, Flow, ListRow, Overlay, Pick, Request, SelFilter,
    SelItem,
};
use crate::doc::Reference;
use crate::i18n::{tr, Lang};
use crate::naming::SubName;
use crate::part_notes::{self, frame_check::Wrong, Eye, Note, NotePlane, Shown};
use glam::DVec3;

const LIST: &str = "f_note_list";
const NEW: &str = "f_note_new";
const DELETE: &str = "f_note_delete";
const FACES: &str = "f_note_faces";
const SAYS: &str = "f_note_says";
const STATE: &str = "f_note_state";
const PLANE: &str = "f_note_plane";
const ALONG: &str = "f_note_along";
const UP: &str = "f_note_up";
const ON_SCREEN: &str = "f_note_on_screen";
const HEIGHT: &str = "f_note_height";
const HIDDEN: &str = "f_note_hidden";
const STAYS: &str = "f_note_stays";
const FACING: &str = "f_note_facing";

/// The letters of a note whose height on the part is asked for first, mm.
const USUAL_HEIGHT: f64 = 3.5;

pub struct PartNoteCommand {
    /// The note as the window has it; its id is 0 for a new one.
    note: Note,
    /// What the window offered before it was touched.
    fresh: Note,
    plane: planes::Choice,
    /// The plane it comes to lie in.
    lies: NotePlane,
    /// The person has said how far off the letters are.
    placed: bool,
    /// The view shows only the notes whose plane it looks at.
    facing: bool,
    /// The ids and the rows of the notes there are.
    ids: Vec<u32>,
    rows: Vec<String>,
    shown: Option<Shown>,
    curves: Vec<[DVec3; 2]>,
}

impl PartNoteCommand {
    pub fn new(cx: &Cx) -> Self {
        let note = Note {
            id: 0,
            kind: says::first(),
            targets: Vec::new(),
            plane: 0,
            offset: [15.0, 15.0],
            anchor: [0.0; 3],
            height: None,
            hidden: false,
            stays: false,
        };
        let mut c = PartNoteCommand {
            fresh: note.clone(),
            note,
            plane: planes::Choice::Seen,
            lies: planes::MAIN[0].plane(),
            placed: false,
            facing: cx.doc.state.notes.facing,
            ids: Vec::new(),
            rows: Vec::new(),
            shown: None,
            curves: Vec::new(),
        };
        c.read(cx);
        c
    }

    fn at(&self) -> Option<usize> {
        self.ids.iter().position(|id| *id == self.note.id)
    }

    /// The rows of the list, as the part is now.
    fn read(&mut self, cx: &Cx) {
        let units = cx.options.document_units;
        let all = part_notes::shown(&cx.doc, &cx.build, units);
        self.ids = all.iter().map(|s| s.note.id).collect();
        let row = |s: &Shown| {
            let mut text = s.said.replace('\n', " / ");
            let state = match (&s.lost, s.wrong.is_empty()) {
                (Some(why), _) => tr(Lang::default(), why),
                (None, false) => tr(Lang::default(), "note_row_wrong"),
                _ if s.note.hidden => tr(Lang::default(), "note_row_hidden"),
                _ => return text,
            };
            text.push_str(&format!(" ({state})"));
            text
        };
        self.rows = all.iter().map(row).collect();
    }

    /// Starts a new note, with what the last one was put on.
    fn start_new(&mut self, cx: &Cx) {
        let kind = says::again(&self.note.kind, &cx.doc.state.notes);
        self.note = Note {
            kind,
            ..self.fresh.clone()
        };
        self.plane = planes::Choice::Seen;
        self.placed = false;
    }

    fn eye(cx: &Cx) -> Eye {
        // Without a view: from the front, above and to the left.
        let Some(camera) = cx.camera else {
            let to = DVec3::new(-1.0, -1.0, 1.0).normalize();
            return Eye {
                to,
                right: DVec3::Z.cross(to).normalize(),
                point: 0.25,
            };
        };
        Eye {
            to: camera.in_model(DVec3::Z),
            right: camera.in_model(DVec3::X),
            // About as many points as a view is tall.
            point: camera.height / 800.0,
        }
    }

    /// Puts the note where it belongs and reads it off the part.
    fn update(&mut self, cx: &Cx) {
        let units = cx.options.document_units;
        let faces: Vec<_> = (self.note.targets.iter())
            .filter_map(|t| part_notes::face_of(&cx.build, t).ok())
            .collect();
        let along = match part_notes::measure(&faces).map(|m| m.direction) {
            Ok(part_notes::Direction::Along(d)) if says::is_size(&self.note.kind) => Some(d),
            _ => None,
        };
        let eye = Self::eye(cx);
        if let Some(plane) = self.plane.plane(&faces, along, eye.to) {
            self.lies = plane;
        }
        self.shown = part_notes::preview(&cx.doc, &cx.build, &self.note, &self.lies, units);
        let lines = self.shown.iter().flat_map(|s| part_notes::lines(s, eye));
        let pieces = |(points, _): (Vec<DVec3>, bool)| {
            let pairs = points.windows(2).map(|w| [w[0], w[1]]);
            pairs.collect::<Vec<_>>()
        };
        self.curves = match self.note.targets.is_empty() {
            true => Vec::new(),
            false => lines.flat_map(pieces).collect(),
        };
    }

    /// Why OK would not make it.
    fn ready(&self) -> Result<(), &'static str> {
        if self.note.targets.is_empty() {
            return Err("err_note_faces");
        }
        says::check(&self.note.kind)?;
        let Some(shown) = &self.shown else {
            return Err("err_note_faces");
        };
        if let Some(why) = shown.lost {
            return Err(why);
        }
        if let Some(measured) = &shown.measured {
            part_notes::deviations(&shown.note.kind, measured.value)?;
        }
        // Everything else may be meant; a value that is no number is not.
        if shown.wrong.contains(&Wrong::Value) {
            return Err("err_drw_gdt_value");
        }
        Ok(())
    }

    /// What the window says of the note: why it cannot be made, else what
    /// is wrong with its frame, where its tolerance comes from.
    fn state(&self, lang: Lang) -> String {
        if self.note.targets.is_empty() {
            return String::new();
        }
        if let Err(why) = self.ready() {
            return tr(lang, why).to_owned();
        }
        let Some(shown) = &self.shown else {
            return String::new();
        };
        let word = |w: &Wrong| tr(lang, w.key()).replace("{}", w.letter());
        let mut out: Vec<String> = shown.wrong.iter().map(word).collect();
        if shown.from_hole {
            out.push(tr(lang, "note_from_hole").to_owned());
        }
        out.join("\n")
    }

    fn show_selection(&self, cx: &mut Cx) {
        let item = |t: &Reference| match t {
            Reference::Sub(name @ SubName::Face(face)) => Some(SelItem::Sub {
                feature: face.feature,
                name: name.clone(),
            }),
            _ => None,
        };
        cx.selection = self.note.targets.iter().filter_map(item).collect();
    }
}

fn row(key: &'static str, value: FieldValue) -> Field {
    Field { key, value }
}

impl Command for PartNoteCommand {
    fn id(&self) -> &'static str {
        "part_note"
    }

    fn prompt(&self) -> &'static str {
        "prompt_part_note"
    }

    fn request(&self) -> Request {
        Request {
            pick: Some(SelFilter::Face),
            point: false,
            dialog: true,
        }
    }

    fn begin(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        if !cx.doc.is_part() {
            return Err("err_note_part");
        }
        for item in std::mem::take(&mut cx.selection) {
            self.pick(cx, &item);
        }
        Ok(Flow::Continue)
    }

    fn ok_ready(&self) -> Option<Result<(), &'static str>> {
        // None chosen and no face: what OK does may be the view's rule alone.
        if self.note.id == 0 && self.note.targets.is_empty() {
            return None;
        }
        Some(self.ready())
    }

    fn fields(&self) -> Vec<Field> {
        let filled = match self.note.targets.len() {
            0 => None,
            n => Some(Pick::Several(n)),
        };
        let mut out = Vec::new();
        if !self.rows.is_empty() {
            let there = FieldValue::Button {
                enabled: self.note.id != 0,
            };
            out.extend([
                row(
                    LIST,
                    FieldValue::List {
                        rows: self.rows.len(),
                        selected: self.at(),
                    },
                ),
                row(NEW, there.clone()),
                row(DELETE, there),
            ]);
        }
        out.push(says::kind_row(&self.note.kind));
        out.push(row(
            FACES,
            FieldValue::Slot {
                filled,
                active: true,
            },
        ));
        out.extend(says::rows(&self.note.kind));
        if self.shown.is_some() && !self.note.targets.is_empty() {
            out.push(row(SAYS, FieldValue::Text));
        }
        if !self.state(Lang::default()).is_empty() {
            out.push(row(STATE, FieldValue::Text));
        }
        out.push(more_heading());
        out.push(row(
            PLANE,
            FieldValue::Choice {
                options: planes::KEYS,
                selected: self.plane.index(),
            },
        ));
        let [along, up] = self.note.offset;
        out.push(row(ALONG, FieldValue::Length(along)));
        out.push(row(UP, FieldValue::Length(up)));
        let fixed = self.note.height;
        out.push(row(ON_SCREEN, FieldValue::Bool(fixed.is_none())));
        out.extend(fixed.map(|h| row(HEIGHT, FieldValue::Length(h))));
        out.push(row(HIDDEN, FieldValue::Bool(self.note.hidden)));
        out.push(row(STAYS, FieldValue::Bool(self.note.stays)));
        out.push(row(FACING, FieldValue::Bool(self.facing)));
        out
    }

    fn rows(&self, _key: &str) -> Vec<ListRow> {
        let one = |text: &String| ListRow {
            key: "",
            items: Vec::new(),
            text: Some(text.clone()),
        };
        self.rows.iter().map(one).collect()
    }

    fn select_row(&mut self, cx: &mut Cx, _key: &str, row: Option<usize>) {
        let table = &cx.doc.state.notes;
        let id = row.and_then(|i| self.ids.get(i));
        match id.and_then(|id| table.note(*id)).cloned() {
            Some(note) => {
                self.lies = table
                    .plane(note.plane)
                    .cloned()
                    .unwrap_or(self.lies.clone());
                self.plane = planes::Choice::Kept(self.lies.clone());
                self.placed = true;
                self.note = note;
            }
            None => self.start_new(cx),
        }
        self.show_selection(cx);
    }

    fn set_field_in(&mut self, cx: &mut Cx, key: &str, value: FieldValue) {
        match (key, value) {
            (FACES, FieldValue::Slot { filled: None, .. }) => {
                self.note.targets.clear();
                self.show_selection(cx);
            }
            (PLANE, FieldValue::Choice { selected, .. }) => {
                self.plane = planes::Choice::of(selected, &self.plane);
            }
            (ALONG, FieldValue::Length(v)) if v.is_finite() => {
                self.note.offset[0] = v;
                self.placed = true;
            }
            (UP, FieldValue::Length(v)) if v.is_finite() => {
                self.note.offset[1] = v;
                self.placed = true;
            }
            (ON_SCREEN, FieldValue::Bool(on)) => {
                self.note.height = (!on).then_some(self.note.height.unwrap_or(USUAL_HEIGHT));
            }
            (HEIGHT, FieldValue::Length(h)) if h.is_finite() && h > 0.0 => {
                self.note.height = Some(h);
            }
            (HIDDEN, FieldValue::Bool(on)) => self.note.hidden = on,
            (STAYS, FieldValue::Bool(on)) => self.note.stays = on,
            (FACING, FieldValue::Bool(on)) => self.facing = on,
            (key, value) => says::set_field(&mut self.note.kind, key, value, &cx.doc.state.notes),
        }
    }

    fn text(&self, key: &str, lang: Lang) -> String {
        match key {
            SAYS => (self.shown.as_ref()).map_or_else(String::new, |s| s.said.clone()),
            STATE => self.state(lang),
            key => says::text(&self.note.kind, key),
        }
    }

    fn set_text(&mut self, _cx: &mut Cx, key: &str, text: &str) -> Result<(), &'static str> {
        says::set_text(&mut self.note.kind, key, text)
    }

    fn multiline(&self, key: &str) -> bool {
        key == says::TEXT
    }

    /// A face picked joins the others, or leaves them when it is there.
    fn pick(&mut self, cx: &mut Cx, item: &SelItem) -> Flow {
        let SelItem::Sub { name, .. } = item else {
            return Flow::Continue;
        };
        let target = Reference::Sub(name.clone());
        if !matches!(name, SubName::Face(_)) || part_notes::face_of(&cx.build, &target).is_err() {
            return Flow::Continue;
        }
        let there = self.note.targets.iter().position(|t| *t == target);
        match there {
            Some(i) => {
                self.note.targets.remove(i);
            }
            None => self.note.targets.push(target),
        }
        if self.note.targets.len() == 1 && there.is_none() {
            // On the face, about its middle.
            let face = part_notes::face_of(&cx.build, &self.note.targets[0]).ok();
            let at = face.and_then(|f| planes::middle(&cx.build.shapes[f.shape], f.face));
            self.note.anchor = at.unwrap_or_default().to_array();
        }
        if !self.placed {
            // Clear of the part, whatever its size.
            let size = (cx.build.shapes.iter().filter_map(|s| s.extents()))
                .map(|(lo, hi)| lo.distance(hi))
                .fold(0.0, f64::max);
            let off = (0.2 * size).max(5.0).round();
            self.note.offset = [off, off];
        }
        self.show_selection(cx);
        Flow::Continue
    }

    fn sync(&mut self, cx: &mut Cx) {
        self.read(cx);
        cx.noting = (self.note.id != 0).then_some(self.note.id);
        self.update(cx);
    }

    fn overlay(&self) -> Overlay {
        Overlay {
            curves: self.curves.clone(),
            ..Overlay::default()
        }
    }

    fn holds_pick(&self) -> bool {
        !self.note.targets.is_empty()
    }

    fn press(&mut self, cx: &mut Cx, key: &str) -> Result<Flow, &'static str> {
        match key {
            NEW => {
                self.start_new(cx);
                self.show_selection(cx);
            }
            DELETE if self.note.id != 0 => {
                cx.doc.checkpoint();
                cx.doc.state.notes.remove(self.note.id);
                self.start_new(cx);
                self.show_selection(cx);
            }
            _ => {}
        }
        Ok(Flow::Continue)
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        self.update(cx);
        // The view alone was changed.
        let untouched = self.note.id == 0 && self.note.targets.is_empty();
        if untouched && self.facing != cx.doc.state.notes.facing {
            cx.doc.checkpoint();
            cx.doc.state.notes.facing = self.facing;
            return Ok(Flow::Finish);
        }
        self.ready()?;
        cx.doc.checkpoint();
        cx.doc.state.notes.facing = self.facing;
        let mut note = self.note.clone();
        let anchor = self.shown.as_ref().map(|s| s.anchor);
        note.anchor = anchor.unwrap_or(note.anchor.into()).to_array();
        let table = &mut cx.doc.state.notes;
        note.plane = table.take_plane(self.lies.clone());
        table.put(note);
        cx.selection.clear();
        Ok(Flow::Finish)
    }
}
