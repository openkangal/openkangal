// SPDX-License-Identifier: AGPL-3.0-or-later
//! Solution Quality (docs/design/solution-quality.md): whether the results
//! of a case can be relied on, in a verdict with its reasons and what to do
//! next; the error of the elements in colours, the places to look at, and a
//! finer mesh around one of them. `high.rs` has the highest stresses and
//! whether one of them is real.

mod high;

use super::analysis_cases::{text_row, Cases, KEY as CASES};
use super::analysis_setup::write;
use crate::analysis::{Solution, Study};
use crate::analysis_mesh_picture::{self as picture, Colours};
use crate::analysis_state::current_solution;
use crate::command::{
    Command, Cx, Field, FieldValue, Flow, ListRow, Overlay, Request, ViewRequest,
};
use crate::doc::FeatureId;
use crate::i18n::{tr, Lang};
use crate::picture::{Solved, Words};
use crate::solution_quality::findings::{all, verdict, Finding};
use crate::solution_quality::places::{spots, table, Spot};
use crate::solution_quality::trial::add_ball;
use crate::solution_quality::Quality;
use crate::table::{head, Cell, Table};
use crate::units::{NumberFormat, Quantity as Q};
use glam::DVec3;
use high::High;
use kangal_analysis::Outside;
use kangal_kernel::geom::Mesh;

const VERDICT: &str = "f_ana_solution_verdict";
const FINDINGS: &str = "f_ana_findings";
const NEXT: &str = "f_ana_next_steps";
const BODIES: &str = "f_ana_judged_bodies";
const MODES: &str = "f_ana_judged_modes";
const COLOUR: &str = "f_ana_solution_colour";
const SPOTS: &str = "f_ana_spots";
const REFINE: &str = "f_ana_refine_here";
const JUDGE: &str = "f_ana_judge";
const COLOURS: &[&str] = &[
    "ana_colour_none",
    "ana_colour_error",
    "ana_colour_jump",
    "ana_colour_stress",
];
/// The view of a place is this many times as wide as its element.
const AROUND: f64 = 8.0;
/// Around a refined place the elements are this part as large, within so many
/// of the old ones.
const FINER: f64 = 0.4;
const REACH: f64 = 2.5;

pub struct SolutionQuality {
    cases: Cases,
    quality: Option<Quality>,
    /// Why the case was not judged.
    refused: Option<&'static str>,
    findings: Vec<Finding>,
    next: Vec<&'static str>,
    spots: Vec<Spot>,
    spot_table: Table,
    high: High,
    bodies: Table,
    modes: Table,
    /// The row of [`COLOURS`].
    colour: usize,
    colours: Option<Colours>,
    /// The elements at the outside of all bodies, counted through them.
    outside: Outside,
    body: Option<FeatureId>,
    several: bool,
    marked: Option<usize>,
    refined: bool,
    format: NumberFormat,
    lang: Lang,
}

impl Default for SolutionQuality {
    fn default() -> SolutionQuality {
        SolutionQuality {
            cases: Cases::default(),
            quality: None,
            refused: None,
            findings: Vec::new(),
            next: Vec::new(),
            spots: Vec::new(),
            spot_table: Table::default(),
            high: High::default(),
            bodies: Table::default(),
            modes: Table::default(),
            colour: 1,
            colours: None,
            outside: Outside::default(),
            body: None,
            several: false,
            marked: None,
            refined: false,
            format: NumberFormat::default(),
            lang: Lang::En,
        }
    }
}

