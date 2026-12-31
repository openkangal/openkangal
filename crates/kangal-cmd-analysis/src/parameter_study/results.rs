// SPDX-License-Identifier: AGPL-3.0-or-later
//! The results a parameter study can hold its designs against, by name
//! (docs/design/parameter-study.md, "Results"): the usual ones of all cases
//! together, every number of every case and those worked out by formulas.

use super::inputs::{named, read_as, short_name};
use super::Setting;
use crate::analysis::{
    Broken, DesignOutcome, DesignResult, DesignRow, ParameterStudy, Reads, StudyNumber,
    VariedValues,
};
use crate::i18n::tr;
use crate::units::Quantity as Q;

/// A result with its name and what it measures.
#[derive(Clone)]
pub(crate) struct Offered {
    pub(crate) result: DesignResult,
    pub(crate) name: String,
    pub(crate) quantity: Q,
}

/// The text key of a result that is of all cases together.
pub(crate) fn usual_key(result: &DesignResult) -> &'static str {
    match result {
        DesignResult::VonMises => "ana_rep_stress",
        DesignResult::Displacement => "ana_rep_displacement",
        DesignResult::Safety => "ana_safety",
        DesignResult::Frequency => "ana_first_frequency",
        DesignResult::LoadFactor => "ana_load_factor",
        DesignResult::Mass => "ana_mass",
        DesignResult::Number(_) | DesignResult::Formula(_) => "",
    }
}

/// `Static.1: Strain energy`; the numbers of a list count from 1.
pub(crate) fn name_of(setting: &Setting, study: &ParameterStudy, result: &DesignResult) -> String {
    let lang = setting.lang;
    match result {
        DesignResult::Number(n) => {
            let Some(own) = setting.analysis.study(n.study) else {
                return n.id.clone();
            };
            let all = own.kind.numbers_of_design();
            let Some(o) = all.iter().find(|o| o.id == n.id) else {
                return format!("{}: {}", own.name, n.id);
            };
            let gives = own.kind.about().gives.numbers;
            let several = gives.iter().any(|g| g.id == n.id && g.several);
            let mut name = format!("{}: {}", own.name, tr(lang, o.name));
            if !o.of_list.is_empty() {
                name = format!("{name}, {}", tr(lang, o.of_list));
            } else if several {
                name = format!("{name} {}", n.place + 1);
            }
            name
        }
        DesignResult::Formula(id) => {
            let own = study.formulas.iter().find(|f| f.id == *id);
            own.map_or_else(String::new, |f| f.name.clone())
        }
        usual => tr(lang, usual_key(usual)).to_owned(),
    }
}

/// Is `result` one the user has said something about?
fn is_asked(study: &ParameterStudy, result: &DesignResult) -> bool {
    study.limit_of(result).is_some() || study.order.iter().any(|w| w.result == *result)
}

