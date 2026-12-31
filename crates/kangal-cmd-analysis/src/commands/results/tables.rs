// SPDX-License-Identifier: AGPL-3.0-or-later
//! The tables of Results, and the bodies that are hidden through theirs.

use super::cuts::PICTURED;
use super::fatigue::CYCLES;
use super::flow::{BY_SIZE, ENDS, FELT, FLOW_MOMENTS};
use super::heat::{HEAT_FLOWS, MOMENTS, TERMINALS};
use super::high::HIGH_PLACES;
use super::impact::{BEARINGS, BLOW_MOMENTS, SHIELDS};
use super::inside::INSIDE;
use super::nonlinear::{STATES, STATE_JOINTS};
use super::rotor::{speeds, CRITICALS, TWIST};
use super::{
    Results, BODIES, BOLTS, CONNECTIONS, EFFECTIVE, MODES, PAIRS, PASSES, PEAK_LIST, PROBES,
    REACTIONS,
};
use crate::air_tables;
use crate::analysis::{ItemId, Study, Values};
use crate::analysis_sensors::safety_away;
use crate::command::{Chart, Cx};
use crate::fatigue_tables;
use crate::flow_tables;
use crate::forms::OfForm;
use crate::heat_tables;
use crate::joint_tables::JOINING;
use crate::nonlinear_tables;
use crate::result_tables as tables;
use crate::room_tables;
use crate::rotor_tables;
use crate::solution_quality::{peaks as high, trend};
use crate::table::Table;
use crate::wished_error;

/// The tables beside the picture.
#[derive(Default)]
pub(super) struct Tables {
    pub(super) modes: Table,
    pub(super) whirl: Chart,
    /// Of a rotor: its critical speeds over the bearings, and which bearings
    /// keep them away from where it runs.
    pub(super) map: Chart,
    pub(super) clear: Option<String>,
    /// Of a shaft line that twists: its torques.
    pub(super) twist: Table,
    pub(super) twist_chart: Chart,
    /// The motion of a response case, the load of a nonlinear one, the
    /// energies of a blow, or the life over the loads.
    pub(super) curve: Chart,
    /// Of a nonlinear case: the creep over the time, the tension of the
    /// bolts, and what the connections carry in the state on show.
    pub(super) creep: Option<Chart>,
    pub(super) tensions: Option<Chart>,
    pub(super) state_joints: Table,
    /// The pressure in closed rooms, of a nonlinear case or a blow.
    pub(super) rooms: Option<Chart>,
    /// Of a fatigue case, at its worst place.
    pub(super) cycles: Table,
    /// Where in a response case the worst is.
    pub(super) worst: String,
    pub(super) heat_flows: Table,
    pub(super) terminals: Table,
    /// What passes the openings of a flow.
    pub(super) ends: Table,
    /// Where the grains in a flow went, by their size.
    pub(super) by_size: Table,
    /// How people feel in a room, by height.
    pub(super) felt: Table,
    /// The force of a flow over time.
    pub(super) course: Chart,
    pub(super) spectrum: Option<Chart>,
    pub(super) effective: Table,
    /// Of a blow.
    pub(super) shields: Table,
    pub(super) pushed: Table,
    pub(super) reactions: Table,
    pub(super) connections: Table,
    pub(super) bolts: Table,
    /// In the order of [`JOINING`].
    pub(super) joining: Vec<Table>,
    pub(super) bodies: Table,
    pub(super) passes: Table,
    pub(super) peaks: Table,
    /// The highest stresses with what is known of them, the largest away
    /// from false ones in words, and the safety factor by that.
    pub(super) high: Table,
    pub(super) away: String,
    pub(super) safety_away: Option<f64>,
    /// Of a refined study: the error wished and the one reached.
    pub(super) wished_error: Option<String>,
    pub(super) probes: Table,
    /// The modes beside those of the study they are held against.
    pub(super) pairs: Table,
    /// Force and moment through the plane that cuts the picture open.
    pub(super) through: Table,
    /// What the value shown adds up to on it and in the bodies, and how far
    /// it is from another study.
    pub(super) inside: Table,
    /// What the refinement did to the results, in words and drawn.
    pub(super) trend: Vec<String>,
    pub(super) trend_chart: Option<Chart>,
    /// Of a described kind.
    pub(super) of_form: OfForm,
}