impl SolutionQuality {
    /// Judges the chosen case.
    fn judge(&mut self, cx: &Cx) -> Result<(), &'static str> {
        self.lang = cx.options.language;
        self.format = cx.options.reading_format();
        self.clear();
        let a = cx.doc.analysis().ok_or("err_ana_only")?;
        let study = self.cases.chosen().and_then(|id| a.study(id));
        let study = study.ok_or("err_ana_no_result")?;
        let quality = match Quality::of(a, study, &cx.analysis) {
            Ok(q) => q,
            Err("err_ana_stopped") => return Err("err_ana_stopped"),
            Err(why) => {
                self.refused = Some(why);
                return Ok(());
            }
        };
        let words = Words {
            lang: self.lang,
            format: &self.format,
        };
        let limits = &a.quality_limits();
        let found = spots(&quality, limits);
        let findings = all(a, study, &quality, &found, &words);
        let mut next: Vec<&'static str> = Vec::new();
        for f in findings.iter().filter_map(|f| f.next) {
            if !next.contains(&f) {
                next.push(f);
            }
        }
        let spot_table = table(&quality, &found, &words);
        let bodies = bodies_table(&quality, &words);
        let modes = modes_table(&quality, &words);
        let solved = Solved::of(a, study, &cx.analysis);
        let first = solved.iter().flat_map(|s| &s.parts).next();
        self.body = first.and_then(|p| Some(p.solid.as_ref()?.feature));
        self.several = quality.bodies.len() > 1;
        (self.findings, self.next) = (findings, next);
        (self.spots, self.spot_table) = (found, spot_table);
        (self.bodies, self.modes) = (bodies, modes);
        if let (Some(p), Some(s)) = (&quality.peaks, &solved) {
            self.high = High::of(a, p, s.fields.clone(), &words);
        }
        self.outside = outside(&quality);
        self.quality = Some(quality);
        self.recolour();
        Ok(())
    }

    fn clear(&mut self) {
        let (cases, colour) = (std::mem::take(&mut self.cases), self.colour);
        *self = SolutionQuality {
            cases,
            colour,
            format: std::mem::take(&mut self.format),
            lang: self.lang,
            ..SolutionQuality::default()
        };
    }

    fn recolour(&mut self) {
        let of = |values: fn(&kangal_analysis::Judged) -> &[f64]| {
            let bodies = self.quality.iter().flat_map(|q| &q.bodies);
            let all = bodies.flat_map(move |b| values(&b.judged));
            all.map(|v| Some(*v)).collect::<Vec<_>>()
        };
        let (values, q) = match self.colour {
            1 => (of(|j| &j.share), Q::Real),
            2 => (of(|j| &j.jump), Q::Pressure),
            3 => (of(|j| &j.stress), Q::Pressure),
            _ => (Vec::new(), Q::Real),
        };
        let title = tr(self.lang, COLOURS[self.colour.min(COLOURS.len() - 1)]);
        self.colours = Colours::of_values(values, title, q, false, &self.format);
    }

    /// Marks place `row`, or none when it is marked already, and shows it.
    fn mark(&mut self, cx: &mut Cx, row: Option<usize>) {
        self.marked = row.filter(|r| Some(*r) != self.marked);
        self.high.unmark();
        self.look(cx);
    }

    /// The same for the highest places.
    fn mark_high(&mut self, cx: &mut Cx, row: Option<usize>) {
        self.marked = None;
        let words = Words {
            lang: self.lang,
            format: &self.format,
        };
        self.high.mark(row, &words);
        self.look(cx);
    }

    /// The marked place of either list, with the size of its elements.
    fn marked_at(&self) -> Option<(DVec3, f64)> {
        let spot = self.marked.and_then(|r| self.spots.get(r));
        let spot = spot.map(|s| (s.at, s.size));
        spot.or_else(|| self.high.marked_at())
    }

    fn look(&self, cx: &mut Cx) {
        let Some((at, size)) = self.marked_at() else {
            return;
        };
        let half = DVec3::splat(size * AROUND / 2.0);
        cx.request_view(ViewRequest::ShowBox {
            lo: at - half,
            hi: at + half,
        });
    }

    /// Is the marked peak real? Its row then says so.
    fn try_peak(&mut self, cx: &mut Cx) -> Result<(), &'static str> {
        let study = self.cases.chosen().ok_or("err_ana_no_result")?;
        let row = self.high.try_marked(cx, study)?;
        self.judge(cx)?;
        self.mark_high(cx, Some(row));
        Ok(())
    }

    /// Adds a ball of smaller elements around the marked place to the mesh
    /// of the case.
    fn refine(&mut self, cx: &mut Cx) -> Result<(), &'static str> {
        let (at, size) = self.marked_at().ok_or("err_ana_no_spot")?;
        let mut next = cx.doc.analysis().ok_or("err_ana_only")?.clone();
        let study = self.cases.chosen().ok_or("err_ana_no_result")?;
        let added = add_ball(&mut next, study, at, REACH * size, FINER * size);
        added.ok_or("err_ana_no_result")?;
        write(cx, next);
        self.refined = true;
        Ok(())
    }

    /// Are there meshes to draw the part and its colours with?
    fn has_bodies(&self) -> bool {
        self.quality.as_ref().is_some_and(|q| !q.bodies.is_empty())
    }

    fn judged_rows(&self, out: &mut Vec<Field>) {
        let mut push = |key, value| out.push(Field { key, value });
        let list = |rows: usize, selected| FieldValue::List { rows, selected };
        push(VERDICT, FieldValue::Text);
        push(FINDINGS, list(self.findings.len(), None));
        if !self.next.is_empty() {
            push(NEXT, list(self.next.len(), None));
        }
        if self.has_bodies() {
            let (options, selected) = (COLOURS, self.colour);
            push(COLOUR, FieldValue::Choice { options, selected });
        }
        if !self.spots.is_empty() {
            push(SPOTS, list(self.spots.len(), self.marked));
        }
        self.high.push_rows(!self.refined, out);
        let mut push = |key, value| out.push(Field { key, value });
        if !self.spots.is_empty() || !self.high.table.rows.is_empty() {
            let enabled = self.marked_at().is_some() && !self.refined;
            push(REFINE, FieldValue::Button { enabled });
        }
        if self.refined {
            push("f_ana_note", FieldValue::Info("ana_note_refined_here"));
        }
        if self.several {
            push(BODIES, list(self.bodies.rows.len(), None));
        }
        if !self.modes.rows.is_empty() {
            push(MODES, list(self.modes.rows.len(), None));
        }
    }
}

