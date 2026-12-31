// SPDX-License-Identifier: AGPL-3.0-or-later
//! How far to trust a study (docs/design/analysis-report.md): one line for
//! each check, with what it said; one that did not run says so. Nothing here
//! is judged anew.

use super::{note, row, Of, Report};
use crate::analysis::{StaticValues, StressPeaks, Study, StudyKind};
use crate::analysis_bodies::{is_structure, material_of_body, taking};
use crate::analysis_state::{current_solution, material};
use crate::hand_check::work;
use crate::material::Material;
use crate::result_tables::unbalanced;
use crate::solution_quality::{peaks, trend};
use crate::units::Quantity as Q;
use kangal_matdata::{Property, Quality};
use kangal_report::{Block, KeyValue, Level};
use std::borrow::Cow;

/// The worst quality of the values behind `p` of `m`.
pub(super) fn quality_of(m: &Material, p: Property) -> Option<Quality> {
    let data = m.full_data();
    let all = data.values(p).into_iter().map(|v| v.quality);
    all.max_by_key(|q| q.doubt())
}

/// The text key of what `q` means for a strength.
fn quality_key(q: Quality) -> &'static str {
    match q {
        Quality::Standard => "ana_trust_standard",
        Quality::Measured => "ana_trust_measured",
        Quality::User => "ana_trust_user",
        Quality::Typical => "ana_trust_typical",
        Quality::Estimated => "ana_trust_estimated",
        Quality::Example => "ana_trust_example",
    }
}

/// Is a safety factor by such a strength one to be careful with?
pub(super) fn is_weak(q: Quality) -> bool {
    matches!(q, Quality::Estimated | Quality::Example)
}

