// SPDX-License-Identifier: AGPL-3.0-or-later
//! The tree of an analysis (docs/design/analysis-document.md, "The tree"):
//! Finite Element Model with the meshes and the property, then each study
//! with its restraints, loads, solution and sensors.

use crate::analysis::{
    self, item_of, material_item, solution_item, solution_of, Analysis, Feed, Held, Input, Item,
    MeshPart, Moment, ParameterStudy, Sensor, Shared, Shows, Study,
};
use crate::analysis_sensors::{mode_rows, value};
use crate::analysis_state::{self as state, Missing, Status};
use crate::doc::FeatureId;
use crate::i18n::tr;
use crate::session::Session;
use crate::units::Quantity;
use std::borrow::Cow;

/// How a row of the tree is marked.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum RowMark {
    #[default]
    None,
    /// Something is missing before it can be computed.
    Incomplete,
    /// To compute (again).
    OutOfDate,
    Failed,
    /// Switched off: it is kept, and does not count.
    Off,
}

/// One row of the analysis tree.
#[derive(Clone, Debug, PartialEq)]
pub struct AnalysisRow {
    pub depth: usize,
    pub text: String,
    /// The icon of the row: a command's id.
    pub icon: &'static str,
    /// What a click on the row selects (`Session::click`), if it can be.
    pub item: Option<FeatureId>,
    pub mark: RowMark,
    /// The study the commands work on; one row at most, and only when the
    /// analysis has several.
    pub current: bool,
    /// What is wrong with it, or its state, in words.
    pub note: Option<String>,
}

pub(crate) fn row(depth: usize, text: String, icon: &'static str) -> AnalysisRow {
    AnalysisRow {
        depth,
        text,
        icon,
        item: None,
        mark: RowMark::None,
        current: false,
        note: None,
    }
}

/// The command that edits row `f`.
pub(crate) fn command_of(a: &Analysis, f: FeatureId) -> Option<&'static str> {
    if f == material_item() {
        return Some("ana_material");
    }
    if let Some(study) = solution_of(f) {
        return a.study(study).map(|_| "ana_results");
    }
    let id = item_of(f)?;
    if a.body(id).is_some() {
        return Some("ana_bodies");
    }
    if a.connection(id).is_some() {
        return Some("ana_connection");
    }
    if a.group(id).is_some() {
        return Some("ana_face_group");
    }
    if a.parameter_study(id).is_some() {
        return Some("ana_vary");
    }
    if a.hand_check(id).is_some() {
        return Some("ana_hand");
    }
    if let Some(s) = a.study(id) {
        return Some(s.kind.command());
    }
    for m in &a.meshes {
        if m.id == id {
            return Some("ana_mesh");
        }
        if let Some(i) = m.local_sizes.iter().find(|i| i.id == id) {
            return Some(i.what.command());
        }
    }
    a.studies.iter().find_map(|s| {
        let restraint = s.restraints.iter().find(|i| i.id == id);
        let load = s.loads.iter().find(|i| i.id == id);
        let sensor = s.sensors.iter().find(|i| i.id == id);
        restraint
            .map(|r| r.what.command())
            .or(load.map(|l| l.what.command()))
            .or(sensor.map(|_| "ana_sensor"))
            .or(s.kept_of(id).map(|k| k.what.command()))
    })
}

impl Session {
    /// The tree of the analysis. Empty when the document is none.
    pub fn analysis_tree(&self) -> Vec<AnalysisRow> {
        let Some(a) = self.cx.doc.analysis() else {
            return Vec::new();
        };
        let mut rows = vec![row(0, self.cx.doc.state.name.clone(), "new_analysis")];
        self.model_rows(a, &mut rows);
        self.structure_rows(a, &mut rows);
        for study in &a.studies {
            self.study_rows(a, study, &mut rows);
            let own = a.hand_checks.iter().filter(|h| h.study == study.id);
            rows.extend(own.map(|h| AnalysisRow {
                item: Some(analysis::item(h.id)),
                ..row(2, h.name.clone(), "ana_hand")
            }));
        }
        rows.extend(a.parameter_studies.iter().map(|p| self.design_row(a, p)));
        rows
    }