/// The outsides of all bodies, their elements counted through.
fn outside(q: &Quality) -> Outside {
    let mut out = Outside::default();
    let mut before = 0;
    for b in &q.bodies {
        if let Ok(own) = b.meshed.outside(None) {
            out.triangles.extend(own.triangles);
            out.owners.extend(own.owners.iter().map(|e| e + before));
            out.edges.extend(own.edges);
            out.elements += own.elements;
        }
        before += b.meshed.elements();
    }
    out
}

fn bodies_table(q: &Quality, words: &Words) -> Table {
    let (lang, f) = (words.lang, words.format);
    let most = |all: &[f64]| all.iter().copied().fold(0.0, kangal_field::larger);
    Table {
        heads: vec![
            tr(lang, "ana_col_body").to_owned(),
            tr(lang, "ana_col_field_error").to_owned(),
            head(tr(lang, "ana_rep_stress"), f, Q::Pressure),
            head(tr(lang, "ana_col_jump"), f, Q::Pressure),
        ],
        rows: (q.bodies.iter())
            .map(|b| {
                vec![
                    Cell::text(&b.name),
                    Cell::percent(b.judged.error / 100.0),
                    Cell::of(f, Q::Pressure, most(&b.judged.stress)),
                    Cell::of(f, Q::Pressure, most(&b.judged.jump)),
                ]
            })
            .collect(),
    }
}

fn modes_table(q: &Quality, words: &Words) -> Table {
    let (lang, f) = (words.lang, words.format);
    let row = |(i, m): (usize, &crate::solution_quality::ModeJudged)| {
        vec![
            Cell::text((i + 1).to_string()),
            Cell::of(f, Q::Frequency, m.frequency),
            Cell::percent(m.too_high()),
            m.remainder.map_or(Cell::text("-"), Cell::percent),
        ]
    };
    Table {
        heads: vec![
            tr(lang, "ana_mode").to_owned(),
            head(tr(lang, "ana_col_frequency"), f, Q::Frequency),
            tr(lang, "ana_col_too_high").to_owned(),
            tr(lang, "ana_col_remainder_percent").to_owned(),
        ],
        rows: q.modes.iter().enumerate().map(row).collect(),
    }
}

