// SPDX-License-Identifier: AGPL-3.0-or-later
//! What came out of a study in numbers, and whether it is good enough.

use super::trust::is_weak;
use super::{note, row, table_block, Of, Report};
use crate::analysis::{
    FrequencyValues, KeptResult, PathValues, StaticValues, Study, Values, WallLimits,
};
use crate::analysis_bodies::is_structure;
use crate::analysis_made_of::status_text;
use crate::analysis_sensors::safety;
use crate::analysis_state::{current_solution, material, status};
use crate::cut_forces::{self, Held};
use crate::joint_tables::JOINING;
use crate::picture::Solved;
use crate::reading;
use crate::result_tables as tables;
use crate::run_tables;
use crate::solution_quality::{peaks, trend};
use crate::table::Table;
use crate::units::Quantity as Q;
use crate::wall_limits::{self, Studies, Told};
use crate::wished_error;
use kangal_report::{Block, KeyValue, Level};
use kangal_walls::Rules;

/// Loads and reactions that differ by more than this part are reported: it
/// can be seen in the numbers shown.
const BALANCED: f64 = 1e-3;

impl Report<'_> {
    pub(super) fn values<'s>(&self, of: &Of<'s>) -> Option<&'s Values> {
        current_solution(self.a, of.study, self.sources).map(|s| &s.values)
    }

    /// What the study is, whether it is good enough, and its doubts.
    pub(super) fn summary(&self, of: &Of) -> Vec<Block> {
        let mut rows = self.kind_rows(of.study);
        let now = status(self.a, of.study, self.sources);
        let state = status_text(self.a, of.study, self.sources, &now, self.lang, self.f);
        let current = self.is_current(of);
        if current {
            rows.push(row(self.t("ana_rep_state"), state.clone()));
        }
        let mut out: Vec<Block> = vec![rows.into()];
        if !current {
            out.push(note(Level::Critical, state));
        }
        match self.values(of) {
            Some(Values::Static(v)) => {
                out.extend(self.conclusion(of, v));
                out.extend(self.balance_warning(v));
            }
            Some(Values::Buckling(v)) => out.push(self.buckling_summary(of, v)),
            Some(Values::Rotor(v)) => out.extend(self.rotor_summary(of, v)),
            Some(Values::Response(v)) => out.extend(self.response_summary(of, v)),
            Some(Values::Impact(v)) => out.extend(self.impact_summary(v)),
            Some(Values::Flow(v)) => out.extend(self.flow_summary(v)),
            Some(Values::Form(v)) => out.extend(self.form_summary(v)),
            Some(Values::Nonlinear(v)) => out.extend(self.nonlinear_summary(of, v)),
            Some(Values::Fatigue(v)) => out.push(self.fatigue_summary(of, v)),
            Some(Values::Heat(v)) => out.extend(self.heat_summary(v)),
            Some(Values::Frequency(v)) => {
                let lowest = v
                    .modes
                    .first()
                    .map(|m| self.f.result(Q::Frequency, m.frequency));
                let text = lowest.map(|f| self.with("ana_rep_lowest", &[&f]));
                out.extend(text.map(Block::Text));
            }
            None => {}
        }
        out.extend(self.false_peak(of).filter(|_| current));
        let solution = current_solution(self.a, of.study, self.sources);
        let said = solution.map_or(&[][..], |s| &s.notes);
        out.extend(said.iter().map(|text| note(Level::Note, text)));
        out.extend(self.doubts(of.study));
        out
    }

    /// The largest stress against the strength of the material and the
    /// safety factor asked for.
    fn conclusion(&self, of: &Of, v: &StaticValues) -> Option<Block> {
        let number = |v| self.f.result_number(Q::Real, v);
        let Some(factor) = self.factor(of, v) else {
            return Some(Block::Text(self.t("ana_rep_no_strength").to_owned()));
        };
        let target = self.setup.target;
        let part = self.with("ana_rep_yield", &[&number(100.0 / factor)]);
        let (level, key) = if factor < 1.0 {
            (Level::Critical, "ana_rep_yields")
        } else if factor < target {
            (Level::Warning, "ana_rep_below_target")
        } else {
            (Level::Note, "ana_rep_above_target")
        };
        let mut text = format!(
            "{part} {}",
            self.with(key, &[&number(factor), &number(target)])
        );
        // The factor is worth no more than the strength it rests on.
        let strength = self.strength_said(of.study);
        let weak = strength.as_ref().is_some_and(|s| is_weak(s.0));
        let level = match level {
            Level::Note if weak => Level::Warning,
            level => level,
        };
        if let Some((_, said)) = strength {
            text.push(' ');
            text += &said;
        }
        Some(note(level, text))
    }

    /// The safety factor of the body that yields first.
    fn factor(&self, of: &Of, v: &StaticValues) -> Option<f64> {
        if let Some(solved) = &of.solved {
            return solved.safety(v);
        }
        // Without the fields the numbers of a single solid are enough.
        if is_structure(self.a) {
            return None;
        }
        let own = material(self.a, of.study, self.sources.source.as_ref()?)?;
        safety(own.yield_strength, v.max_von_mises)
    }

    fn balance_warning(&self, v: &StaticValues) -> Option<Block> {
        let (rest, part) = tables::unbalanced(v).filter(|b| b.1 > BALANCED)?;
        let part = self.f.result_number(Q::Real, 100.0 * part);
        let rest = self.f.result(Q::Force, rest);
        let text = self.with("ana_rep_balance", &[&rest, &part]);
        Some(note(Level::Warning, text))
    }

    pub(super) fn results(&self, of: &Of) -> Vec<Block> {
        let mut out = match self.values(of) {
            Some(Values::Static(v)) => self.static_results(of, v),
            Some(Values::Buckling(v)) => {
                let table = tables::factors(&self.words(), v);
                vec![table_block(self.t("ana_rep_factors"), table)]
            }
            Some(Values::Rotor(v)) => self.rotor_results(of, v),
            Some(Values::Response(v)) => self.response_results(of, v),
            Some(Values::Impact(v)) => self.impact_results(v),
            Some(Values::Flow(v)) => self.flow_results(of, v),
            Some(Values::Form(v)) => self.form_results(v),
            Some(Values::Nonlinear(v)) => self.nonlinear_results(v),
            Some(Values::Fatigue(v)) => self.fatigue_results(of, v),
            Some(Values::Heat(v)) => self.heat_results(of, v),
            Some(Values::Frequency(v)) => self.modes(of, v),
            None => return Vec::new(),
        };
        out.extend(self.wished_error(of));
        out.extend(self.finer_meshes(of));
        out.extend(self.peak_blocks(of));
        out
    }

    fn wished_error(&self, of: &Of) -> Option<Block> {
        let solution = of.study.solution.as_ref()?;
        let said = wished_error::said(&self.words(), of.study, solution)?;
        Some(vec![row(self.t(wished_error::WISHED_ERROR), said)].into())
    }

    /// What each mesh of a refinement gave a study that is no static case.
    fn finer_meshes(&self, of: &Of) -> Option<Block> {
        let solution = of.study.solution.as_ref()?;
        if solution.rounds.is_empty() {
            return None;
        }
        let by_stress = of.study.refine.is_some_and(|r| r.by_stress);
        let table = tables::rounds(&self.words(), solution, by_stress);
        Some(table_block(self.t("ana_rep_refinement"), table))
    }

    fn static_results(&self, of: &Of, v: &StaticValues) -> Vec<Block> {
        let f = self.f;
        let largest = |key: &'static str, q: Q, v, at| -> KeyValue {
            let place = format!("{} {}", self.t("ana_rep_at"), self.triple(Q::Length, at));
            row(self.t(key), f.result(q, v)).note(place)
        };
        let mut rows = vec![
            largest(
                "ana_max_displacement",
                Q::Length,
                v.max_displacement,
                v.max_displacement_at,
            ),
            largest(
                "ana_max_von_mises",
                Q::Pressure,
                v.max_von_mises,
                v.max_von_mises_at,
            ),
        ];
        let energy = v.energy.map(|e| f.result(Q::Energy, e));
        rows.extend(energy.map(|e| row(self.t("ana_energy"), e)));
        let error = v
            .error
            .map(|e| format!("{} %", f.result_number(Q::Real, e)));
        rows.extend(error.map(|e| row(self.t("f_ana_error"), e)));
        let mut out = vec![rows.into()];
        if let Some(solved) = &of.solved {
            let bodies = tables::bodies(&self.words(), solved, 0);
            out.extend(self.unless_empty("ana_rep_bodies", bodies));
        }
        if !v.passes.is_empty() {
            let passes = tables::passes(&self.words(), v);
            out.push(table_block(self.t("ana_rep_refinement"), passes));
            let chart = trend::chart(v, &self.words());
            out.extend(chart.map(|c| super::figures::curve(self.t("f_ana_trend_chart"), c)));
            let causes = peaks::cause_of_highest(self.peaks_of(of).as_ref());
            let said = trend::sentences(v, &causes, &self.words());
            out.extend(said.into_iter().map(Block::Text));
        }
        out
    }

    fn modes(&self, of: &Of, v: &FrequencyValues) -> Vec<Block> {
        let fields = of.solved.as_ref().map(|s| &*s.fields);
        let words = self.words();
        let mass = row(self.t("f_ana_mass"), self.f.result(Q::Mass, v.mass));
        let modes = tables::modes(&words, v, fields);
        let effective = tables::effective_mass(&words, v);
        vec![
            vec![mass].into(),
            table_block(self.t("ana_frequencies"), modes),
            table_block(self.t("ana_rep_effective"), effective),
        ]
    }

    /// What each restraint of a static case carries, and whether it balances
    /// the loads; what the connections carry in any case.
    pub(super) fn forces(&self, of: &Of) -> Vec<Block> {
        let v = match self.values(of) {
            Some(Values::Static(v)) => Some(v),
            _ => None,
        };
        let mut out: Vec<Block> = v
            .map(|v| tables::reactions(&self.words(), of.study, v))
            .map(|table| table_block(self.t("ana_rep_reactions"), table))
            .into_iter()
            .collect();
        let solution = current_solution(self.a, of.study, self.sources);
        let joints = solution.map_or(&[][..], |s| &s.joints);
        let words = self.words();
        let carried = tables::connections(&words, self.a, joints);
        let bolts = tables::bolts(&words, self.a, joints);
        out.extend(self.unless_empty("ana_sec_connections", carried));
        out.extend(self.unless_empty("f_ana_bolts", bolts));
        for (key, table) in JOINING {
            out.extend(self.unless_empty(key, table(&words, self.a, joints)));
        }
        if let Some((rest, part)) = v.and_then(tables::unbalanced) {
            let part = self.f.result_number(Q::Real, 100.0 * part);
            let rest = self.f.result(Q::Force, rest);
            out.push(Block::Text(self.with("ana_rep_balanced", &[&rest, &part])));
        }
        out
    }

    fn unless_empty(&self, caption: &'static str, table: Table) -> Option<Block> {
        (!table.rows.is_empty()).then(|| table_block(self.t(caption), table))
    }

    /// How the values went over the computations, when there were several.
    pub(super) fn computations(&self, study: &Study) -> Vec<Block> {
        if study.runs.len() < 2 {
            return Vec::new();
        }
        let table = run_tables::table(study, &self.words());
        vec![table_block(self.t("f_ana_runs"), table)]
    }

    /// Force and moment along a kept path.
    fn kept_cuts(&self, of: &Of, solved: &Solved, name: &str, kept: &PathValues) -> Vec<Block> {
        let words = self.words();
        let held = Held::of(self.a, of.study, solved);
        let found = match cut_forces::along(solved, kept, held.as_ref()) {
            Ok(found) => found,
            Err(why) => return vec![note(Level::Warning, format!("{name}: {}", self.t(why)))],
        };
        let mut out = Vec::new();
        if found.cuts.len() > 1 {
            for moments in [false, true] {
                out.push(super::figures::curve(name, found.chart(&words, moments)));
            }
        }
        out.push(table_block(name, found.table(&words)));
        let said = [
            found.directions_said(&words),
            found.off_said(&words),
            found.stress_said(&words),
        ];
        out.extend(said.into_iter().flatten().map(|t| note(Level::Note, t)));
        out
    }

    /// Walls held against the limits of a file.
    fn kept_limits(&self, name: &str, kept: &WallLimits) -> Vec<Block> {
        let bad = |why: &str| vec![note(Level::Warning, format!("{name}: {why}"))];
        let rules = match Rules::read(&kept.rules) {
            Ok(rules) => rules,
            Err(why) => return bad(&why.to_string()),
        };
        let mut studies = match Studies::of(self.a, self.sources, &kept.loads) {
            Ok(studies) => studies,
            Err(why) => return bad(self.t(why)),
        };
        let checked = wall_limits::check(&mut studies, kept, &rules, self.lang);
        let words = self.words();
        let told = Told {
            checked: &checked,
            rules: &rules,
            words: &words,
        };
        let mut out = vec![table_block(name, told.table())];
        out.extend(told.verdict().map(Block::Text));
        out.push(note(Level::Note, told.by()));
        let doubts = told.notes().into_iter();
        out.extend(doubts.map(|t| note(Level::Warning, t)));
        out.push(note(Level::Note, self.t("wall_not_checked").to_owned()));
        out
    }

    /// The values kept at points and along paths.
    pub(super) fn kept_values(&self, of: &Of) -> Vec<Block> {
        let Some(solved) = &of.solved else {
            return Vec::new();
        };
        let words = self.words();
        let mut out = Vec::new();
        for kept in &of.study.kept {
            match &kept.what {
                KeptResult::Points(p) => {
                    let table = reading::points(solved, p, &words);
                    out.extend(table.map(|t| table_block(&kept.name, t)));
                }
                KeptResult::Path(p) if p.cuts.is_some() => {
                    out.extend(self.kept_cuts(of, solved, &kept.name, p));
                }
                KeptResult::Path(p) => match reading::path(solved, p) {
                    Ok(path) => {
                        out.push(super::figures::curve(&kept.name, path.chart(&words)));
                        let parts = path.split_table(&words);
                        out.extend(parts.map(|t| table_block(&kept.name, t)));
                    }
                    Err(why) => {
                        let text = format!("{}: {}", kept.name, self.t(why));
                        out.push(note(Level::Warning, text));
                    }
                },
                KeptResult::Limits(l) => out.extend(self.kept_limits(&kept.name, l)),
                KeptResult::Picture(_) => {}
            }
        }
        out
    }
}
