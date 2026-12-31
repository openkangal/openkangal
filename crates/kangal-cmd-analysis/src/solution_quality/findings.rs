// SPDX-License-Identifier: AGPL-3.0-or-later
//! The numbers of a judged solution as what is good, what to look at and
//! what must not be used, each with what to do next, and the verdict of all
//! of them (docs/design/solution-quality.md, "Limits").

use super::places::{Spot, Why};
use super::{heat_and_flow, peaks, trend, Quality};
use crate::analysis::{Analysis, JointCondition, StaticValues, StressPeaks, Study, Tried};
use crate::command::RowSign;
use crate::i18n::{tr, Lang};
use crate::mesh_doubts::Doubt;
use crate::picture::Words;
use crate::result_tables::unbalanced;
use crate::units::Quantity as Q;
use kangal_analysis::Behaviour;

/// From the first value on it is looked at, from the second on not used.
pub(super) type Limits = [f64; 2];
/// The estimated error, percent of the energy norm.
const ERROR: Limits = [10.0, 30.0];
/// What is left between loads and reactions, as a part.
const BALANCE: Limits = [1e-3, 1e-2];
/// The energy of the loads against that of the field, as a part.
const ENERGY: Limits = [1e-2, 5e-2];
/// The jump of the stress at the highest one, as a part of it.
const JUMP: Limits = [0.15, 0.5];
/// How much too high a frequency may be, as a part.
const FREQUENCY: Limits = [0.02, 0.10];
/// The remainder of a mode, as a part.
const REMAINDER: Limits = [1e-3, 1e-2];
/// So much of the mass the modes should move in a direction they are used
/// for.
const MASS: f64 = 0.8;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Grade {
    Good,
    LookAt,
    DoNotUse,
}

#[derive(Clone, Debug)]
pub(crate) struct Finding {
    pub(crate) grade: Grade,
    pub(crate) text: String,
    /// What to do about it.
    pub(crate) next: Option<&'static str>,
}

impl Grade {
    pub(super) fn of(value: f64, [look, bad]: Limits) -> Grade {
        match value {
            v if v.is_nan() || v >= bad => Grade::DoNotUse,
            v if v >= look => Grade::LookAt,
            _ => Grade::Good,
        }
    }

    pub(crate) fn key(self) -> &'static str {
        match self {
            Grade::Good => "ana_grade_good",
            Grade::LookAt => "ana_grade_look",
            Grade::DoNotUse => "ana_grade_bad",
        }
    }

    pub(crate) fn sign(self) -> RowSign {
        match self {
            Grade::Good => RowSign::Good,
            Grade::LookAt => RowSign::Warning,
            Grade::DoNotUse => RowSign::Bad,
        }
    }
}

pub(super) fn fill(lang: Lang, key: &str, parts: &[&str]) -> String {
    let text = tr(lang, key).to_owned();
    parts.iter().fold(text, |t, p| t.replacen("{}", p, 1))
}

pub(super) fn percent(part: f64) -> String {
    let value = 100.0 * part;
    match value {
        v if v != 0.0 && v < 0.01 => "< 0.01 %".to_owned(),
        v if v < 1.0 => format!("{v:.2} %"),
        v => format!("{v:.1} %"),
    }
}

/// The grade of all of them: the worst one.
pub(crate) fn verdict(all: &[Finding]) -> Grade {
    all.iter().map(|f| f.grade).max().unwrap_or(Grade::Good)
}

/// Everything found of `study`, judged as `q`.
pub(crate) fn all(
    a: &Analysis,
    study: &Study,
    q: &Quality,
    spots: &[Spot],
    words: &Words,
) -> Vec<Finding> {
    let mut out = Vec::new();
    let Some(solution) = &study.solution else {
        return out;
    };
    if q.bodies.iter().any(|b| b.meshed.rough().is_some()) {
        out.push(Finding {
            grade: Grade::LookAt,
            text: tr(words.lang, "ana_find_rough").to_owned(),
            next: Some("ana_next_rough"),
        });
    }
    if let Some(v) = solution.as_static() {
        of_static(v, q, spots, words, &mut out);
        of_peaks(q.peaks.as_ref(), words, &mut out);
        connections(a, study, words, &mut out);
    } else if solution.as_frequency().is_some() {
        of_modes(study, q, words, &mut out);
    } else if let Some(v) = solution.as_heat() {
        heat_and_flow::of_heat(v, words, &mut out);
    } else if let Some(v) = solution.as_flow() {
        heat_and_flow::of_flow(v, words, &mut out);
    } else {
        out.push(Finding {
            grade: Grade::LookAt,
            text: tr(words.lang, "ana_find_no_estimate").to_owned(),
            next: Some("ana_next_finer"),
        });
        of_peaks(q.peaks.as_ref(), words, &mut out);
        connections(a, study, words, &mut out);
    }
    of_doubts(q, words, &mut out);
    out
}