impl Command for SolutionQuality {
    fn id(&self) -> &'static str {
        "ana_solution_quality"
    }

    fn prompt(&self) -> &'static str {
        "prompt_ana_solution_quality"
    }

    fn request(&self) -> Request {
        Request {
            pick: None,
            point: false,
            dialog: true,
        }
    }

    /// It marks the doubtful places on the part.
    fn needs_view(&self) -> bool {
        true
    }

    fn begin(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        let a = cx.doc.analysis().ok_or("err_ana_only")?;
        self.cases = Cases::of(cx, |s| {
            // The shapes of a buckling case have no stress to judge.
            let judged = |s: &Study, v: &Solution| {
                s.kind.has_peaks() || v.as_static().is_some() || v.as_frequency().is_some()
            };
            // Shells and bars have no solid elements.
            let own = |v: &Solution| v.as_heat().is_some() || v.as_flow().is_some();
            let heat_or_flow = current_solution(a, s, &cx.analysis).is_some_and(own);
            let solid = s.needs_mesh() || !s.needs_bodies();
            heat_or_flow
                || solid && current_solution(a, s, &cx.analysis).is_some_and(|v| judged(s, v))
        });
        if self.cases.chosen().is_none() {
            return Err("err_ana_no_result");
        }
        self.judge(cx)?;
        Ok(Flow::Continue)
    }

    fn reframes_preview(&self) -> bool {
        true
    }

    fn fields(&self) -> Vec<Field> {
        let mut out = Vec::new();
        self.cases.push_field(&mut out);
        if self.quality.is_some() {
            self.judged_rows(&mut out);
            return out;
        }
        if let Some(why) = self.refused {
            out.push(Field {
                key: "f_ana_note",
                value: FieldValue::Info(why),
            });
        }
        out.push(Field {
            key: JUDGE,
            value: FieldValue::Button { enabled: true },
        });
        out
    }

    fn rows(&self, key: &str) -> Vec<ListRow> {
        match key {
            CASES => self.cases.rows(),
            SPOTS => self.spot_table.list(),
            high::HIGH => self.high.table.list(),
            BODIES => self.bodies.list(),
            MODES => self.modes.list(),
            NEXT => {
                let line = |key: &&'static str| text_row(tr(self.lang, key).to_owned());
                self.next.iter().map(line).collect()
            }
            _ => {
                let line = |f: &Finding| text_row(f.text.clone());
                self.findings.iter().map(line).collect()
            }
        }
    }

    fn list_columns(&self, key: &str, _lang: Lang) -> Vec<String> {
        match key {
            SPOTS => self.spot_table.heads.clone(),
            high::HIGH => self.high.table.heads.clone(),
            BODIES => self.bodies.heads.clone(),
            MODES => self.modes.heads.clone(),
            _ => Vec::new(),
        }
    }

    fn list_sign(&self, key: &str, row: usize) -> Option<crate::command::RowSign> {
        match key {
            FINDINGS => Some(self.findings.get(row)?.grade.sign()),
            high::HIGH => self.high.sign(row),
            _ => None,
        }
    }

    fn select_row(&mut self, cx: &mut Cx, key: &str, row: Option<usize>) {
        match key {
            // Another case is judged when it is asked for: that takes a while.
            CASES => {
                self.cases.select(row);
                self.clear();
            }
            SPOTS => self.mark(cx, row),
            high::HIGH => self.mark_high(cx, row),
            _ => {}
        }
    }

    fn set_field_in(&mut self, _cx: &mut Cx, key: &str, value: FieldValue) {
        if let (COLOUR, FieldValue::Choice { selected, .. }) = (key, value) {
            self.colour = selected.min(COLOURS.len() - 1);
            self.recolour();
        }
    }

    fn press(&mut self, cx: &mut Cx, key: &str) -> Result<Flow, &'static str> {
        match key {
            JUDGE => self.judge(cx)?,
            REFINE => self.refine(cx)?,
            high::TRY => self.try_peak(cx)?,
            _ => {}
        }
        Ok(Flow::Continue)
    }

    fn text(&self, key: &str, lang: Lang) -> String {
        match key {
            VERDICT => tr(lang, verdict(&self.findings).key()).to_owned(),
            key => self.high.text(key).unwrap_or_default(),
        }
    }

    fn preview(&self, _cx: &Cx) -> Option<Mesh> {
        if !self.has_bodies() {
            return None;
        }
        Some(picture::part(&self.outside))
    }

    fn preview_replaces(&self, _cx: &Cx) -> Option<FeatureId> {
        self.body.filter(|_| self.has_bodies())
    }

    fn preview_replaces_all(&self) -> bool {
        self.several
    }

    fn overlay(&self) -> Overlay {
        let mut out = Overlay::default();
        picture::paint(&self.outside, self.colours.as_ref(), &mut out);
        let marked = self.marked.and_then(|i| {
            let spot = self.spots.get(i)?;
            let body = self.quality.as_ref()?.bodies.get(spot.body)?;
            Some((spot, body.meshed.edges(spot.element)?))
        });
        if let Some((spot, edges)) = marked {
            let text = tr(self.lang, spot.why.key()).to_owned();
            picture::mark(&edges, spot.at, text, &mut out);
        }
        self.high.overlay(&mut out);
        out
    }

    fn ok_ready(&self) -> Option<Result<(), &'static str>> {
        Some(Ok(()))
    }

    fn ok(&mut self, _cx: &mut Cx) -> Result<Flow, &'static str> {
        Ok(Flow::Finish)
    }
}