impl Results {
    pub(super) fn read_tables(&mut self, cx: &Cx, study: &Study) {
        // Those of the picture stay until it is drawn anew.
        let old = std::mem::take(&mut self.tables);
        let mut out = Tables {
            probes: old.probes,
            peaks: old.peaks,
            pairs: old.pairs,
            through: old.through,
            inside: old.inside,
            ..Tables::default()
        };
        let words = self.words();
        let fields = self.solved.as_ref().map(|s| &*s.fields);
        let source = cx.analysis.source.as_ref();
        let known = cx.doc.analysis().zip(self.solved.as_ref());
        let peaks = known.and_then(|(a, s)| high::of(a, study, source, &s.fields));
        if let (Some(a), Some(p)) = (cx.doc.analysis(), &peaks) {
            out.high = high::table(a, p, &words);
            out.away = high::away_said(p, &words).unwrap_or_default();
            // Without a false peak it is the factor above.
            let safety = safety_away(a, study, &cx.analysis);
            let values = self.solution.as_ref().map(|s| &s.values);
            let broke = matches!(values, Some(Values::Impact(v)) if v.broke_down());
            out.safety_away = safety.filter(|_| p.is_highest_false() && !broke);
        }
        match self.solution.as_ref().map(|s| &s.values) {
            Some(Values::Static(v)) => {
                out.reactions = tables::reactions(&words, study, v);
                out.passes = tables::passes(&words, v);
                let causes = high::cause_of_highest(peaks.as_ref());
                out.trend = trend::sentences(v, &causes, &words);
                out.trend_chart = trend::chart(v, &words);
            }
            Some(Values::Frequency(v)) => {
                out.modes = tables::modes(&words, v, fields);
                out.effective = tables::effective_mass(&words, v);
            }
            Some(Values::Buckling(v)) => out.modes = tables::factors(&words, v),
            Some(Values::Rotor(v)) => {
                let own = speeds(study);
                out.modes = rotor_tables::criticals(&words, v, &own);
                out.whirl = rotor_tables::whirl_chart(&words, v, own.also);
                out.map = rotor_tables::map_chart(&words, v, &own);
                out.clear = rotor_tables::clear(&words, v, &own);
                out.twist = rotor_tables::torques(&words, v);
                out.twist_chart = rotor_tables::torque_chart(&words, v);
            }
            Some(Values::Heat(v)) => {
                out.heat_flows = tables::heat_flows(&words, cx.doc.analysis(), study, v);
                out.modes = tables::moments(&words, v);
                if let Some(e) = &v.electric {
                    out.terminals = heat_tables::terminals(&words, study, e);
                }
            }
            Some(Values::Response(v)) => {
                out.curve = tables::response_chart(&words, study.kind, v);
                out.worst = tables::worst_at(&words, study.kind, v);
            }
            Some(Values::Impact(v)) => {
                out.modes = tables::blow_moments(&words, v);
                out.shields = tables::shields(&words, v);
                out.pushed = tables::pushed_bearings(&words, v);
                out.curve = tables::energy_chart(&words, v);
                out.course = tables::force_chart(&words, v);
                out.rooms = room_tables::pressures(&words, "ana_moment_ms", &v.rooms);
            }
            Some(Values::Nonlinear(v)) => {
                out.modes = nonlinear_tables::states(&words, v);
                out.curve = nonlinear_tables::load_curve(&words, v);
                out.creep = nonlinear_tables::creep_curve(&words, v);
                let along = nonlinear_tables::counted(v);
                out.rooms = room_tables::pressures(&words, along, &v.rooms);
                if let Some(a) = cx.doc.analysis() {
                    let step = self.picture.step;
                    out.tensions = nonlinear_tables::tensions(&words, a, v);
                    out.state_joints = nonlinear_tables::joints(&words, a, v, step);
                }
            }
            Some(Values::Flow(v)) => {
                out.ends = flow_tables::ends(&words, study, v);
                out.curve = flow_tables::settling(&words, v);
                if let Some(g) = &v.grains {
                    out.by_size = flow_tables::grains(&words, g);
                }
                if let Some(a) = &v.air {
                    out.felt = air_tables::felt(&words, a);
                }
                if let Some(c) = &v.course {
                    out.modes = flow_tables::moments(&words, c);
                    out.course = flow_tables::course(&words, c);
                    out.spectrum = flow_tables::spectrum(&words, c);
                }
            }
            Some(Values::Form(v)) => out.of_form = OfForm::read(&words, v),
            Some(Values::Fatigue(v)) => {
                out.curve = fatigue_tables::over_load(&words, study.kind, v);
                out.cycles = fatigue_tables::cycles(&words, v);
            }
            None => {}
        }
        if let (Some(a), Some(s)) = (cx.doc.analysis(), &self.solution) {
            out.connections = tables::connections(&words, a, &s.joints);
            out.bolts = tables::bolts(&words, a, &s.joints);
            // A static case has a table of its own.
            if out.passes.rows.is_empty() {
                let by_stress = study.refine.is_some_and(|r| r.by_stress);
                out.passes = tables::rounds(&words, s, by_stress);
            }
            let made = JOINING.iter().map(|(_, table)| table(&words, a, &s.joints));
            out.joining = made.collect();
        }
        let solution = self.solution.as_ref();
        out.wished_error = solution.and_then(|s| wished_error::said(&words, study, s));
        let solved = self.solved.as_ref();
        out.bodies = solved.map_or_else(Table::default, |s| {
            tables::bodies(&words, s, self.picture.step).with_marks(&self.hidden_bodies())
        });
        self.tables = out;
    }