/// What the mesh cannot follow. A flat layer in a sheet that followed all the
/// same, by the estimated error, is none.
fn of_doubts(q: &Quality, words: &Words, out: &mut Vec<Finding>) {
    let followed = !q.bodies.is_empty() && q.error() < ERROR[0];
    for d in &q.doubts {
        let (grade, next) = match d {
            Doubt::Sheet(..) if followed => continue,
            Doubt::Sheet(..) => (Grade::LookAt, "ana_next_thin"),
            Doubt::Struck(_, _, true) => (Grade::LookAt, "ana_next_thin_blow"),
            Doubt::Struck(_, _, false) => continue,
            Doubt::Stiff(..) => (Grade::LookAt, "ana_next_parabolic"),
            Doubt::Locks(_) => (Grade::DoNotUse, "ana_next_parabolic"),
            Doubt::NotJudged(..) => (Grade::LookAt, "ana_next_ply_strength"),
            Doubt::TooMany(_) => continue,
        };
        out.push(Finding {
            grade,
            text: d.text(words),
            next: Some(next),
        });
    }
}

/// Which of the highest stresses are false, the largest one away from these,
/// and what finer meshes said.
fn of_peaks(found: Option<&StressPeaks>, words: &Words, out: &mut Vec<Finding>) {
    let Some(found) = found else { return };
    let mut push = |bad: bool, text: String, next: &'static str| {
        out.push(Finding {
            grade: if bad { Grade::LookAt } else { Grade::Good },
            text,
            next: bad.then_some(next),
        });
    };
    let is_false = found.is_highest_false();
    if let Some(text) = peaks::said(found, words) {
        push(is_false, text, "ana_next_sharp");
    }
    if let Some(text) = peaks::away_said(found, words).filter(|_| is_false) {
        let settled = found.away().is_some_and(|v| v.settled);
        push(!settled, text, "ana_next_refine_there");
    }
    for p in &found.highest {
        let Some(trial) = &p.trial else { continue };
        let settled = matches!(trial.found, Tried::Settled { .. });
        let value = words.format.result(Q::Pressure, p.von_mises);
        let said = peaks::tried(trial.found, words);
        let next = match trial.found {
            Tried::Endless => "ana_next_sharp",
            _ => "ana_next_refine_there",
        };
        let text = fill(words.lang, "ana_find_tried", &[&value, &said]);
        push(!settled, text, next);
    }
}

fn of_static(v: &StaticValues, q: &Quality, spots: &[Spot], words: &Words, out: &mut Vec<Finding>) {
    let (lang, f) = (words.lang, words.format);
    let mut push = |grade, text, next: Option<&'static str>| {
        out.push(Finding {
            grade,
            text,
            next: next.filter(|_| grade != Grade::Good),
        });
    };
    if q.is_idle() {
        push(Grade::Good, tr(lang, "ana_find_idle").to_owned(), None);
        return;
    }
    let error = q.error();
    push(
        Grade::of(error, ERROR),
        fill(lang, "ana_find_error", &[&percent(error / 100.0)]),
        Some("ana_next_refine"),
    );
    if let Some((rest, part)) = unbalanced(v) {
        push(
            Grade::of(part, BALANCE),
            fill(
                lang,
                "ana_find_balance",
                &[&f.result(Q::Force, rest), &percent(part)],
            ),
            Some("ana_next_balance"),
        );
    }
    let field: f64 = q.bodies.iter().map(|b| b.judged.energy).sum();
    // The energy of the study is in J.
    if let Some(energy) = v.energy.map(|e| 1000.0 * e).filter(|e| *e > 0.0) {
        let part = (energy - field).abs() / energy;
        push(
            Grade::of(part, ENERGY),
            fill(lang, "ana_find_energy", &[&percent(part)]),
            Some("ana_next_balance"),
        );
    }
    let highest = q.bodies.iter().flat_map(|b| {
        let own = b.judged.stress.iter().zip(&b.judged.jump);
        own.map(|(s, j)| (*s, *j))
    });
    if let Some((stress, jump)) = highest.max_by(|a, b| a.0.total_cmp(&b.0)) {
        if stress > 0.0 {
            push(
                Grade::of(jump / stress, JUMP).min(Grade::LookAt),
                fill(
                    lang,
                    "ana_find_jump",
                    &[&f.result(Q::Pressure, jump), &percent(jump / stress)],
                ),
                Some("ana_next_refine_there"),
            );
        }
    }
    let causes = peaks::cause_of_highest(q.peaks.as_ref());
    let grade = match trend::of_stress(v) {
        Some(Behaviour::Settled) => Some(Grade::Good),
        Some(Behaviour::Unknown) | None => None,
        Some(_) => Some(Grade::LookAt),
    };
    if let (Some(grade), Some(text)) = (grade, trend::sentences(v, &causes, words).first()) {
        push(grade, text.clone(), Some("ana_next_refine"));
    }
    let shapes = spots.iter().filter(|s| s.why == Why::Shape).count();
    if shapes > 0 {
        push(
            Grade::LookAt,
            tr(lang, "ana_find_shape").to_owned(),
            Some("ana_next_refine_there"),
        );
    }
}

