// SPDX-License-Identifier: AGPL-3.0-or-later
//! Static study and Natural Frequencies study (docs/design/analysis-document.md,
//! "Commands"): a new study on what is chosen for it, or on nothing yet,
//! with the restraints of another study copied when asked. Definition
//! opens the same dialog on a study that is there.

use super::analysis_cases::text_row;
use super::analysis_setup::write;
use super::answers::Answers;
use super::courses::Courses;
use super::flyers::Flyers;
use super::pieces::{Pieces, TURN_ROUND};
use super::recording_row::RecordingRow;
use super::scheme_rows::SchemeRows;
use super::shaking::{self, range_found, Movers, Swings, Table, MOVES, SWINGS};
use super::study_base::{self, StudyBase};
use super::study_feeds::{self, Feeds};
use super::study_refining;
use super::study_rows;
use super::study_slice::{self, Slices};
use super::thrown_axis::Axes;
use crate::analysis::{Held, Hit, ItemId, Piece, Refinement, Shared, StudyKind, Thrown};
use crate::command::{
    Chart, Command, Cx, Field, FieldValue, Flow, ListRow, Request, SelFilter, SelItem,
};
use crate::forms::presets::Offered;
use crate::forms::Entries;
use crate::i18n::{tr, Lang};
use crate::units::{NumberFormat, Quantity};

const NAME: &str = "f_ana_case_name";
const COPY: &str = "f_ana_copy";

/// An Impact study set up for a piece that breaks off a turning body.
pub(crate) const CONTAINMENT: &str = "ana_case_containment";

pub struct StudySetup {
    /// Another command than that of the kind.
    command: Option<&'static str>,
    kind: StudyKind,
    editing: Option<ItemId>,
    name: String,
    /// Finer meshes until the error is small.
    refine: Option<Refinement>,
    /// What it is computed on instead of the whole bodies.
    slice: Slices,
    /// What a new one is computed on.
    base: StudyBase,
    /// What it takes from other studies.
    feeds: Feeds,
    /// What comes back into it from studies made with it.
    answers: Answers,
    /// Of a response case: what it is shaken by.
    table: Table,
    /// Of a study of a recorded sound: the file.
    recording: RecordingRow,
    /// Of a described kind: its tables over time.
    courses: Courses,
    /// Of a flame: the steps it burns by.
    scheme: SchemeRows,
    /// Of an impact: what can fly, and what can hold it.
    flyers: Flyers,
    /// Of an impact: the axis something was let go about.
    axes: Axes,
    /// Of an impact: the piece that breaks off.
    pieces: Pieces,
    movers: Movers,
    /// Of a harmonic response: how each of its loads swings.
    swings: Swings,
    /// Of a described kind with a list, what is asked for its lines.
    entries: Entries,
    /// Settings filled in from a list, such as the bearings of the library.
    offered: Option<Offered>,
    /// The studies restraints can be copied from, and the one chosen.
    others: Vec<(ItemId, String)>,
    copy: Option<usize>,
    nothing: String,
    format: NumberFormat,
    lang: Lang,
}

/// `text` as the name of study `own`, when no other one has it.
pub(crate) fn free_name(cx: &Cx, text: &str, own: Option<ItemId>) -> Result<String, &'static str> {
    let text = text.trim();
    let mut studies = cx.doc.analysis().into_iter().flat_map(|a| &a.studies);
    if text.is_empty() || studies.any(|s| s.name == text && Some(s.id) != own) {
        return Err("err_ana_case_name");
    }
    Ok(text.to_owned())
}

impl StudySetup {
    pub fn new(kind: StudyKind) -> Self {
        StudySetup {
            command: None,
            kind,
            editing: None,
            name: String::new(),
            refine: None,
            slice: Slices::default(),
            base: StudyBase::default(),
            feeds: Feeds::default(),
            answers: Answers::default(),
            table: Table::of(&[]),
            recording: RecordingRow::default(),
            courses: Courses::default(),
            scheme: SchemeRows::default(),
            flyers: Flyers::default(),
            axes: Axes::default(),
            pieces: Pieces::default(),
            movers: Movers::default(),
            swings: Swings::default(),
            entries: Entries::default(),
            offered: None,
            others: Vec::new(),
            copy: None,
            nothing: String::new(),
            format: NumberFormat::default(),
            lang: Lang::default(),
        }
    }

