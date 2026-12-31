// SPDX-License-Identifier: AGPL-3.0-or-later
//! What went into a study: material, mesh, restraints and loads, and what
//! is missing or doubtful about them.

use super::{note, row, table_block, Of, Report};
use crate::analysis::{
    Connection, CourseForm, ElementOrder, HeatPass, Input, Item, Study, Support, RECORDING_ROW,
};
use crate::analysis_case::size_of;
use crate::analysis_state::{current_solution, mesh_stamp};
use crate::analysis_words as words;
use crate::commands::analysis_load_table::{said, said_moved};
use crate::commands::analysis_typed_rows::said as typed;
use crate::commands::courses::in_line;
use crate::commands::{study_rows, study_slice};
use crate::doubts::{self, Shapes, Words};
use crate::forms::Entries;
use crate::joint_tables;
use crate::picture::{conditions, Conditions};
use crate::table::{Cell, Table};
use crate::units::Quantity as Q;
use kangal_analysis::QualityLimits;
use kangal_report::{Block, KeyValue, Level};

impl Report<'_> {
    /// What the sides do to each other, and how they pass heat when that is
    /// not the usual way.
    fn behaviour(&self, c: &Connection) -> String {
        let mut own = self.t(c.behaviour.said()).to_owned();
        let values = joint_tables::values_said(&self.words(), &c.behaviour);
        if !values.is_empty() {
            own = format!("{own}, {values}");
        }
        let heat = match c.heat {
            HeatPass::Perfect => return own,
            HeatPass::Conductance(h) => self.f.result(Q::HeatTransfer, h),
            HeatPass::Air(added) => self.f.result(Q::Length, added),
            HeatPass::Radiation { emissivity, air } => {
                let [a, b] = emissivity.map(|e| self.f.result_number(Q::Real, e));
                match air {
                    true => format!("{a}, {b}, {}", self.t("ana_heat_air")),
                    false => format!("{a}, {b}"),
                }
            }
            HeatPass::Filled { thick, conducts } => format!(
                "{}, {} W/(m\u{b7}K)",
                self.f.result(Q::Length, thick),
                self.f.result_number(Q::Real, conducts)
            ),
            HeatPass::Pressed(p) => {
                let air = if p.air { "ana_yes" } else { "ana_no" };
                let [a, b] = p.roughness.map(|r| self.f.result(Q::Length, r));
                format!(
                    "{}; {}: {}; {}: {a}, {b}; {}: {}; {}: {}",
                    self.f.result(Q::Pressure, p.pressure),
                    self.t("f_ana_pressed_hardness"),
                    self.f.result(Q::Pressure, p.hardness),
                    self.t("f_ana_pressed_rough_first"),
                    self.t("f_ana_pressed_slope"),
                    self.f.result_number(Q::Real, p.slope),
                    self.t("f_ana_pressed_air"),
                    self.t(air)
                )
            }
        };
        format!("{own}; {}: {heat}", self.t(HeatPass::KEYS[c.heat.index()]))
    }

    /// `Flow Network.1: Shaft.1`, `Rolling Bearing.1`.
    fn given(&self, input: &Input) -> Option<String> {
        let from = self.a.study(input.from)?;
        let line = input.course.as_ref().map(|c| format!(": {}", c.line));
        Some(format!("{}{}", from.name, line.unwrap_or_default()))
    }

    /// What kind of study it is and what is particular to it.
    pub(super) fn kind_rows(&self, study: &Study) -> Vec<KeyValue> {
        // A single case has no heading of its own: its name stands here.
        let mut kind = self.t(study.kind.command()).to_owned();
        if self.studies.len() == 1 {
            kind += &format!(" ({})", study.name);
        }
        let mut rows = vec![row(self.t("ana_rep_kind"), kind)];
        let settings = study_rows::said(study.kind, self.f, self.lang).into_iter();
        rows.extend(settings.map(|(key, value)| row(self.t(key), value)));
        if let Some(r) = study
            .recording
            .as_ref()
            .filter(|_| study.kind.takes_recording())
        {
            rows.push(row(self.t(RECORDING_ROW), r.name.clone()));
        }
        let here = |c: &&'static CourseForm| study.course_into(c.setting).is_none();
        for c in study.kind.courses().filter(here) {
            rows.push(row(self.t(c.key), in_line(study.course(c.setting))));
        }
        if let Some(s) = study.scheme.as_ref().filter(|_| study.burns_by_scheme()) {
            rows.push(row(self.t("f_ana_scheme"), s.name.clone()));
        }
        let source = self.sources.source.as_ref();
        let entries = Entries::of(study.kind, source, &study.entries);
        let entries = entries.said(self.f, self.lang).into_iter();
        rows.extend(entries.map(|(name, value)| row(&name, value)));
        for i in study.supported() {
            // What a bearing or a network gives, by the name it goes to.
            let given = study.inputs.iter().filter(|g| g.to == Some(i.id));
            rows.extend(given.filter_map(|g| Some(row(i.name, self.given(g)?))));
        }
        for c in study.kind.courses() {
            let given = study.course_into(c.setting).and_then(|g| self.given(g));
            rows.extend(given.map(|text| row(self.t(c.key), text)));
        }
        let whole = study.inputs.iter();
        let mut whole = whole
            .filter(|i| i.to.is_none() && i.course.is_none())
            .peekable();
        if whole.peek().is_some() {
            let part = |i: &Input| {
                let from = self.a.study(i.from).map_or("", |s| s.name.as_str());
                format!("{} \u{d7} {from}", self.f.result_number(Q::Real, i.factor))
            };
            let parts: Vec<String> = whole.map(part).collect();
            rows.push(row(self.t("f_ana_parts"), parts.join(" + ")));
        }
        rows
    }

    /// What is missing before it can be computed, and what is doubtful.
    pub(super) fn doubts(&self, study: &Study) -> Vec<Block> {
        let words = Words {
            lang: self.lang,
            f: self.f,
        };
        let mut shapes = Shapes::default();
        let all = doubts::of(self.a, study, self.sources, words, &mut shapes, false);
        all.into_iter()
            .map(|d| note(Level::Warning, d.text))
            .collect()
    }

    /// How the bodies hold on to each other.
    pub(super) fn connections(&self) -> Vec<Block> {
        let line = |c: &Connection| {
            let faces = |side| labels(&self.a.faces_of_side(side));
            [
                c.name.clone(),
                self.behaviour(c),
                faces(&c.first),
                faces(&c.second),
            ]
            .map(Cell::text)
            .to_vec()
        };
        let on = self.a.connections.iter().filter(|c| c.on);
        let heads = [
            "ana_rep_name",
            "ana_col_behaviour",
            "ana_rep_first",
            "ana_rep_second",
        ];
        let table = Table {
            heads: heads.map(|k| self.t(k).to_owned()).to_vec(),
            rows: on.map(line).collect(),
        };
        if table.rows.is_empty() {
            return Vec::new();
        }
        vec![table_block(self.t("ana_sec_connections"), table)]
    }

    pub(super) fn mesh(&self, of: &Of) -> Vec<Block> {
        let study = of.study;
        let mesh = self.a.mesh_of(study);
        let source = self.sources.source.as_ref();
        let Some(solid) = source.and_then(|s| s.solid(mesh.body)) else {
            return Vec::new();
        };
        let f = self.f;
        let order = match mesh.order {
            ElementOrder::Parabolic => "ana_order_parabolic",
            ElementOrder::Linear => "ana_order_linear",
        };
        let size = f.result(Q::Length, size_of(mesh, solid));
        let mut rows = vec![
            row(self.t("ana_rep_mesh"), size),
            row(self.t("ana_rep_order"), self.t(order)),
        ];
        let detail = words::detail(self.lang, &mesh.detail, f).into_iter();
        rows.extend(detail.map(|(key, v)| row(self.t(key), v)));
        if let Some(s) = &study.slice {
            let own = study_slice::lines(s, self.lang, f).into_iter();
            rows.extend(own.map(|(key, v)| row(self.t(key), v)));
        }
        if let Some(r) = study.refine {
            let change = match study.kind.form() {
                Some(_) => "f_ana_refine_change",
                None => {
                    let target = f.result_number(Q::Real, r.target);
                    rows.push(row(self.t("f_ana_refine_target"), target));
                    "f_ana_refine_settles"
                }
            };
            if let Some(settles) = r.settles {
                let settles = f.result_number(Q::Real, settles);
                rows.push(row(self.t(change), settles));
            }
        }
        if let Some(s) = current_solution(self.a, study, self.sources) {
            let counts = format!("{} / {}", s.elements, s.nodes);
            rows.push(row(self.t("f_ana_elements"), counts));
        }
        if let Some(quality) = self.quality(study) {
            rows.push(row(self.t("ana_rep_quality"), quality));
        }
        let mut out = vec![rows.into()];
        let sizes = &mesh.local_sizes;
        out.extend(self.items("ana_rep_local_sizes", sizes, |i| {
            let what = words::local_size(self.lang, &i.what, f);
            (what, self.places(i))
        }));
        out
    }

    /// How good the mesh is, while it is at hand.
    fn quality(&self, study: &Study) -> Option<String> {
        let (stamp, mesh) = self.sources.mesh.as_ref()?;
        let source = self.sources.source.as_ref()?;
        let same = study.refine.is_none() && *stamp == mesh_stamp(self.a, study, source);
        let limits = self.a.quality_limits();
        let report = mesh.quality_within(&limits, 0).ok().filter(|_| same)?;
        let reason = report.verdict.reason;
        Some(match limits == QualityLimits::default() {
            true => reason,
            false => format!("{reason} ({})", self.t("ana_mesh_own_limits")),
        })
    }

    pub(super) fn restraints(&self, of: &Of) -> Vec<Block> {
        let items = &of.study.restraints;
        let table = self.items("ana_sec_restraints", items, |i| {
            let what = words::restraint(self.lang, &i.what, self.f);
            (what + &said_moved(i, self.lang), self.places(i))
        });
        self.with_picture(of, table, Conditions::Restraints)
    }

    pub(super) fn loads(&self, of: &Of) -> Vec<Block> {
        let table = self.items("ana_sec_loads", &of.study.loads, |i| {
            let on = match self.places(i) {
                on if on.is_empty() => words::on_no_face(self.lang, &i.what, self.f),
                on => on,
            };
            let what = words::load_item(self.lang, i, self.f);
            (what + &said(i, self.lang) + &typed(i, self.lang), on)
        });
        self.with_picture(of, table, Conditions::Loads)
    }

    fn with_picture(&self, of: &Of, table: Option<Block>, which: Conditions) -> Vec<Block> {
        let mut out: Vec<Block> = table.into_iter().collect();
        let source = self.sources.source.as_ref();
        if let (true, false, Some(source)) = (self.pictures, out.is_empty(), source) {
            let key = match which {
                Conditions::Restraints => "ana_rep_held_at",
                Conditions::Loads => "ana_rep_loaded_at",
            };
            let scene = conditions(self.a, of.study, source, which);
            let caption = self.t(key).to_owned();
            out.extend(self.scene_figure(caption, &scene, 0.0, None));
        }
        out
    }

    /// The faces `i` stands on, picked ones and those of its groups.
    fn places<T>(&self, i: &Item<T>) -> String {
        labels(&self.a.with_groups(&i.supports, &i.groups))
    }

    /// A table of `items`: name, what it is, where it acts.
    fn items<T>(
        &self,
        caption: &'static str,
        items: &[Item<T>],
        say: impl Fn(&Item<T>) -> (String, String),
    ) -> Option<Block> {
        let line = |i: &Item<T>| {
            let (what, on) = say(i);
            [i.name.clone(), what, on].map(Cell::text).to_vec()
        };
        let heads = ["ana_rep_name", "ana_rep_value", "ana_rep_faces"];
        let table = Table {
            heads: heads.map(|k| self.t(k).to_owned()).to_vec(),
            rows: items.iter().map(line).collect(),
        };
        (!items.is_empty()).then(|| table_block(self.t(caption), table))
    }
}

fn labels(on: &[Support]) -> String {
    let labels: Vec<&str> = on.iter().map(|s| s.label.as_str()).collect();
    labels.join(", ")
}
