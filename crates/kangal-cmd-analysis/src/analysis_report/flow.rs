// SPDX-License-Identifier: AGPL-3.0-or-later
//! A flow in the report (docs/design/flow-case.md).

use super::figures::curve;
use super::{note, row, table_block, Of, Report};
use crate::air_tables;
use crate::analysis::{FlowGrade, FlowValues};
use crate::flow_tables as tables;
use crate::units::Quantity as Q;
use kangal_report::{Block, Level};

impl Report<'_> {
    pub(super) fn flow_summary(&self, v: &FlowValues) -> Vec<Block> {
        let number = |v| self.f.result_number(Q::Real, v);
        let mut out = Vec::new();
        if let Some(loss) = v.loss() {
            let said = [number(6e4 * v.rate()), number(loss)];
            let said = said.each_ref().map(String::as_str);
            out.push(Block::Text(self.with("ana_rep_flow_loss", &said)));
        }
        if let Some(s) = v.stream {
            let said = [
                self.f.result(Q::Force, v.push()),
                number(s.drag),
                number(s.lift),
            ];
            let said = said.each_ref().map(String::as_str);
            out.push(Block::Text(self.with("ana_rep_flow_drag", &said)));
        }
        if let Some(beats) = v.beats() {
            let said = number(beats);
            out.push(Block::Text(self.with("ana_rep_flow_beats", &[&said])));
        }
        if let Some(g) = &v.grains {
            let said = [g.caught, g.left, g.lingers].map(|p| format!("{} %", number(100.0 * p)));
            let said = said.each_ref().map(String::as_str);
            out.push(Block::Text(self.with("ana_rep_flow_grains", &said)));
        }
        if let Some(b) = &v.fire {
            let unburnt = format!("{} %", number(100.0 * b.unburnt));
            let said = [self.f.result(Q::Power, b.power), unburnt];
            let said = said.each_ref().map(String::as_str);
            out.push(Block::Text(self.with("ana_rep_fire", &said)));
        }
        let level = match v.quality.grade {
            FlowGrade::Good => Level::Note,
            FlowGrade::Usable => Level::Warning,
            FlowGrade::Doubtful => Level::Critical,
        };
        let grade = self.t(v.quality.grade.key());
        out.push(note(level, self.with("ana_rep_flow_grade", &[grade])));
        out
    }

    pub(super) fn flow_results(&self, of: &Of, v: &FlowValues) -> Vec<Block> {
        let f = self.f;
        let number = |v| f.result_number(Q::Real, v);
        let percent = |part: f64| format!("{} %", number(100.0 * part));
        let fastest = format!("{} m/s", number(v.fastest));
        let place = format!(
            "{} {}",
            self.t("ana_rep_at"),
            self.triple(Q::Length, v.fastest_at)
        );
        let [low, high] = v.pressures.map(number);
        let mut rows = vec![
            row(self.t("f_ana_flow_fastest"), fastest).note(place),
            row(
                self.t("f_ana_flow_pressures"),
                format!("{low} ... {high} Pa"),
            ),
            row(self.t("f_ana_flow_force"), self.triple(Q::Force, v.force)),
            row(
                self.t("f_ana_flow_friction"),
                self.triple(Q::Force, v.friction),
            ),
        ];
        if let Some(mach) = v.mach {
            rows.push(row(self.t("f_ana_flow_mach"), number(mach)));
        }
        if let Some(b) = &v.fire {
            let all = tables::fire(f, b).into_iter();
            rows.extend(all.map(|(key, said)| row(self.t(key), said)));
        }
        let air = v.air.iter().flat_map(|a| air_tables::read(f, a));
        rows.extend(air.map(|(key, said)| row(self.t(key), said)));
        if let Some(g) = &v.grains {
            let more = [
                ("f_ana_flow_hits", g.hits.map(percent)),
                ("f_ana_flow_stay", g.stay.map(|t| f.result(Q::Time, t))),
                ("f_ana_flow_bounces", g.bounces.map(number)),
            ];
            let more = more
                .into_iter()
                .filter_map(|(key, said)| Some((key, said?)));
            rows.extend(more.map(|(key, said)| row(self.t(key), said)));
            let done = tables::spray(f, g).into_iter();
            rows.extend(done.map(|(key, said)| row(self.t(key), said)));
        }
        if let Some(i) = &v.ice {
            let all = tables::ice(f, i).into_iter();
            rows.extend(all.map(|(key, said)| row(self.t(key), said)));
        }
        if let Some(heat) = v.heat {
            rows.push(row(
                self.t("f_ana_flow_wall_heat"),
                f.result(Q::Power, heat),
            ));
        }
        if let Some(all) = tables::degrees(f, v) {
            rows.push(row(self.t("f_ana_flow_degrees"), all));
        }
        let read = v.course.iter().flat_map(|c| tables::read(f, c));
        rows.extend(read.map(|(key, said)| row(self.t(key), said)));
        let q = &v.quality;
        rows.extend([
            row(self.t("f_ana_flow_reynolds"), number(v.reynolds)),
            row(self.t("f_ana_fluid_density"), number(v.density)),
            row(self.t("ana_flow_mass"), percent(q.mass)),
            row(self.t("ana_flow_momentum"), percent(q.momentum)),
            row(self.t("ana_flow_y_plus"), number(q.y_plus)),
        ]);
        let words = self.words();
        let mut out: Vec<Block> = vec![rows.into()];
        if !v.ends.is_empty() {
            let ends = tables::ends(&words, of.study, v);
            out.push(table_block(self.t("f_ana_flow_ends"), ends));
        }
        if let Some(a) = v.air.as_ref().filter(|a| !a.felt.is_empty()) {
            let table = air_tables::felt(&words, a);
            out.push(table_block(self.t("f_ana_air_felt"), table));
        }
        if let Some(g) = v.grains.as_ref().filter(|g| !g.by_size.is_empty()) {
            let table = tables::grains(&words, g);
            out.push(table_block(self.t("f_ana_flow_by_size"), table));
        }
        if let Some(c) = &v.course {
            let force = tables::course(&words, c);
            out.push(curve(self.t("f_ana_flow_course"), force));
            if let Some(s) = tables::spectrum(&words, c) {
                out.push(curve(self.t("f_ana_flow_spectrum"), s));
            }
        }
        let settling = tables::settling(&words, v);
        out.push(curve(self.t("f_ana_flow_settling"), settling));
        out
    }
}
