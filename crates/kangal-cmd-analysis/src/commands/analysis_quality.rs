// SPDX-License-Identifier: AGPL-3.0-or-later
//! Make Mesh and Mesh Quality (docs/design/analysis-options.md, "Mesh"):
//! the mesh of a case without computing it, drawn with its elements. The
//! first makes it when it is not made yet, the second asks for it. The
//! dialog shows how many elements there are and how long they took, how
//! good they are by limits of one's own, where the worst ones lie, what the
//! mesher could not do as asked, and the mesh itself, coloured and cut open
//! when wanted. Where no mesh could be made it shows the faces. A study that
//! makes a mesh of its own, such as the walls of a thin part, is refused.

use super::analysis_cases::{text_row, Cases, KEY as CASES};
use super::analysis_cut::Cut;
use super::analysis_mesh_bodies::{MeshBodies, KEY as BODIES};
use super::analysis_quality_limits::LimitRows;
use super::analysis_setup::{write, NO_ANALYSIS};
use super::join_there::JoinThere;
use crate::analysis::{Basis, Study};
use crate::analysis_make_mesh::{make_mesh, NoMesh};
use crate::analysis_mesh_picture::{self as picture, Colours};
use crate::analysis_mesh_words as words;
use crate::analysis_state::{current, missing, Missing};
use crate::command::{
    Command, Cx, Field, FieldValue, Flow, ListRow, Overlay, Request, ViewRequest,
};
use crate::doc::FeatureId;
use crate::i18n::{tr, Lang};
use crate::runs::time_text;
use crate::units::NumberFormat;
use glam::DVec3;
use kangal_analysis::{
    AnalysisError, Measure, Meshed, Outside, Paint, QualityLimits, QualityReport, Shown,
    WorstElement,
};
use kangal_kernel::geom::Mesh;
use std::sync::Arc;

const WORST: &str = "f_ana_worst";
const MEASURES: &str = "f_ana_measures";
const HISTOGRAM: &str = "f_ana_histogram";
const NOTES: &str = "f_ana_mesh_notes";
const COLOUR: &str = "f_ana_mesh_colour";
const DOUBTFUL: &str = "f_ana_only_doubtful";
/// How many of the worst elements are listed.
const LISTED: usize = 12;
/// The view of a worst element is this many times as wide as it is.
const AROUND: f64 = 6.0;

/// The colours offered: none, the size, then the measures in their order.
const COLOURS: &[&str] = &[
    "ana_colour_none",
    "ana_colour_size",
    "ana_colour_min_angle",
    "ana_colour_max_angle",
    "ana_colour_aspect",
    "ana_colour_shape",
    "ana_colour_jacobian",
    "ana_colour_volume",
    "ana_colour_edges",
    "ana_colour_condition",
    "ana_colour_edge_volume",
    "ana_colour_corner",
    "ana_colour_jump_size",
    "ana_colour_middle",
];

/// The colours of row `i` of [`COLOURS`].
fn paint_of(i: usize) -> Option<Paint> {
    match i {
        0 => None,
        1 => Some(Paint::Size),
        i => Measure::ALL.get(i - 2).map(|m| Paint::Measure(*m)),
    }
}

fn row_of(paint: Option<Paint>) -> usize {
    (0..COLOURS.len())
        .find(|i| paint_of(*i) == paint)
        .unwrap_or(0)
}

/// Why there is no mesh, and where.
struct Failed {
    text: String,
    faces: Vec<[DVec3; 3]>,
    at: Option<DVec3>,
    /// What can be joined for the mesh there.
    join: JoinThere,
}

