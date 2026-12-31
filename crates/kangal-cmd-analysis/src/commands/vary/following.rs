// SPDX-License-Identifier: AGPL-3.0-or-later
//! The rows of a parameter study that say whether the designs get one mesh that follows
//! their shape (docs/design/mesh-follow.md).

use crate::analysis::{Analysis, ParameterStudy};
use crate::command::{Field, FieldValue};

const FOLLOW: &str = "f_ana_vary_follow";
const KEPT: &str = "f_ana_vary_follow_kept";
/// Percent.
const KEPT_LIMITS: [i64; 2] = [10, 100];

/// Do the designs differ in shape, and is a case computed on a mesh?
fn matters(a: &Analysis, study: &ParameterStudy) -> bool {
    let cases = a.with_inputs(&a.cases_of(study));
    let mut cases = cases.iter().filter_map(|id| a.study(*id));
    study.varied.iter().any(|v| !v.document.is_empty()) && cases.any(|s| s.needs_mesh())
}

pub(super) fn push_rows(a: &Analysis, study: &ParameterStudy, out: &mut Vec<Field>) {
    if !matters(a, study) {
        return;
    }
    let mut push = |key, value| out.push(Field { key, value });
    push(FOLLOW, FieldValue::Bool(study.follow.is_some()));
    if let Some(least) = study.follow {
        let [min, max] = KEPT_LIMITS;
        let value = (100.0 * least).round() as i64;
        push(KEPT, FieldValue::Integer { value, min, max });
    }
}

/// False when `key` is no row of these.
pub(super) fn set(study: &mut ParameterStudy, key: &str, value: &FieldValue) -> bool {
    match (key, value) {
        (FOLLOW, FieldValue::Bool(on)) => {
            study.follow = on.then_some(study.follow.unwrap_or(ParameterStudy::KEPT));
        }
        (KEPT, FieldValue::Integer { value, .. }) if study.follow.is_some() => {
            let [min, max] = KEPT_LIMITS;
            study.follow = Some((*value).clamp(min, max) as f64 / 100.0);
        }
        _ => return false,
    }
    true
}