    /// The row of a parameter study: its values hold, or have to be computed.
    fn design_row(&self, a: &Analysis, study: &ParameterStudy) -> AnalysisRow {
        let source = self.cx.analysis.source.as_ref();
        let holds = source.is_some_and(|s| state::designs_hold(a, study, s));
        let status = Status::OutOfDate {
            computed: study.outcome.is_some(),
        };
        AnalysisRow {
            item: Some(analysis::item(study.id)),
            mark: if holds {
                RowMark::None
            } else {
                RowMark::OutOfDate
            },
            note: (!holds).then(|| status.text(self.lang)),
            ..row(1, study.name.clone(), "ana_vary")
        }
    }

    /// `row`, saying what of `missing` is about it.
    pub(crate) fn about(
        &self,
        mut row: AnalysisRow,
        missing: &[Missing],
        is_about: impl Fn(&Missing) -> bool,
    ) -> AnalysisRow {
        let found: Vec<String> = (missing.iter().filter(|m| is_about(m)))
            .map(|m| m.text(self.lang))
            .collect();
        if !found.is_empty() {
            row.mark = RowMark::Incomplete;
            row.note = Some(found.join("; "));
        }
        row
    }

    /// A row of its own for each of `items`.
    fn item_rows<T>(
        &self,
        items: &[Item<T>],
        icon: impl Fn(&T) -> &'static str,
        missing: &[Missing],
        depth: usize,
        rows: &mut Vec<AnalysisRow>,
    ) {
        for i in items {
            let own = AnalysisRow {
                item: Some(analysis::item(i.id)),
                ..row(depth, i.name.clone(), icon(&i.what))
            };
            let lost = |m: &Missing| match m {
                Missing::Face { item, .. }
                | Missing::Unsure { item, .. }
                | Missing::SizeBody(item)
                | Missing::NotTaken(item) => *item == i.name,
                _ => false,
            };
            rows.push(self.about(own, missing, lost));
        }
    }

    /// A row for each of `items`, which are switched off.
    fn off_rows<T>(
        &self,
        items: &[Item<T>],
        icon: impl Fn(&T) -> &'static str,
        depth: usize,
        rows: &mut Vec<AnalysisRow>,
    ) {
        rows.extend(items.iter().map(|i| AnalysisRow {
            item: Some(analysis::item(i.id)),
            mark: RowMark::Off,
            note: Some(tr(self.lang, "ana_note_off").to_owned()),
            ..row(depth, i.name.clone(), icon(&i.what))
        }));
    }

    /// Finite Element Model: the meshes and the property.
    fn model_rows(&self, a: &Analysis, rows: &mut Vec<AnalysisRow>) {
        let t = |key: &str| tr(self.lang, key).to_owned();
        let sources = &self.cx.analysis;
        rows.push(row(1, t("ana_tree_model"), "ana_mesh"));
        for mesh in &a.meshes {
            self.mesh_rows(a, mesh, 2, rows);
        }
        if crate::analysis_bodies::is_structure(a) {
            // Every body has its own (analysis_tree_structure.rs).
            return;
        }
        if let Some(study) = state::current(a, sources) {
            rows.push(self.material_row(a, study, 2));
        }
    }

    /// A mesh and its local sizes.
    pub(crate) fn mesh_rows(
        &self,
        a: &Analysis,
        mesh: &MeshPart,
        depth: usize,
        rows: &mut Vec<AnalysisRow>,
    ) {
        let user = a.studies.iter().find(|s| s.mesh == mesh.id);
        let missing = user.map_or_else(Vec::new, |s| state::missing(a, s, &self.cx.analysis));
        let text = match &a.document {
            Some(l) => format!("{} : {}", mesh.name, l.name),
            None => mesh.name.clone(),
        };
        let own = AnalysisRow {
            item: Some(analysis::item(mesh.id)),
            ..row(depth, text, "ana_mesh")
        };
        rows.push(self.about(own, &missing, |m| {
            matches!(
                m,
                Missing::Part
                    | Missing::PartNotFound(_)
                    | Missing::PartNotUpdated(_)
                    | Missing::Solid
                    | Missing::SolidFailed(_)
            )
        }));
        let sizes = &mesh.local_sizes;
        self.item_rows(sizes, |s| s.command(), &missing, depth + 1, rows);
    }

    /// The material `study` is computed with.
    pub(crate) fn material_row(&self, a: &Analysis, study: &Study, depth: usize) -> AnalysisRow {
        let t = |key: &str| tr(self.lang, key).to_owned();
        let sources = &self.cx.analysis;
        let source = sources.source.as_ref();
        let material = (source.and_then(|s| state::material(a, study, s)))
            .or_else(|| a.material_of(study).map(Cow::Borrowed));
        let name = match study.is_open(Shared::Material) {
            true => t("map_not_connected"),
            false => material.map_or_else(|| t("ana_no_material"), |m| m.name.clone()),
        };
        let own = AnalysisRow {
            item: Some(material_item()),
            ..row(
                depth,
                format!("{} : {name}", t("ana_tree_property")),
                "ana_material",
            )
        };
        let missing = state::missing(a, study, sources);
        self.about(own, &missing, |m| {
            matches!(m, Missing::Material | Missing::Open(Shared::Material))
        })
    }