pub struct MeshQuality {
    id: &'static str,
    /// Making the mesh is what it was started for.
    makes: bool,
    cases: Cases,
    bodies: MeshBodies,
    meshed: Option<Arc<Meshed>>,
    report: Option<QualityReport>,
    worst: Vec<WorstElement>,
    limits: LimitRows,
    /// The limits it judges by; those of the document until OK.
    own: QualityLimits,
    body: Option<FeatureId>,
    outside: Outside,
    colour: Option<Paint>,
    colours: Option<Colours>,
    /// Only the elements beyond a limit are shown.
    doubtful: bool,
    cut: Cut,
    /// The worst element marked.
    marked: Option<usize>,
    failed: Option<Failed>,
    lines: Lines,
    lang: Lang,
    format: NumberFormat,
}

/// The rows in words.
#[derive(Default)]
struct Lines {
    size: String,
    seconds: String,
    verdict: String,
    counts: String,
    measures: Vec<String>,
    histogram: Vec<String>,
    worst: Vec<String>,
    notes: Vec<String>,
}

impl MeshQuality {
    /// Mesh Quality: asks before it makes a mesh.
    pub fn new() -> MeshQuality {
        MeshQuality {
            id: "ana_quality",
            makes: false,
            cases: Cases::default(),
            bodies: MeshBodies::default(),
            meshed: None,
            report: None,
            worst: Vec::new(),
            limits: LimitRows::default(),
            own: QualityLimits::default(),
            body: None,
            outside: Outside::default(),
            colour: None,
            colours: None,
            doubtful: false,
            cut: Cut::default(),
            marked: None,
            failed: None,
            lines: Lines::default(),
            lang: Lang::En,
            format: NumberFormat::default(),
        }
    }

    /// Make Mesh: makes the mesh as it starts.
    pub fn making() -> MeshQuality {
        MeshQuality {
            id: "ana_make_mesh",
            makes: true,
            ..Self::new()
        }
    }

    /// The mesh the chosen case would be computed on, or that of the body
    /// chosen, when it is made.
    fn read(&mut self, cx: &Cx) {
        (self.lang, self.format) = (cx.options.language, cx.options.reading_format());
        let bodies = &mut self.bodies;
        let chosen = self.cases.chosen();
        let mut of = || {
            let a = cx.doc.analysis()?;
            bodies.mesh(a, a.study(chosen?)?, &cx.analysis)
        };
        let found = of();
        let same = match (&found, &self.meshed) {
            (Some((_, new)), Some(old)) => Arc::ptr_eq(new, old),
            _ => false,
        };
        if same {
            return;
        }
        (self.body, self.meshed) = found.map_or((None, None), |(b, m)| (Some(b), Some(m)));
        self.judge();
        self.recolour();
        self.slice();
    }

    fn looked_at(&self) -> Option<Measure> {
        match self.colour {
            Some(Paint::Measure(m)) => Some(m),
            _ => None,
        }
    }

    /// Judges the mesh by the limits and puts what is found into words.
    fn judge(&mut self) {
        let (lang, f, limits) = (self.lang, &self.format, &self.own);
        self.marked = None;
        self.limits.read(self.looked_at(), limits);
        let meshed = self.meshed.as_ref();
        self.report = meshed.and_then(|m| m.quality_within(limits, LISTED).ok());
        let (Some(m), Some(r)) = (meshed, &self.report) else {
            self.lines = Lines::default();
            return;
        };
        let looked = self.looked_at();
        self.worst = looked
            .and_then(|by| m.worst_by(by, limits, LISTED).ok())
            .unwrap_or_else(|| r.worst.clone());
        let histogram = looked.and_then(|by| r.measure(by));
        self.lines = Lines {
            size: format!("{} / {}", m.elements(), m.nodes()),
            seconds: match m.seconds() {
                s if s < 60.0 => format!("{s:.1} s"),
                s => time_text(s),
            },
            verdict: match m.rough() {
                Some(_) => format!(
                    "{}. {}",
                    tr(lang, "ana_mesh_rough"),
                    words::verdict(lang, r, limits)
                ),
                None => words::verdict(lang, r, limits),
            },
            counts: words::counts(lang, r),
            measures: words::measures(lang, r, f),
            histogram: histogram.map_or_else(Vec::new, |h| words::histogram(h, f)),
            worst: words::worst(&self.worst, f),
            notes: words::notes(lang, m, f),
        };
    }

