// SPDX-License-Identifier: AGPL-3.0-or-later
//! What speaks for and against a study of heat or of a flow, from the numbers
//! kept with its solution (docs/design/solution-quality.md, "Heat and flow").

use super::findings::{fill, percent, Finding, Grade, Limits};
use crate::analysis::{FlowGrade, FlowValues, HeatValues};
use crate::i18n::tr;
use crate::picture::Words;
use crate::units::Quantity as Q;

/// What is missing between the heat that goes in and out, as a part.
const BALANCE: Limits = [1e-4, 1e-2];
/// The estimated error of the flux, as a part of it.
const FLUX: Limits = [0.05, 0.15];
/// The part of the views of faces that see each other the numbers missed.
const VIEW: Limits = [0.02, 0.05];
/// The largest error of a step in time over the spread of the temperatures.
const STEP: Limits = [2e-3, 1e-2];

pub(super) fn of_heat(v: &HeatValues, words: &Words, out: &mut Vec<Finding>) {
    let (lang, q) = (words.lang, &v.quality);
    let mut push = |part: f64, limits, key: &str, shown: String, next| {
        let grade = Grade::of(part, limits);
        out.push(Finding {
            grade,
            text: fill(lang, key, &[&shown]),
            next: Some(next).filter(|_| grade != Grade::Good),
        });
    };
    let rest = q.balance_error;
    push(
        rest,
        BALANCE,
        "ana_find_heat_balance",
        percent(rest),
        "ana_next_heat",
    );
    let flux = q.flux_error;
    push(
        flux,
        FLUX,
        "ana_find_flux",
        percent(flux),
        "ana_next_refine",
    );
    if let Some(missed) = q.view_error {
        push(
            missed,
            VIEW,
            "ana_find_views",
            percent(missed),
            "ana_next_finer",
        );
    }
    if let Some(step) = q.step_error {
        let spread = v.highest - v.lowest;
        let part = if step == 0.0 { 0.0 } else { step / spread };
        let shown = words.format.result(Q::TemperatureDifference, step);
        push(part, STEP, "ana_find_step", shown, "ana_next_steps_finer");
    }
}

pub(super) fn of_flow(v: &FlowValues, words: &Words, out: &mut Vec<Finding>) {
    let (lang, q) = (words.lang, &v.quality);
    let grade = match q.grade {
        FlowGrade::Good => Grade::Good,
        FlowGrade::Usable => Grade::LookAt,
        FlowGrade::Doubtful => Grade::DoNotUse,
    };
    let rest = [q.mass, q.momentum, q.heat].map(percent);
    let [mass, momentum, heat] = [&rest[0], &rest[1], &rest[2]];
    out.push(Finding {
        grade,
        text: fill(lang, "ana_find_flow", &[mass, momentum, heat]),
        next: (grade != Grade::Good).then_some("ana_next_finer"),
    });
    let key = match q.settled {
        true => "ana_find_flow_settled",
        false => "ana_find_flow_ended",
    };
    out.push(Finding {
        grade: if q.settled {
            Grade::Good
        } else {
            grade.max(Grade::LookAt)
        },
        text: tr(lang, key).replacen("{}", &q.rounds.to_string(), 1),
        next: (!q.settled).then_some("ana_next_rounds"),
    });
}