    /// Which of the bodies are not shown.
    fn hidden_bodies(&self) -> Vec<bool> {
        let shown = &self.picture.bodies;
        let parts = self.solved.as_ref().map_or(&[][..], |s| &s.parts);
        let hidden = |b: Option<ItemId>| b.is_some_and(|b| !shown.contains(&b));
        parts
            .iter()
            .map(|p| !shown.is_empty() && hidden(p.body))
            .collect()
    }

    /// Body `row` is shown or no longer shown; the last one stays.
    pub(super) fn turn_body(&mut self, row: usize) {
        let mut hidden = self.hidden_bodies();
        let Some(own) = hidden.get_mut(row) else {
            return;
        };
        *own = !*own;
        let parts = self.solved.as_ref().map_or(&[][..], |s| &s.parts);
        let shown = parts.iter().zip(&hidden).filter(|p| !p.1);
        let shown: Vec<ItemId> = shown.filter_map(|p| p.0.body).collect();
        if !shown.is_empty() {
            let all = shown.len() == parts.len();
            self.picture.bodies = if all { Vec::new() } else { shown };
        }
    }

    pub(super) fn table(&self, key: &str) -> Option<&Table> {
        Some(match key {
            MODES | MOMENTS | CRITICALS | STATES | BLOW_MOMENTS | FLOW_MOMENTS => {
                &self.tables.modes
            }
            TWIST => &self.tables.twist,
            STATE_JOINTS => &self.tables.state_joints,
            CYCLES => &self.tables.cycles,
            HEAT_FLOWS => &self.tables.heat_flows,
            TERMINALS => &self.tables.terminals,
            ENDS => &self.tables.ends,
            BY_SIZE => &self.tables.by_size,
            FELT => &self.tables.felt,
            EFFECTIVE => &self.tables.effective,
            SHIELDS => &self.tables.shields,
            BEARINGS => &self.tables.pushed,
            REACTIONS => &self.tables.reactions,
            CONNECTIONS => &self.tables.connections,
            BOLTS => &self.tables.bolts,
            BODIES => &self.tables.bodies,
            PASSES => &self.tables.passes,
            PEAK_LIST => &self.tables.peaks,
            HIGH_PLACES => &self.tables.high,
            PROBES => &self.tables.probes,
            PAIRS => &self.tables.pairs,
            PICTURED => &self.tables.through,
            INSIDE => &self.tables.inside,
            key => match JOINING.iter().position(|(own, _)| *own == key) {
                Some(row) => self.tables.joining.get(row)?,
                None => return self.tables.of_form.table(key),
            },
        })
    }
}