    fn recolour(&mut self) {
        let of = self.meshed.as_ref().zip(self.colour);
        self.colours = of.and_then(|(m, paint)| {
            let title = tr(self.lang, COLOURS[row_of(Some(paint))]);
            Colours::of(m, paint, title, &self.format)
        });
    }

    fn slice(&mut self) {
        let shown = Shown {
            cut: self.cut.plane(),
            doubtful: self.doubtful,
        };
        let mesh = self.meshed.as_ref();
        let outside = mesh.and_then(|m| m.outside_of(shown, &self.own).ok());
        self.outside = outside.unwrap_or_default();
    }

    /// Makes the mesh of the chosen case. A part that cannot be meshed is no
    /// refusal: the dialog says why and shows where.
    fn make(&mut self, cx: &mut Cx) -> Result<(), &'static str> {
        let a = cx.doc.analysis().ok_or(NO_ANALYSIS)?;
        let study = (self.cases.chosen().and_then(|id| a.study(id))).ok_or(NO_ANALYSIS)?;
        let no_mesh = |m: &Missing| {
            matches!(
                m,
                Missing::Part
                    | Missing::PartNotFound(_)
                    | Missing::PartNotUpdated(_)
                    | Missing::Solid
                    | Missing::SolidFailed(_)
                    | Missing::NoBody
            )
        };
        let id = study.id;
        if missing(a, study, &cx.analysis).iter().any(no_mesh) {
            return Err("err_ana_incomplete");
        }
        self.failed = None;
        match make_mesh(cx, id, self.bodies.chosen()) {
            Ok(()) => cx.analysis.current = Some(id),
            Err(e) if e.why == AnalysisError::Stopped => return Err("err_ana_stopped"),
            Err(e) => self.fail(cx, &e),
        }
        Ok(())
    }

    /// Keeps why there is no mesh, and turns the view to the place.
    fn fail(&mut self, cx: &mut Cx, NoMesh { body, why }: &NoMesh) {
        let of = || {
            let a = cx.doc.analysis()?;
            let source = cx.analysis.source.as_ref()?;
            let study = a.study(self.cases.chosen()?)?;
            let solid = source.solid(body.or(a.mesh_of(study).body))?;
            Some((source, solid, a.mesh_of(study)))
        };
        let Some((source, solid, mesh)) = of() else {
            return;
        };
        let (lang, format) = (cx.options.language, cx.options.reading_format());
        let place = words::failure(why);
        let on = place.map_or_else(Vec::new, |at| words::failed_faces(solid, at));
        let supports = on.iter().filter_map(|f| source.support_on(lang, solid, *f));
        let join = JoinThere::of(mesh, supports.collect());
        let failed = Failed {
            text: words::why(lang, why, solid, source, &format),
            at: place.map(|at| at.point.into()),
            faces: picture::triangles(solid, &on),
            join,
        };
        let corners = failed.faces.iter().flatten().copied().chain(failed.at);
        if let Some([lo, hi]) = picture::around(corners, 0.0) {
            let margin = lo.distance(hi) / 2.0;
            cx.request_view(ViewRequest::ShowBox {
                lo: lo - margin,
                hi: hi + margin,
            });
        }
        self.failed = Some(failed);
    }

    /// Marks the worst element of `row`, or none when it is marked already,
    /// and shows it.
    fn mark(&mut self, cx: &mut Cx, row: Option<usize>) {
        self.marked = row.filter(|r| Some(*r) != self.marked);
        let Some(w) = self.marked.and_then(|r| self.worst.get(r)) else {
            return;
        };
        let place = DVec3::from(w.place);
        let half = DVec3::splat(w.size * AROUND / 2.0);
        cx.request_view(ViewRequest::ShowBox {
            lo: place - half,
            hi: place + half,
        });
    }

    fn look_by(&mut self, paint: Option<Paint>) {
        self.colour = paint;
        self.judge();
        self.recolour();
    }

    fn mesh_rows(&self, out: &mut Vec<Field>) {
        let mut push = |key, value| out.push(Field { key, value });
        push("f_ana_elements", FieldValue::Text);
        push("f_ana_mesh_time", FieldValue::Text);
        push("f_ana_quality", FieldValue::Text);
        push("f_ana_mesh_counts", FieldValue::Text);
        push(
            COLOUR,
            FieldValue::Choice {
                options: COLOURS,
                selected: row_of(self.colour),
            },
        );
        let judged = self.report.as_ref().map_or(&[][..], |r| &r.measures);
        let looked = (self.looked_at()).and_then(|m| judged.iter().position(|r| r.measure == m));
        let list = |lines: &[String], selected| FieldValue::List {
            rows: lines.len(),
            selected,
        };
        let l = &self.lines;
        push(MEASURES, list(&l.measures, looked));
        if !l.histogram.is_empty() {
            push(HISTOGRAM, list(&l.histogram, None));
        }
        self.limits.push_fields(out);
        for (key, lines, selected) in [(WORST, &l.worst, self.marked), (NOTES, &l.notes, None)] {
            if !lines.is_empty() {
                let value = list(lines, selected);
                out.push(Field { key, value });
            }
        }
        out.push(Field {
            key: DOUBTFUL,
            value: FieldValue::Bool(self.doubtful),
        });
        self.cut.push_fields(out);
    }
}