impl Report<'_> {
    /// The materials of the bodies, each once.
    fn materials_used(&self, study: &Study) -> Vec<Cow<'_, Material>> {
        let Some(source) = self.sources.source.as_ref() else {
            return Vec::new();
        };
        if !is_structure(self.a) {
            return material(self.a, study, source).into_iter().collect();
        }
        let mut out: Vec<Cow<'_, Material>> = Vec::new();
        for t in taking(self.a, source) {
            let own = material_of_body(self.a, study, source, t.entry);
            out.extend(own.filter(|m| !out.iter().any(|o| o.name == m.name)));
        }
        out
    }

    /// What the yield strengths a safety factor rests on are worth, by the
    /// worst of them, and the temperature they are taken at.
    pub(super) fn strength_said(&self, study: &Study) -> Option<(Quality, String)> {
        let all = self.materials_used(study);
        let of = |m: &Cow<Material>| {
            let strong = m.yield_strength > 0.0;
            let q = strong.then(|| quality_of(m, Property::YieldStrength))??;
            Some((q, m.name.clone()))
        };
        let worst = all.iter().filter_map(of).max_by_key(|w| w.0.doubt())?;
        let what = self.t(quality_key(worst.0));
        let text = match self.a.temperature {
            Some(celsius) => {
                let kelvin = celsius + crate::analysis_sensors::ZERO_CELSIUS;
                let at = self.f.result(Q::Temperature, kelvin);
                self.with("ana_trust_strength_at", &[&worst.1, &at, what])
            }
            None => self.with("ana_trust_strength", &[&worst.1, what]),
        };
        Some((worst.0, text))
    }

    pub(super) fn peaks_of(&self, of: &Of) -> Option<StressPeaks> {
        let source = self.sources.source.as_ref();
        match &of.solved {
            Some(s) => peaks::of(self.a, of.study, source, &s.fields),
            None => of.study.peaks().cloned(),
        }
    }

    pub(super) fn trust(&self, of: &Of) -> Vec<Block> {
        let Some(solution) = current_solution(self.a, of.study, self.sources) else {
            return Vec::new();
        };
        let not_run = || self.t("ana_trust_not_run").to_owned();
        let line = |key: &'static str, said: Option<String>| -> KeyValue {
            row(self.t(key), said.unwrap_or_else(not_run))
        };
        let fixed = solution.as_static();
        let found = self.peaks_of(of);
        let mut rows = vec![
            line("ana_trust_error", fixed.and_then(|v| self.error_said(v))),
            line("ana_trust_meshes", fixed.and_then(|v| self.settled_said(v))),
            line(
                "ana_trust_balance",
                fixed.and_then(|v| self.balance_said(v)),
            ),
        ];
        // Heat and flow have no such peaks.
        if of.study.kind.has_peaks() {
            let words = self.words();
            let false_ones = found.as_ref().and_then(|p| peaks::said(p, &words));
            rows.push(line("ana_trust_peaks", false_ones));
            let tried = found.as_ref().and_then(|p| self.tried_said(p));
            rows.push(line("ana_trust_tried", tried));
        }
        rows.push(line("ana_trust_hand", self.hand_said(of.study)));
        rows.push(line("ana_trust_inputs", self.inputs_said(of.study)));
        rows.push(row(self.t("ana_trust_leaves_out"), self.left_out(of.study)));
        let version = format!("{} {}", kangal_core::name::SHOWN, env!("CARGO_PKG_VERSION"));
        rows.push(row(self.t("ana_trust_program"), version));
        let mut out = vec![rows.into()];
        // Those checks a kind makes of itself stand in its summary.
        if fixed.is_none() {
            out.push(note(Level::Note, self.t("ana_trust_own_checks")));
        }
        out
    }

    fn error_said(&self, v: &StaticValues) -> Option<String> {
        let error = self.f.result_number(Q::Real, v.error?);
        Some(self.with("ana_trust_error_said", &[&error]))
    }

    fn settled_said(&self, v: &StaticValues) -> Option<String> {
        let said = trend::sentences(v, &[], &self.words());
        (!said.is_empty()).then(|| said.join(". "))
    }

    fn balance_said(&self, v: &StaticValues) -> Option<String> {
        let (rest, part) = unbalanced(v)?;
        let part = self.f.result_number(Q::Real, 100.0 * part);
        let rest = self.f.result(Q::Force, rest);
        Some(self.with("ana_rep_balanced", &[&rest, &part]))
    }

    fn tried_said(&self, found: &StressPeaks) -> Option<String> {
        let words = self.words();
        let of = |p: &crate::analysis::HighPlace| {
            let said = peaks::tried(p.trial.as_ref()?.found, &words);
            let value = self.f.result(Q::Pressure, p.von_mises);
            Some(self.with("ana_find_tried", &[&value, &said]))
        };
        let all: Vec<String> = found.highest.iter().filter_map(of).collect();
        (!all.is_empty()).then(|| all.join(". "))
    }

    fn hand_said(&self, study: &Study) -> Option<String> {
        let own = self.a.hand_checks.iter().filter(|h| h.study == study.id);
        let words = self.words();
        let said = |h: &crate::analysis::HandCheck| {
            let worked = work(self.a, h, self.sources)?;
            Some(format!("{}: {}", h.name, worked.verdict(&words)))
        };
        let all: Vec<String> = own.filter_map(said).collect();
        (!all.is_empty()).then(|| all.join(". "))
    }

    /// The worst value of each material a study of stresses reads, and what
    /// is still to be checked.
    fn inputs_said(&self, study: &Study) -> Option<String> {
        const READ: [Property; 3] = [
            Property::Elasticity,
            Property::Density,
            Property::YieldStrength,
        ];
        let of = |m: &Cow<Material>| {
            let known = |p: Property| Some((quality_of(m, p)?, p));
            let all = READ.into_iter().filter_map(known);
            let (quality, worst) = all.max_by_key(|w| w.0.doubt())?;
            let what = self.t(quality_key(quality));
            let mut text = self.with("ana_trust_worst", &[&m.name, worst.label(), what]);
            let open = m.full_data().to_check();
            if !open.is_empty() {
                let open: Vec<&str> = open.into_iter().map(Property::label).collect();
                text += &format!("; {}: {}", self.t("ana_rep_to_check"), open.join(", "));
            }
            Some(text)
        };
        let all = self.materials_used(study);
        let all: Vec<String> = all.iter().filter_map(of).collect();
        (!all.is_empty()).then(|| all.join(". "))
    }

    /// What the kind of study takes for granted.
    fn left_out(&self, study: &Study) -> String {
        let key = match study.kind {
            StudyKind::Nonlinear(l) => match (l.yields, l.large) {
                (true, true) => "ana_leaves_time",
                (true, false) => "ana_leaves_large",
                (false, true) => "ana_leaves_yield",
                (false, false) => "ana_leaves_linear",
            },
            StudyKind::Static | StudyKind::Combined => "ana_leaves_static",
            StudyKind::Frequency { .. }
            | StudyKind::Buckling { .. }
            | StudyKind::Harmonic(_)
            | StudyKind::Random(_)
            | StudyKind::Shock(_)
            | StudyKind::MotionOverTime(_) => "ana_leaves_linear",
            kind if kind.has_peaks()
                && !matches!(kind, StudyKind::Drop(_) | StudyKind::Impact(_)) =>
            {
                "ana_leaves_linear"
            }
            _ => "ana_leaves_unsaid",
        };
        self.t(key).to_owned()
    }

    /// The highest places and the largest stress away from false ones.
    pub(super) fn peak_blocks(&self, of: &Of) -> Vec<Block> {
        let Some(found) = self.peaks_of(of).filter(|p| !p.highest.is_empty()) else {
            return Vec::new();
        };
        let words = self.words();
        let table = peaks::table(self.a, &found, &words);
        let mut out = vec![super::table_block(self.t("f_ana_high_places"), table)];
        if let Some(text) = peaks::away_said(&found, &words) {
            let name = self.t("f_ana_von_mises_away");
            out.push(vec![row(name, text)].into());
        }
        out
    }

    /// That the largest stress is false, with the safety factor by the one
    /// away from it.
    pub(super) fn false_peak(&self, of: &Of) -> Option<Block> {
        let found = self.peaks_of(of).filter(StressPeaks::is_highest_false)?;
        let mut text = peaks::said(&found, &self.words())?;
        let safety = crate::analysis_sensors::safety_away(self.a, of.study, self.sources);
        if let Some(factor) = safety {
            let factor = self.f.result_number(Q::Real, factor);
            text += ". ";
            text += &self.with("ana_rep_factor_away", &[&factor]);
        }
        Some(note(Level::Warning, text))
    }
}