/// What the connections do that a user may not expect.
fn connections(a: &Analysis, study: &Study, words: &Words, out: &mut Vec<Finding>) {
    let joints = study.solution.iter().flat_map(|s| &s.joints);
    for j in joints {
        if let Some(d) = j.worst().filter(|d| !(d.used() <= 1.0)) {
            let name = a.connection(j.connection).map_or("", |c| &c.name);
            out.push(Finding {
                grade: Grade::LookAt,
                text: fill(
                    words.lang,
                    "ana_find_demand",
                    &[name, &d.what, &percent(d.used())],
                ),
                next: Some("ana_next_demand"),
            });
        }
        let (key, next) = match j.state {
            JointCondition::Holding => continue,
            JointCondition::Sliding => ("ana_find_sliding", "ana_next_sliding"),
            JointCondition::PartlyOpen => ("ana_find_partly_open", "ana_next_open"),
            JointCondition::Open => ("ana_find_open", "ana_next_open"),
        };
        let name = a.connection(j.connection).map_or("", |c| &c.name);
        let f = words.format;
        let mut text = fill(words.lang, key, &[name]);
        if j.pressure > 0.0 {
            let pressure = f.result(Q::Pressure, j.pressure);
            text += &fill(words.lang, "ana_find_pressure", &[&pressure]);
        }
        if j.gap > 0.0 {
            let gap = f.result(Q::Length, j.gap);
            text += &fill(words.lang, "ana_find_gap", &[&gap]);
        }
        out.push(Finding {
            grade: Grade::LookAt,
            text,
            next: Some(next),
        });
    }
}

fn of_modes(study: &Study, q: &Quality, words: &Words, out: &mut Vec<Finding>) {
    let lang = words.lang;
    let worst = |of: &dyn Fn(&super::ModeJudged) -> f64| {
        let all = q.modes.iter().enumerate().map(|(i, m)| (i, of(m)));
        all.max_by(|a, b| a.1.total_cmp(&b.1))
    };
    if let Some((i, high)) = worst(&|m| m.too_high()) {
        let grade = Grade::of(high, FREQUENCY);
        let mode = (i + 1).to_string();
        out.push(Finding {
            grade,
            text: fill(lang, "ana_find_frequency", &[&percent(high), &mode]),
            next: Some("ana_next_refine").filter(|_| grade != Grade::Good),
        });
    }
    if let Some((i, rest)) = worst(&|m| m.remainder.unwrap_or(0.0)) {
        let grade = Grade::of(rest, REMAINDER);
        let mode = (i + 1).to_string();
        out.push(Finding {
            grade,
            text: fill(lang, "ana_find_remainder", &[&percent(rest), &mode]),
            next: Some("ana_next_balance").filter(|_| grade != Grade::Good),
        });
    }
    let values = study.solution.as_ref().and_then(|s| s.as_frequency());
    let moved = values.map(|v| {
        let sum = |i: usize| v.modes.iter().map(|m| m.participation[i]).sum::<f64>();
        [0, 1, 2].map(sum)
    });
    // The modes of a free part move no mass as a whole.
    if let Some(moved) = moved.filter(|_| !study.restraints.is_empty()) {
        let shares = moved.map(|m| format!("{:.0} %", 100.0 * m));
        let short = moved.iter().any(|m| *m < MASS);
        out.push(Finding {
            grade: if short { Grade::LookAt } else { Grade::Good },
            text: fill(
                lang,
                "ana_find_mass",
                &shares.each_ref().map(String::as_str),
            ),
            next: short.then_some("ana_next_modes"),
        });
    }
}