    /// That the commands work on `study`, and where its results go.
    fn study_note(&self, a: &Analysis, study: &Study, current: bool) -> Option<String> {
        let into: Vec<&str> = a.fed_by(study.id).map(|s| s.name.as_str()).collect();
        let current = current.then(|| tr(self.lang, "ana_current").to_owned());
        let feeds = (!into.is_empty())
            .then(|| tr(self.lang, "ana_goes_into").replace("{}", &into.join(", ")));
        let all: Vec<String> = current.into_iter().chain(feeds).collect();
        (!all.is_empty()).then(|| all.join("; "))
    }

    /// What goes into `study`: a click selects the study it comes from.
    pub(crate) fn input_rows(
        &self,
        a: &Analysis,
        study: &Study,
        depth: usize,
        rows: &mut Vec<AnalysisRow>,
    ) {
        let sources = &self.cx.analysis;
        for i in &study.inputs {
            let (Some(from), Some(feed)) = (a.study(i.from), study.feed_of(i)) else {
                continue;
            };
            let current = state::status(a, from, sources) == Status::UpToDate;
            let waits = || tr(self.lang, "ana_status_waiting").replace("{}", &from.name);
            rows.push(AnalysisRow {
                item: Some(analysis::item(i.from)),
                mark: match current {
                    true => RowMark::None,
                    false => RowMark::OutOfDate,
                },
                note: (!current).then(waits),
                ..row(
                    depth,
                    self.input_text(study, feed, i, from),
                    from.kind.command(),
                )
            });
        }
        for b in &study.back {
            let input = b.input();
            let (Some(from), Some(feed)) = (a.study(b.from), study.feed_of(&input)) else {
                continue;
            };
            let text = self.input_text(study, feed, &input, from);
            let text = tr(self.lang, "ana_comes_back").replace("{}", &text);
            rows.push(AnalysisRow {
                item: Some(analysis::item(b.from)),
                ..row(depth, text, from.kind.command())
            });
        }
    }

    /// `1 × Static.1`, `Temperature of Steady Heat.1, 120 s`.
    fn input_text(&self, study: &Study, feed: &Feed, input: &Input, from: &Study) -> String {
        let factor = crate::command::number_text(input.factor, 4);
        if feed.adds_up && !feed.is_placed() {
            return format!("{factor} \u{d7} {}", from.name);
        }
        let mut text = tr(self.lang, "ana_of")
            .replacen("{}", tr(self.lang, feed.name), 1)
            .replacen("{}", &from.name, 1);
        if let Some(course) = &input.course {
            text += &format!(": {}", course.line);
        } else if input.factor != 1.0 {
            text += &format!(" \u{d7} {factor}");
        }
        if let Moment::At(t) = input.moment {
            let format = self.cx.options.reading_format();
            text += &format!(", {}", format.result(Quantity::Time, t));
        }
        if let Some(to) = study.supported().find(|i| Some(i.id) == input.to) {
            text += &format!(" for {}", to.name);
        }
        text
    }

    /// A study with its sets.
    fn study_rows(&self, a: &Analysis, study: &Study, rows: &mut Vec<AnalysisRow>) {
        let sources = &self.cx.analysis;
        let missing = state::missing(a, study, sources);
        let current = a.studies.len() > 1 && self.current_study() == Some(study.id);
        let own = AnalysisRow {
            item: Some(analysis::item(study.id)),
            current,
            note: self.study_note(a, study, current),
            ..row(1, study.name.clone(), study.kind.command())
        };
        rows.push(self.about(own, &missing, |m| matches!(m, Missing::Feed(_))));
        self.input_rows(a, study, 2, rows);
        let sets = ["ana_tree_restraints", "ana_tree_loads"];
        self.condition_rows(study, &missing, sets, 2, rows);
        self.solution_rows(a, study, study.kind.about().solution, 2, rows);
        rows.push(row(2, self.set("ana_tree_sensors", study), "ana_sensor"));
        for s in &study.sensors {
            self.sensor_rows(a, study, s, 3, rows);
        }
    }

