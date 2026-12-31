// SPDX-License-Identifier: AGPL-3.0-or-later
//! The key figures on the card of a finished study: what is watched in it, and
//! where nothing watched has a value, what its kind gives. A study that was
//! computed always says something.

use super::FIGURES;
use crate::analysis::{Analysis, SensorKind, Solution, Study, StudyKind, Values};
use crate::analysis_sensors::value;
use crate::analysis_state::current_solution;
use crate::i18n::{tr, Lang};
use crate::session::Session;
use crate::units::{NumberFormat, Quantity};

/// So many of a list are said.
const OF_A_LIST: usize = 3;

impl Session {
    /// `Largest von Mises stress: 81 MPa`.
    pub(super) fn figures(&self, a: &Analysis, study: &Study) -> Vec<String> {
        let format = self.cx.options.reading_format();
        let Some(solution) = current_solution(a, study, &self.cx.analysis) else {
            return Vec::new();
        };
        let mut out: Vec<String> = found_none(self.lang, study.kind, solution, &format)
            .into_iter()
            .collect();
        let mut said = Vec::new();
        let mut add = |out: &mut Vec<String>, what: SensorKind| {
            if out.len() < FIGURES && !said.contains(&what) {
                said.push(what);
                let value = value(a, study, &self.cx.analysis, what, &format);
                out.extend(value.map(|v| format!("{}: {v}", tr(self.lang, what.key()))));
            }
        };
        for s in &study.sensors {
            add(&mut out, s.what);
        }
        if out.is_empty() {
            for what in study.kind.sensors() {
                add(&mut out, *what);
            }
        }
        if out.is_empty() {
            out = given(self.lang, study.kind, solution, &format);
        }
        out
    }
}

/// What a study looked for and did not find is its result as well.
fn found_none(
    lang: Lang,
    kind: StudyKind,
    solution: &Solution,
    format: &NumberFormat,
) -> Option<String> {
    let (StudyKind::Rotor(speeds), Values::Rotor(v)) = (kind, &solution.values) else {
        return None;
    };
    let most = format.result(Quantity::AngularVelocity, speeds.most);
    // Those that nothing drives are there all the same.
    let key = match v.criticals.is_empty() {
        true => "map_no_critical",
        false => "map_none_driven",
    };
    let text = tr(lang, key).replace("{}", &most);
    v.first().is_none().then_some(text)
}

/// The first numbers the kind gives, of a list its first ones.
fn given(lang: Lang, kind: StudyKind, solution: &Solution, format: &NumberFormat) -> Vec<String> {
    let numbers = kind.about().gives.numbers.iter();
    let of = |g: &crate::analysis::Given| {
        let all = g.read(&solution.values);
        let first = &all[..all.len().min(OF_A_LIST)];
        let more = if all.len() > OF_A_LIST { ", ..." } else { "" };
        let list = format.result_list(g.quantity, first);
        let unit = format.result_suffix(g.quantity);
        (!all.is_empty()).then(|| format!("{}: {list}{more}{unit}", tr(lang, g.name)))
    };
    numbers.filter_map(of).take(FIGURES).collect()
}
