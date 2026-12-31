// SPDX-License-Identifier: AGPL-3.0-or-later
//! The rows of a study dialog that ask for finer meshes
//! (docs/design/analysis-options.md, "Refinement").

use crate::analysis::{Refinement, StudyForm, StudyKind, ANTENNA, RESONATOR, WAVE_PORTS};
use crate::command::{Field, FieldValue};

const REFINE: &str = "f_ana_refine";
/// The same of a field, whose error in percent nobody knows.
const STANDS: &str = "f_ana_refine_stands";
const CHANGE: &str = "f_ana_refine_change";
const TARGET: &str = "f_ana_refine_target";
const PASSES: &str = "f_ana_refine_passes";
const SETTLES: &str = "f_ana_refine_settles";
const BY_STRESS: &str = "f_ana_refine_by_stress";
const NODES: &str = "f_ana_refine_nodes";
const COARSER: &str = "f_ana_refine_coarser";

/// More nodes than any computer here solves.
const MOST_NODES: i64 = 100_000_000;

/// What is asked for when it is switched on: elements may grow where nothing
/// happens.
const FRESH: Refinement = Refinement {
    coarser: Some(3.0),
    ..Refinement::USUAL
};

/// The same for a field of `kind`. Frequencies follow the square of what is
/// wrong with the field, scattering parameters are measured against a whole
/// wave.
fn fresh_field(kind: StudyKind) -> Refinement {
    let of = |form: &StudyForm| kind.form().is_some_and(|f| f.of.id == form.id);
    let settles = if of(&RESONATOR) {
        0.2
    } else if of(&WAVE_PORTS) || of(&ANTENNA) {
        2.0
    } else {
        1.0
    };
    Refinement {
        settles: Some(settles),
        passes: 6,
        ..Refinement::USUAL
    }
}

/// Has `kind` stresses, so that they or the displacement can be watched?
fn has_stress(kind: StudyKind) -> bool {
    matches!(kind, StudyKind::Static | StudyKind::Nonlinear(_))
}

/// Adds the rows of a study of `kind` that asks for `refine`.
pub(super) fn push_rows(kind: StudyKind, refine: Option<Refinement>, out: &mut Vec<Field>) {
    let is_field = kind.form().is_some();
    if kind.about().refines {
        out.push(Field {
            key: if is_field { STANDS } else { REFINE },
            value: FieldValue::Bool(refine.is_some()),
        });
    }
    let Some(r) = refine else {
        return;
    };
    let number = |key, value| Field {
        key,
        value: FieldValue::Number(value),
    };
    match is_field {
        true => out.push(number(CHANGE, r.settles.unwrap_or(1.0))),
        false => out.push(number(TARGET, r.target)),
    }
    out.push(Field {
        key: PASSES,
        value: FieldValue::Integer {
            value: r.passes.into(),
            min: Refinement::PASSES[0].into(),
            max: Refinement::PASSES[1].into(),
        },
    });
    // 0: only the error counts.
    if !is_field {
        out.push(number(SETTLES, r.settles.unwrap_or(0.0)));
    }
    if r.settles.is_some() && has_stress(kind) {
        out.push(Field {
            key: BY_STRESS,
            value: FieldValue::Bool(r.by_stress),
        });
    }
    out.push(Field {
        key: NODES,
        value: FieldValue::Integer {
            value: r.most_nodes.and_then(|n| n.try_into().ok()).unwrap_or(0),
            min: 0,
            max: MOST_NODES,
        },
    });
    if !is_field {
        // 1: never larger than the mesh asks for.
        out.push(number(COARSER, r.coarser.unwrap_or(1.0)));
    }
}