    /// An Impact study in which half of a turning body breaks off, until
    /// another piece is said.
    pub fn containment() -> Self {
        let turned = Thrown::USUAL;
        let half = Piece::half(turned.through, turned.direction());
        let hit = Hit {
            thrown: Some(Thrown {
                piece: Some(half),
                ..turned
            }),
            ..Hit::USUAL
        };
        StudySetup {
            command: Some(CONTAINMENT),
            ..StudySetup::new(StudyKind::Impact(hit))
        }
    }

    /// Body `id` is the one that turned: its axis is proposed.
    fn turned(&mut self, cx: &Cx, id: ItemId) {
        let shown = cx.doc.analysis().and_then(|a| Some(a.body(id)?.shown()));
        let source = cx.analysis.source.as_ref();
        if let Some(solid) = source.and_then(|s| s.solid(Some(shown?))) {
            self.axes.propose(&mut self.kind, solid);
        }
        self.pieces.follow(&mut self.kind);
    }
}

impl Command for StudySetup {
    fn id(&self) -> &'static str {
        self.command.unwrap_or(self.kind.command())
    }

    fn prompt(&self) -> &'static str {
        match self.editing {
            _ if self.pieces.active => "prompt_ana_piece",
            _ if super::thrown::is(self.kind) => "prompt_ana_thrown",
            Some(_) => "prompt_ana_case_edit",
            None => self.kind.about().prompt,
        }
    }

    fn request(&self) -> Request {
        Request {
            // For the axis something was let go about, or that of a slice.
            pick: (super::thrown::is(self.kind) || self.slice.takes_clicks())
                .then_some(SelFilter::EdgeOrFace),
            point: false,
            dialog: true,
        }
    }

    fn begin(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        let a = cx.doc.analysis().ok_or("err_ana_only")?;
        self.lang = cx.options.language;
        self.format = cx.options.reading_format();
        self.nothing = tr(self.lang, "ana_copy_nothing").to_owned();
        self.flyers = Flyers::of(a, self.lang);
        let edited = cx.analysis.edit.take().and_then(|id| a.study(id));
        if let Some(study) = edited {
            (self.editing, self.kind) = (Some(study.id), study.kind);
            let source = cx.analysis.source.as_ref();
            self.axes = Axes::of(self.kind, source, self.lang);
            self.pieces = Pieces::of(self.kind, source, self.lang);
            self.offered = Offered::of(self.kind);
            self.name = study.name.clone();
            self.refine = study.refine;
            self.slice = Slices::of(study.slice);
            self.table = Table::of(&study.curve);
            self.recording = RecordingRow::of(study.recording.as_ref());
            self.courses = Courses::of(a, study.kind, Some(study));
            self.scheme = SchemeRows::of(study);
            self.movers = Movers::of(study, self.lang);
            self.swings = Swings::of(study);
            let is_free = study.is_open(Shared::Mesh) || !study.reads(Shared::Mesh);
            let mesh = (!is_free).then_some(study.mesh);
            self.feeds = Feeds::of(a, study.kind, mesh, Some(study));
            self.answers = Answers::of(a, study);
            self.entries = Entries::of(study.kind, cx.analysis.source.as_ref(), &study.entries);
            return Ok(Flow::Continue);
        }
        self.axes = Axes::of(self.kind, cx.analysis.source.as_ref(), self.lang);
        self.pieces = Pieces::of(self.kind, cx.analysis.source.as_ref(), self.lang);
        let base = match self.command {
            Some(CONTAINMENT) => "Containment",
            _ => self.kind.base(),
        };
        self.name = a.next_name(base);
        self.offered = Offered::of(self.kind);
        self.entries = Entries::of(self.kind, cx.analysis.source.as_ref(), &[]);
        self.courses = Courses::of(a, self.kind, None);
        // Study From goes on from a study: from what that one has, too.
        let taken = cx.analysis.take.take();
        self.base = StudyBase::of(a, self.kind, taken.map(|t| t.0), self.lang);
        self.feeds = Feeds::of(a, self.kind, self.base.mesh(a), None);
        if let Some((from, what)) = taken {
            self.feeds.take(from, what);
        }
        let holds = self.kind.about().held != Held::ByInputs;
        self.others = (a.studies.iter())
            .filter(|_| holds)
            .filter(|s| s.supported().next().is_some() || !s.loads.is_empty())
            .map(|s| (s.id, s.name.clone()))
            .collect();
        // What holds the study it is made from holds this one too.
        let from = self.feeds.first();
        self.copy = self.others.iter().position(|o| Some(o.0) == from);
        Ok(Flow::Continue)
    }

    fn fields(&self) -> Vec<Field> {
        let mut out = vec![Field {
            key: NAME,
            value: FieldValue::Edit,
        }];
        self.base.push_row(&mut out);
        self.feeds.push_rows(&mut out);
        self.answers.push_rows(&mut out);
        self.flyers.push_rows(self.kind, &mut out);
        out.extend(self.offered.as_ref().map(|o| Field {
            key: o.list.key,
            value: FieldValue::List {
                rows: o.all.len() + 1,
                selected: Some(o.chosen(self.kind).map_or(0, |i| i + 1)),
            },
        }));
        self.slice.push_rows(self.kind, &mut out);
        out.extend(study_rows::rows(self.kind));
        (self.axes).put_rows(self.kind, !self.pieces.active, &mut out);
        self.pieces.put_rows(self.kind, &mut out);
        self.movers.push_row(self.kind, &mut out);
        self.swings.push_rows(self.kind, &mut out);
        self.entries.push_rows(&mut out);
        self.recording.push_rows(self.kind, &mut out);
        self.table.push_rows(self.kind, &mut out);
        self.courses.push_rows(self.kind, &mut out);
        self.scheme.push_rows(self.kind, &mut out);
        if self.slice.on.is_none() {
            study_refining::push_rows(self.kind, self.refine, &mut out);
        }
        if self.editing.is_none() && !self.others.is_empty() {
            out.push(Field {
                key: COPY,
                value: FieldValue::List {
                    rows: self.others.len() + 1,
                    selected: Some(self.copy.map_or(0, |i| i + 1)),
                },
            });
        }
        out
    }

    fn field_quantity(&self, key: &str) -> Option<Quantity> {
        study_feeds::quantity_of(key)
            .or_else(|| study_rows::quantity_of(key))
            .or_else(|| study_slice::quantity_of(key))
    }

    fn rows(&self, key: &str) -> Vec<ListRow> {
        if key == study_base::KEY {
            return self.base.list();
        }
        if let Some(rows) = self.feeds.list(key, &self.nothing) {
            return rows;
        }
        if let Some(rows) = self.answers.list(key, &self.nothing) {
            return rows;
        }
        if let Some(rows) = self.courses.list(key, self.lang) {
            return rows;
        }
        if let Some(names) = self.entries.list(key) {
            return names.into_iter().map(text_row).collect();
        }
        if let Some(o) = self.offered.as_ref().filter(|o| o.list.key == key) {
            let first = tr(self.lang, o.list.typed).to_owned();
            let names = o.all.iter().map(|p| p.name.clone());
            return std::iter::once(first).chain(names).map(text_row).collect();
        }
        if let Some(names) = self.flyers.list(self.kind, key) {
            return names.into_iter().map(text_row).collect();
        }
        if let Some(names) = self.axes.list(key).or_else(|| self.pieces.list(key)) {
            return names.into_iter().map(text_row).collect();
        }
        if key == MOVES {
            return self.movers.names().map(text_row).collect();
        }
        if key == SWINGS {
            let names = self.swings.names(&self.format);
            return names.into_iter().map(text_row).collect();
        }
        let names = self.others.iter().map(|s| s.1.clone());
        std::iter::once(self.nothing.clone())
            .chain(names)
            .map(text_row)
            .collect()
    }

    fn select_row(&mut self, cx: &mut Cx, key: &str, row: Option<usize>) {
        if key == study_base::KEY {
            self.base.select(row);
            // Results that need the mesh of their study: only of that one.
            if let Some(a) = cx.doc.analysis() {
                let mesh = self.base.mesh(a);
                self.feeds = Feeds::of(a, self.kind, mesh, None).keeping(&self.feeds);
            }
            return;
        }
        if self.feeds.select(key, row)
            || self.answers.select(key, row)
            || self.entries.select(key, row)
        {
            return;
        }
        if self.courses.select(key, row) {
            return;
        }
        if let Some(o) = self.offered.as_ref().filter(|o| o.list.key == key) {
            if let Some(i) = row.and_then(|r| r.checked_sub(1)) {
                self.kind = o.filled(self.kind, i);
            }
            return;
        }
        self.flyers.select(&mut self.kind, key, row);
        self.axes.select(&mut self.kind, key, row);
        self.pieces.select(&mut self.kind, key, row);
        if let StudyKind::Impact(Hit {
            flies: Some(id),
            thrown: Some(_),
            ..
        }) = self.kind
        {
            self.turned(cx, id);
        }
        if key == MOVES {
            self.movers.select(&mut self.kind, row);
        }
        if key == SWINGS {
            self.swings.select(row);
        }
        if key == COPY {
            self.copy = row
                .and_then(|r| r.checked_sub(1))
                .filter(|i| *i < self.others.len());
        }
    }

    fn press(&mut self, cx: &mut Cx, key: &str) -> Result<Flow, &'static str> {
        if key == TURN_ROUND {
            self.pieces.turn_round(&mut self.kind);
        }
        if key == range_found::KEY {
            let mesh = cx.doc.analysis().and_then(|a| match self.editing {
                Some(id) => a.study(id).map(|s| s.mesh),
                None => self.base.mesh(a),
            });
            range_found::propose(cx, &mut self.kind, mesh)?;
        }
        self.table.press(cx, self.kind, key);
        self.recording.press(cx, key);
        self.scheme.press(cx, key);
        Ok(Flow::Continue)
    }

    fn file_chosen(&mut self, key: &str, location: &str) {
        self.table.file_chosen(self.kind, key);
        self.scheme.file_chosen(key, location);
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        if self.pieces.set(&mut self.kind, key, &value) || self.slice.set(key, &value) {
            return;
        }
        if self.swings.set(key, &value) {
            return;
        }
        self.feeds.set(key, &value);
        self.answers.set(key, &value);
        self.courses.set(key, &value);
        self.entries.set(key, value);
        self.table.set(key, value);
        if self.axes.set(key, &value) {
            self.pieces.active = false;
        }
        if !study_refining::set(self.kind, &mut self.refine, key, &value) {
            study_rows::set(&mut self.kind, key, value);
        }
        self.pieces.follow(&mut self.kind);
    }

    fn pick(&mut self, cx: &mut Cx, item: &SelItem) -> Flow {
        if self.slice.takes_clicks() {
            self.slice.pick(cx, item);
            return Flow::Continue;
        }
        let of = match self.pieces.active {
            true => self.pieces.pick(cx, &mut self.kind, item),
            false => self.axes.pick(cx, &mut self.kind, item),
        };
        let breaks = matches!(self.kind, StudyKind::Impact(h)
            if h.thrown.is_some_and(|t| t.piece.is_some()));
        if let Some(id) = of.filter(|_| breaks) {
            self.flyers.turned(&mut self.kind, id);
            self.turned(cx, id);
        }
        Flow::Continue
    }

    fn text(&self, key: &str, _lang: Lang) -> String {
        match key {
            NAME => self.name.clone(),
            key => {
                let own = self.table.text(self.kind, key, &self.format);
                let own = own.or_else(|| self.courses.text(self.kind, key));
                let own = own.or_else(|| self.recording.text(key));
                let own = own.or_else(|| self.scheme.text(key));
                own.unwrap_or_default()
            }
        }
    }

    fn chart(&self, key: &str) -> Chart {
        let own = self.courses.chart(self.kind, key, self.lang);
        own.unwrap_or_else(|| shaking::table_chart(self.kind, self.table.drawn(), self.lang))
    }

    fn set_text(&mut self, cx: &mut Cx, key: &str, text: &str) -> Result<(), &'static str> {
        let taken = self.table.set_text(self.kind, key, text)?
            || self.courses.set_text(self.kind, key, text)?
            || self.recording.set_text(&mut self.kind, key, text)?
            || self.scheme.set_text(self.kind, key, text);
        if taken || key != NAME {
            return Ok(());
        }
        self.name = free_name(cx, text, self.editing)?;
        Ok(())
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        if let Some(why) = self.pieces.lacks(self.kind) {
            return Err(why);
        }
        if let Some(why) = self.slice.lacks() {
            return Err(why);
        }
        // Whether it holds cannot be told of a body that never breaks.
        let breaks = self
            .kind
            .blow()
            .is_some_and(|b| b.breaks_at > 0.0 || b.breaks_pull > 0.0);
        if self.command == Some(CONTAINMENT) && !breaks {
            return Err("err_ana_piece_no_break");
        }
        let back = self.answers.back();
        if back
            .iter()
            .any(|b| self.feeds.inputs().any(|i| i.what == b.what))
        {
            return Err("err_ana_back_twice");
        }
        let curve = self.table.curve(self.kind)?;
        let courses = self.courses.tables(self.kind);
        let scheme = self.scheme.kept(self.kind)?;
        let mut next = cx.doc.analysis().ok_or("err_ana_only")?.clone();
        let mut left_out = Vec::new();
        let id = match self.editing {
            Some(id) => id,
            None => {
                let id = next.new_study(self.kind, None)?;
                self.base.connect(&mut next, id)?;
                if let Some((from, _)) = self.copy.and_then(|i| self.others.get(i)) {
                    left_out = next.copy_conditions(*from, id);
                }
                id
            }
        };
        if let Some(study) = next.study_mut(id) {
            study.name.clone_from(&self.name);
            study.kind = self.kind;
            study.slice = self.slice.on.filter(|_| self.kind.takes_slices());
            study.refine = self.refine.filter(|_| study.slice.is_none());
            study.curve = curve;
            study.recording = self.recording.kept(self.kind);
            study.courses = courses;
            study.scheme = scheme;
            if self.editing.is_some() && self.kind.has_phases() {
                study.swings = self.swings.kept();
            }
            study.entries = self.entries.kept();
            study.back.clear();
        }
        // What takes it on its own mesh cannot follow it to finer ones.
        let taken = next.fed_by(id).next().is_some();
        // What goes to one bearing or load is chosen there.
        let own = next.study(id).map_or(&[][..], |s| &s.inputs);
        let placed = own.iter().filter(|i| i.to.is_some());
        let led = placed.chain(self.feeds.inputs()).cloned();
        let inputs = led.chain(self.courses.inputs(self.kind)).collect();
        next.set_inputs(id, inputs).map_err(|why| {
            match self.refine.is_some() && self.slice.on.is_none() && taken {
                true => "err_ana_refine_combined",
                false => why,
            }
        })?;
        if let Some(back) = back {
            next.answer(id, back)?;
        }
        write(cx, next);
        cx.analysis.current = Some(id);
        study_base::note_open(cx, id);
        // What is open is marked in the tree and on the map too; this is not.
        if !left_out.is_empty() {
            cx.note = Some(("ana_note_not_copied", left_out.join(", ")));
        }
        Ok(Flow::Finish)
    }
}