    /// `Restraints.2`: the name of a set of `study`.
    fn set(&self, key: &str, study: &Study) -> String {
        tr(self.lang, key).replace("{}", &study.number.to_string())
    }

    /// What holds and what loads `study`, below rows named by the text keys
    /// `sets`.
    pub(crate) fn condition_rows(
        &self,
        study: &Study,
        missing: &[Missing],
        sets: [&str; 2],
        depth: usize,
        rows: &mut Vec<AnalysisRow>,
    ) {
        let kind = study.kind.about();
        // Those a study cannot take are shown too: they can be deleted there.
        let is_held = !matches!(kind.held, Held::ByInputs | Held::Not);
        if is_held || !study.restraints.is_empty() || !study.off.restraints.is_empty() {
            rows.push(self.about(
                row(depth, self.set(sets[0], study), "ana_clamp"),
                missing,
                |m| *m == Missing::Restraint,
            ));
            let first = rows.len();
            let held = &study.restraints;
            self.item_rows(held, |r| r.command(), missing, depth + 1, rows);
            for (i, r) in study.restraints.iter().zip(&mut rows[first..]) {
                let own = study.given_to(i.id).is_none();
                if own && i.what.is_idle() && r.note.is_none() {
                    r.note = Some(state::Warning::IdleRestraint(i.name.clone()).text(self.lang));
                }
            }
            self.off_rows(&study.off.restraints, |r| r.command(), depth + 1, rows);
        }
        if study.kind.has_loads() || !study.loads.is_empty() || !study.off.loads.is_empty() {
            let icon = match kind.shows {
                Shows::Heat | Shows::HeatOfCurrent => "ana_heat_flow",
                Shows::Flow => "ana_inlet",
                Shows::Life => "ana_load_event",
                Shows::Form(_) => study.kind.form_loads().next().unwrap_or("ana_pressure"),
                _ => "ana_pressure",
            };
            let own = row(depth, self.set(sets[1], study), icon);
            rows.push(self.about(own, missing, |m| matches!(m, Missing::Load(_))));
            let first = rows.len();
            self.item_rows(&study.loads, |l| l.command(), missing, depth + 1, rows);
            for (l, r) in study.loads.iter().zip(&mut rows[first..]) {
                if study.is_idle_load(l) && r.note.is_none() {
                    r.note = Some(state::Warning::ZeroLoad(l.name.clone()).text(self.lang));
                }
            }
            self.off_rows(&study.off.loads, |l| l.command(), depth + 1, rows);
        }
    }

    /// The solution of `study` under the name of text key `name`, and what
    /// is kept of it.
    pub(crate) fn solution_rows(
        &self,
        a: &Analysis,
        study: &Study,
        name: &str,
        depth: usize,
        rows: &mut Vec<AnalysisRow>,
    ) {
        let status = state::status(a, study, &self.cx.analysis);
        rows.push(AnalysisRow {
            item: Some(solution_item(study.id)),
            mark: match &status {
                s if s.waits() => RowMark::OutOfDate,
                Status::Incomplete(_) => RowMark::Incomplete,
                Status::Failed(_) => RowMark::Failed,
                Status::OutOfDate { .. } => RowMark::OutOfDate,
                Status::UpToDate => RowMark::None,
            },
            note: Some(self.study_status_text(a, study, &status)),
            ..row(depth, self.set(name, study), "ana_results")
        });
        rows.extend(study.kept.iter().map(|k| AnalysisRow {
            item: Some(analysis::item(k.id)),
            ..row(depth + 1, k.name.clone(), k.what.command())
        }));
    }

    /// A sensor with its value.
    pub(crate) fn sensor_rows(
        &self,
        a: &Analysis,
        study: &Study,
        sensor: &Sensor,
        depth: usize,
        rows: &mut Vec<AnalysisRow>,
    ) {
        let sources = &self.cx.analysis;
        let format = self.cx.options.reading_format();
        let text = match value(a, study, sources, sensor.what, &format) {
            Some(v) => format!("{} : {v}", sensor.name),
            None => sensor.name.clone(),
        };
        rows.push(AnalysisRow {
            item: Some(analysis::item(sensor.id)),
            ..row(depth, text, "ana_sensor")
        });
        if sensor.what == analysis::SensorKind::Frequencies {
            for line in mode_rows(self.lang, a, study, sources, &format) {
                rows.push(row(depth + 1, line, "ana_sensor"));
            }
        }
    }
}