impl Command for MeshQuality {
    fn id(&self) -> &'static str {
        self.id
    }

    fn prompt(&self) -> &'static str {
        match self.meshed {
            Some(_) => "prompt_ana_quality",
            None => "prompt_ana_make_mesh",
        }
    }

    fn request(&self) -> Request {
        Request {
            pick: None,
            point: false,
            dialog: true,
        }
    }

    /// The mesh is there to be looked at.
    fn needs_view(&self) -> bool {
        true
    }

    fn begin(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        let a = cx.doc.analysis().ok_or(NO_ANALYSIS)?;
        // Its bodies would show elements it is not computed on.
        let own = |s: &Study| s.slice.is_some() || s.kind.about().basis == Basis::Own;
        if current(a, &cx.analysis).is_some_and(own) {
            return Err("err_ana_own_mesh");
        }
        self.own = a.quality_limits();
        self.cases = Cases::of(cx, |s| s.needs_mesh());
        self.bodies.begin(cx);
        self.read(cx);
        if self.makes && self.meshed.is_none() {
            self.make(cx)?;
            self.read(cx);
        }
        Ok(Flow::Continue)
    }

    fn sync(&mut self, cx: &mut Cx) {
        self.read(cx);
    }

    fn reframes_preview(&self) -> bool {
        true
    }

    fn fields(&self) -> Vec<Field> {
        let mut out = Vec::new();
        self.cases.push_field(&mut out);
        self.bodies.push_field(&mut out);
        if self.meshed.is_some() {
            self.mesh_rows(&mut out);
        } else {
            out.push(Field {
                key: "f_ana_status",
                value: match self.failed {
                    Some(_) => FieldValue::Text,
                    None => FieldValue::Info("ana_note_no_mesh"),
                },
            });
            if let Some(failed) = &self.failed {
                failed.join.push_fields(&mut out);
            }
        }
        out
    }

    fn rows(&self, key: &str) -> Vec<ListRow> {
        let l = &self.lines;
        let lines = match key {
            CASES => return self.cases.rows(),
            BODIES => return self.bodies.rows(self.lang),
            MEASURES => &l.measures,
            HISTOGRAM => &l.histogram,
            WORST => &l.worst,
            _ => &l.notes,
        };
        lines.iter().cloned().map(text_row).collect()
    }

    fn select_row(&mut self, cx: &mut Cx, key: &str, row: Option<usize>) {
        match key {
            CASES => {
                self.cases.select(row);
                self.failed = None;
                self.read(cx);
            }
            BODIES => {
                self.bodies.select(row);
                self.failed = None;
                self.read(cx);
            }
            // A click on the marked one takes the mark away, one on the
            // measure looked at its colours.
            WORST => self.mark(cx, row),
            MEASURES => {
                let measures = self.report.as_ref().map(|r| &r.measures);
                let picked = measures.zip(row).and_then(|(m, i)| m.get(i));
                let paint = picked.map(|m| Paint::Measure(m.measure));
                self.look_by(paint.filter(|p| Some(*p) != self.colour));
            }
            _ => {}
        }
    }

    fn set_field_in(&mut self, _cx: &mut Cx, key: &str, value: FieldValue) {
        match (key, value) {
            (COLOUR, FieldValue::Choice { selected, .. }) => {
                return self.look_by(paint_of(selected));
            }
            (DOUBTFUL, FieldValue::Bool(on)) => self.doubtful = on,
            _ => {
                let corners = self.outside.triangles.iter().flat_map(|t| t.0);
                let [lo, hi] = picture::around(corners, 0.0).unwrap_or_default();
                let looked = self.looked_at();
                if self.limits.set(looked, key, value, &mut self.own) {
                    self.judge();
                } else if !self.cut.set(key, value, (lo, hi)) {
                    return;
                }
            }
        }
        self.slice();
    }

    fn press(&mut self, cx: &mut Cx, key: &str) -> Result<Flow, &'static str> {
        if let Some(join) = self.failed.as_ref().map(|f| f.join.clone()) {
            if join.press(cx, key)? {
                self.make(cx)?;
                self.read(cx);
                return Ok(Flow::Continue);
            }
        }
        if self.limits.press(key, &mut self.own) {
            self.judge();
            self.slice();
        }
        Ok(Flow::Continue)
    }

    fn text(&self, key: &str, _lang: Lang) -> String {
        let l = &self.lines;
        match key {
            "f_ana_elements" => l.size.clone(),
            "f_ana_mesh_time" => l.seconds.clone(),
            "f_ana_quality" => l.verdict.clone(),
            "f_ana_mesh_counts" => l.counts.clone(),
            "f_ana_status" => (self.failed.as_ref()).map_or_else(String::new, |f| f.text.clone()),
            _ => String::new(),
        }
    }

    fn preview(&self, _cx: &Cx) -> Option<Mesh> {
        self.meshed.as_ref()?;
        Some(picture::part(&self.outside))
    }

    fn preview_replaces(&self, _cx: &Cx) -> Option<FeatureId> {
        self.body
    }

    fn preview_replaces_all(&self) -> bool {
        self.bodies.shows_all()
    }

    fn overlay(&self) -> Overlay {
        let mut out = Overlay::default();
        if let Some(Failed {
            faces,
            at: Some(at),
            ..
        }) = &self.failed
        {
            picture::failed(faces, *at, &mut out);
        }
        picture::paint(&self.outside, self.colours.as_ref(), &mut out);
        let found = self
            .marked
            .and_then(|i| Some((self.worst.get(i)?, self.lines.worst.get(i)?)));
        if let (Some((w, text)), Some(m)) = (found, &self.meshed) {
            if let Some(edges) = m.edges(w.element) {
                picture::mark(&edges, w.place.into(), text.clone(), &mut out);
            }
        }
        out
    }

    fn ok_ready(&self) -> Option<Result<(), &'static str>> {
        Some(Ok(()))
    }

    // The first OK makes the mesh and opens the dialog on it; the next one
    // closes it and keeps the limits that were changed.
    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        if self.meshed.is_some() {
            let mut next = cx.doc.analysis().ok_or(NO_ANALYSIS)?.clone();
            if next.quality_limits() != self.own {
                next.set_quality_limits(&self.own);
                write(cx, next);
            }
            return Ok(Flow::Finish);
        }
        self.make(cx)?;
        if self.failed.is_some() {
            return Err("err_ana_no_mesh");
        }
        cx.follow_up = Some(self.id);
        Ok(Flow::Finish)
    }
}
