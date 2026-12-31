// SPDX-License-Identifier: AGPL-3.0-or-later
//! A rotor case in the report (docs/design/study-kinds.md, "Rotors"): are
//! the critical speeds far enough from the one it runs at?

use super::figures::curve;
use super::{note, row, table_block, Of, Report};
use crate::analysis::{Judged, RotorValues, Speeds, StudyKind};
use crate::rotor_tables as tables;
use crate::units::Quantity as Q;
use kangal_report::{Block, Level};

/// Closer to the running speed than this part a critical speed is reported.
const NEAR: f64 = 0.2;

impl Report<'_> {
    fn speeds(of: &Of) -> Speeds {
        match of.study.kind {
            StudyKind::Rotor(speeds) => speeds,
            _ => Speeds::USUAL,
        }
    }

    pub(super) fn rotor_summary(&self, of: &Of, v: &RotorValues) -> Vec<Block> {
        let speed = |s| self.f.result(Q::AngularVelocity, s);
        let Some(first) = v.first() else {
            let key = match v.twist {
                Some(_) => "ana_note_no_twist_critical",
                None => "ana_note_no_critical",
            };
            return vec![Block::Text(self.t(key).to_owned())];
        };
        let key = match v.twist {
            Some(_) => "ana_rep_twist_critical",
            None => "ana_rep_critical",
        };
        let mut out = vec![Block::Text(self.with(key, &[&speed(first)]))];
        let own = Self::speeds(of);
        let running = own.running;
        if let Some((nearest, away)) = v.nearest(own.runs()) {
            // By the wish of the user, where there is one.
            let is_near = |c| v.judged(c, &own) == Some(Judged::Near);
            let near = match own.apart > 0.0 {
                true => v.criticals.iter().any(is_near),
                false => away < NEAR,
            };
            let level = if near { Level::Critical } else { Level::Note };
            let part = self.f.result_number(Q::Real, 100.0 * away);
            let runs = match own.runs() {
                [from, to] if to > from => format!("{} \u{2013} {}", speed(from), speed(to)),
                _ => speed(running),
            };
            let said = [&*speed(nearest), &part, &runs];
            out.push(note(level, self.with("ana_rep_margin", &said)));
        }
        if let Some(said) = tables::clear(&self.words(), v, &own) {
            out.push(Block::Text(said));
        }
        if let Some(limit) = v.stable_up_to {
            out.push(note(
                Level::Warning,
                self.with("ana_rep_unstable", &[&speed(limit)]),
            ));
        }
        let driven = v.twist.as_ref().is_some_and(|t| !t.torques.is_empty());
        if driven && tables::is_undamped(v) {
            let said = self.t("ana_note_twist_undamped").to_owned();
            out.push(note(Level::Warning, said));
        }
        out
    }

    pub(super) fn rotor_results(&self, of: &Of, v: &RotorValues) -> Vec<Block> {
        let words = self.words();
        let quality = format!("{:.0e}", v.remainder);
        let rows = vec![row(self.t("ana_col_remainder"), quality)];
        let table = tables::criticals(&words, v, &Self::speeds(of));
        let whirl = tables::whirl_chart(&words, v, Self::speeds(of).also);
        let mut out = vec![
            rows.into(),
            table_block(self.t("f_ana_criticals"), table),
            curve(self.t("f_ana_whirl_chart"), whirl),
        ];
        if !v.map.is_empty() {
            let map = tables::map_chart(&words, v, &Self::speeds(of));
            out.push(curve(self.t("f_ana_map_chart"), map));
        }
        if v.twist.as_ref().is_some_and(|t| !t.torques.is_empty()) {
            let torques = tables::torques(&words, v);
            let over_speed = tables::torque_chart(&words, v);
            out.push(table_block(self.t("f_ana_twist_torques"), torques));
            out.push(curve(self.t("f_ana_twist_chart"), over_speed));
        }
        out
    }
}