/// Every result there can be. Once designs are computed, those they do not
/// give are left out, unless a limit is set for them.
pub(crate) fn offered(setting: &Setting, study: &ParameterStudy) -> Vec<Offered> {
    let a = setting.analysis;
    let rows = study.outcome.as_ref().map_or(&[][..], |t| &t.rows);
    let solved = |r: &&DesignRow| matches!(r.outcome, DesignOutcome::Solved { .. });
    let rows: Vec<&DesignRow> = rows.iter().filter(solved).collect();
    let is_given = |r: &DesignResult| rows.iter().any(|row| row.worst(r).is_some());
    let stays = |r: &DesignResult| rows.is_empty() || is_given(r) || is_asked(study, r);
    let mut all: Vec<DesignResult> = DesignResult::ALL.into_iter().filter(stays).collect();
    let cases = a.cases_of(study);
    let usual = all.clone();
    // Of a single case these are the ones above once more.
    let is_twin = |id: &str| {
        let twin = match id {
            "max_von_mises" => DesignResult::VonMises,
            "max_displacement" => DesignResult::Displacement,
            StudyNumber::SAFETY => DesignResult::Safety,
            StudyNumber::MASS => DesignResult::Mass,
            _ => return false,
        };
        cases.len() == 1 && !rows.is_empty() && usual.contains(&twin) && is_given(&twin)
    };
    for case in cases.iter().filter_map(|id| a.study(*id)) {
        for o in case.kind.numbers_of_design() {
            let place = |place: usize| {
                DesignResult::Number(StudyNumber {
                    study: case.id,
                    id: o.id.clone(),
                    place: place as u32,
                })
            };
            let long = |r: &&DesignRow| (0..).take_while(|p| r.worst(&place(*p)).is_some()).count();
            let longest = rows.iter().map(long).max().unwrap_or(0).max(1);
            let own = (0..longest).map(place);
            all.extend(own.filter(|r| stays(r) && (!is_twin(&o.id) || is_asked(study, r))));
        }
    }
    all.extend(study.formulas.iter().map(|f| DesignResult::Formula(f.id)));
    let with_name = |result: DesignResult| Offered {
        name: name_of(setting, study, &result),
        quantity: a.measures(study, &result),
        result,
    };
    all.into_iter().map(with_name).collect()
}

/// What `name` stands for in a formula over the results: an input, or one of
/// `offered`, whatever the case of its letters. No formula reads another.
pub(crate) fn reads(study: &ParameterStudy, offered: &[Offered], name: &str) -> Option<Reads> {
    if let Some(own) = input_read(study, name) {
        return Some(own);
    }
    let name = name.trim().to_lowercase();
    let is_plain = |o: &&Offered| !matches!(o.result, DesignResult::Formula(_));
    let mut all = offered.iter().filter(is_plain);
    let own = all.find(|o| o.name.to_lowercase() == name)?;
    Some(Reads::Result(own.result.clone()))
}

/// The input a formula reads by `name`.
pub(crate) fn input_read(study: &ParameterStudy, name: &str) -> Option<Reads> {
    let (_, v) = named(study, name)?;
    let is_number = !matches!(
        v.values,
        VariedValues::Materials(_) | VariedValues::Formula(_)
    );
    is_number.then(|| read_as(v))
}

/// What a formula reads as it is written in it.
pub(crate) fn read_name(setting: &Setting, study: &ParameterStudy, r: &Reads) -> String {
    match r {
        Reads::Result(result) => name_of(setting, study, result),
        own => {
            let mut all = study.varied.iter();
            let v = all.find(|v| read_as(v) == *own);
            v.map_or_else(|| "?".to_owned(), short_name)
        }
    }
}

/// `Safety factor 1.2, at least 1.5 (20 % off)`.
pub(crate) fn broken_text(setting: &Setting, study: &ParameterStudy, b: &Broken) -> String {
    let (lang, f) = (setting.lang, setting.format);
    let q = setting.analysis.measures(study, &b.goal.result);
    let name = name_of(setting, study, &b.goal.result);
    let Some(v) = b.value else {
        return format!("{name}: {}", tr(lang, "ana_vary_no_such_result"));
    };
    let side = match b.goal.is_least() {
        true => "ana_vary_at_least",
        false => "ana_vary_at_most",
    };
    let limit = f.result(q, b.goal.limit);
    let mut out = format!("{name} {}, {} {limit}", f.result(q, v), tr(lang, side));
    if b.goal.limit != 0.0 {
        let off = 100.0 * (v - b.goal.limit).abs() / b.goal.limit.abs();
        out += &format!(" ({} %)", crate::command::number_text(off, 1));
    }
    out
}

/// Why `row` is refused, in words; empty: it is not.
pub(crate) fn refused(setting: &Setting, study: &ParameterStudy, row: &DesignRow) -> String {
    if let DesignOutcome::Failed(why) = &row.outcome {
        return why.clone();
    }
    let all = setting.analysis.broken(study, row);
    let texts: Vec<String> = all.iter().map(|b| broken_text(setting, study, b)).collect();
    texts.join("; ")
}