/// Takes the value typed into row `key` of a study of `kind`; false: it is no
/// row of these.
pub(super) fn set(
    kind: StudyKind,
    refine: &mut Option<Refinement>,
    key: &str,
    value: &FieldValue,
) -> bool {
    match (key, value, refine) {
        (REFINE, FieldValue::Bool(on), r) => *r = on.then_some(FRESH),
        (STANDS, FieldValue::Bool(on), r) => *r = on.then(|| fresh_field(kind)),
        (CHANGE, FieldValue::Number(v), Some(r)) => {
            if *v > 0.0 && *v < 100.0 {
                r.settles = Some(*v);
            }
        }
        (TARGET, FieldValue::Number(v), Some(r)) => {
            if *v > 0.0 && *v < 100.0 {
                r.target = *v;
            }
        }
        (PASSES, FieldValue::Integer { value, .. }, Some(r)) => {
            let [least, most] = Refinement::PASSES;
            r.passes = (*value).clamp(least.into(), most.into()) as u32;
        }
        (SETTLES, FieldValue::Number(v), Some(r)) => {
            if *v < 100.0 {
                r.settles = Some(*v).filter(|v| *v > 0.0);
                r.by_stress &= r.settles.is_some();
            }
        }
        (BY_STRESS, FieldValue::Bool(on), Some(r)) => r.by_stress = *on,
        (NODES, FieldValue::Integer { value, .. }, Some(r)) => {
            let most = u64::try_from((*value).min(MOST_NODES)).unwrap_or(0);
            r.most_nodes = Some(most).filter(|n| *n > 0);
        }
        (COARSER, FieldValue::Number(v), Some(r)) => {
            if *v <= Refinement::COARSEST {
                r.coarser = Some(*v).filter(|v| *v > 1.0);
            }
        }
        _ => return false,
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analysis::Filled;

    #[test]
    fn what_is_typed_stays_usable() {
        let set = |own: &mut _, key, value: &_| set(StudyKind::Static, own, key, value);
        let mut own = None;
        assert!(!set(&mut own, TARGET, &FieldValue::Number(3.0)));
        assert!(set(&mut own, REFINE, &FieldValue::Bool(true)));
        assert_eq!(own, Some(FRESH));
        for (key, value) in [(SETTLES, 1.0), (COARSER, 2.0), (TARGET, 3.0)] {
            assert!(set(&mut own, key, &FieldValue::Number(value)));
        }
        // Out of range: the value before stays.
        assert!(set(&mut own, COARSER, &FieldValue::Number(50.0)));
        assert!(set(&mut own, TARGET, &FieldValue::Number(-1.0)));
        let r = own.unwrap();
        assert_eq!(
            (r.settles, r.coarser, r.target),
            (Some(1.0), Some(2.0), 3.0)
        );
        // Off again.
        assert!(set(&mut own, SETTLES, &FieldValue::Number(0.0)));
        assert!(set(&mut own, COARSER, &FieldValue::Number(1.0)));
        assert_eq!((own.unwrap().settles, own.unwrap().coarser), (None, None));
    }

    #[test]
    fn a_field_asks_for_a_change_only() {
        let kind = StudyKind::Form(Filled::usual(&RESONATOR));
        let mut own = None;
        assert!(set(kind, &mut own, STANDS, &FieldValue::Bool(true)));
        assert_eq!(own.unwrap().settles, Some(0.2));
        assert!(set(kind, &mut own, CHANGE, &FieldValue::Number(0.0)));
        assert!(set(kind, &mut own, CHANGE, &FieldValue::Number(0.5)));
        assert_eq!(own.unwrap().settles, Some(0.5));
        let mut out = Vec::new();
        push_rows(kind, own, &mut out);
        let keys: Vec<_> = out.iter().map(|f| f.key).collect();
        assert_eq!(keys, [STANDS, CHANGE, PASSES, NODES]);
    }

    #[test]
    fn only_kinds_with_stresses_choose_what_is_watched() {
        let refine = Some(Refinement {
            settles: Some(1.0),
            ..Refinement::USUAL
        });
        let has = |kind| {
            let mut out = Vec::new();
            push_rows(kind, refine, &mut out);
            out.iter().any(|f| f.key == BY_STRESS)
        };
        assert!(has(StudyKind::Static));
        assert!(!has(StudyKind::HeatSteady));
    }
}
