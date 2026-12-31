// SPDX-License-Identifier: AGPL-3.0-or-later
//! The rows of a parameter study that say which designs its values make:
//! every one with every other, row by row, or a plan (docs/design/
//! parameter-study.md, "Plans").

use crate::analysis::{DesignOutcome, DesignPlan, Designs, NoDesigns, ParameterStudy, PlanKind};
use crate::command::{Field, FieldValue};
use crate::i18n::{tr, Lang};
use kangal_optimize::plans::PlanError;

const DESIGNS: &str = "f_ana_vary_designs";
/// Those without a plan, then the plans in the order of `PlanKind::ALL`.
const DESIGNS_AS: &[&str] = &[
    "ana_vary_every",
    "ana_vary_together",
    "ana_plan_star",
    "ana_plan_corners",
    "ana_plan_part_corners",
    "ana_plan_corners_star",
    "ana_plan_edge_middles",
    "ana_plan_even",
];
/// How many of them have no plan.
const PLAIN: usize = 2;
const RUNS: &str = "f_ana_plan_runs";
const MIDDLE: &str = "f_ana_plan_middle";
const SEED: &str = "f_ana_plan_seed";
pub(super) const TOLD: &str = "f_ana_plan_told";
const MOST_SEEDS: i64 = 9999;

pub(super) fn push_rows(study: &ParameterStudy, out: &mut Vec<Field>) {
    let mut push = |key, value| out.push(Field { key, value });
    let selected = match &study.plan {
        Some(plan) => {
            let mut all = PlanKind::ALL.iter();
            PLAIN + all.position(|k| *k == plan.kind).unwrap_or(0)
        }
        None => usize::from(study.designs == Designs::Together),
    };
    let options = DESIGNS_AS;
    push(DESIGNS, FieldValue::Choice { options, selected });
    let Some(plan) = &study.plan else { return };
    let integer = |value: u32, min: i64, max: i64| FieldValue::Integer {
        value: value.into(),
        min,
        max,
    };
    if plan.kind.asks_runs() {
        push(
            RUNS,
            integer(plan.runs, 2, ParameterStudy::MOST_DESIGNS as i64),
        );
    }
    if plan.kind.asks_middle() {
        push(MIDDLE, FieldValue::Bool(plan.middle));
    }
    if plan.kind == PlanKind::Even {
        push(SEED, integer(plan.seed, 0, MOST_SEEDS));
    }
    push(TOLD, FieldValue::Text);
}

/// False when `key` is no row of these.
pub(super) fn set(study: &mut ParameterStudy, key: &str, value: &FieldValue) -> bool {
    if let (DESIGNS, FieldValue::Choice { selected, .. }) = (key, value) {
        let kind = selected
            .checked_sub(PLAIN)
            .and_then(|n| PlanKind::ALL.get(n));
        study.plan = kind.map(|kind| DesignPlan::proposed(*kind, study.varied.len()));
        if kind.is_none() {
            study.designs = match selected {
                1 => Designs::Together,
                _ => Designs::Every,
            };
        }
        return true;
    }
    let Some(plan) = &mut study.plan else {
        return false;
    };
    match (key, value) {
        (RUNS, FieldValue::Integer { value, .. }) => {
            plan.runs = (*value).clamp(2, ParameterStudy::MOST_DESIGNS as i64) as u32;
        }
        (MIDDLE, FieldValue::Bool(on)) => plan.middle = *on,
        (SEED, FieldValue::Integer { value, .. }) => {
            plan.seed = (*value).clamp(0, MOST_SEEDS) as u32;
        }
        _ => return false,
    }
    true
}

/// What the plan can tell and what it leaves open; `wanted`: how many designs
/// are left of its runs.
pub(super) fn told(study: &ParameterStudy, wanted: usize, lang: Lang) -> String {
    let (Some(plan), Some(Ok(laid))) = (&study.plan, study.laid()) else {
        return String::new();
    };
    let key = match (plan.kind, laid.resolution) {
        (_, Some(3)) => "ana_plan_mixes_pairs",
        (_, Some(4)) => "ana_plan_mixes_among_pairs",
        (_, Some(_)) => "ana_plan_mixes_little",
        (PlanKind::Star, _) => "ana_plan_star_told",
        (PlanKind::Corners | PlanKind::PartCorners, _) => "ana_plan_corners_told",
        (PlanKind::CornersStar | PlanKind::EdgeMiddles, _) => "ana_plan_square_told",
        (PlanKind::Even, _) => "ana_plan_even_told",
    };
    let mut out = tr(lang, key).to_owned();
    let fell = laid.runs.len().saturating_sub(wanted);
    let mut add = |key: &str, count: usize| {
        if count > 0 {
            out += ". ";
            out += &tr(lang, key).replacen("{}", &count.to_string(), 1);
        }
    };
    add("ana_plan_fell_together", fell);
    // Limits between the inputs show in designs that cannot be made.
    let rows = study.outcome.iter().flat_map(|t| &t.rows);
    let failed = rows.filter(|r| matches!(r.outcome, DesignOutcome::Failed(_)));
    add("ana_plan_fell_out", failed.count());
    out
}

/// Why there are no designs, in words.
pub(super) fn why_none(why: &NoDesigns, lang: Lang) -> String {
    let key = match why {
        NoDesigns::Formula(e) => return e.text(lang),
        NoDesigns::Plan(e) => plan_refused(*e),
    };
    tr(lang, key).to_owned()
}

/// The text key of why a plan cannot be.
pub(super) fn plan_refused(why: PlanError) -> &'static str {
    match why {
        PlanError::NoInput => "err_ana_vary_none",
        PlanError::TooMany => "err_ana_vary_many",
        PlanError::EdgesFor => "err_ana_plan_edges",
        PlanError::NoRuns => "err_ana_plan_no_runs",
    }
}
