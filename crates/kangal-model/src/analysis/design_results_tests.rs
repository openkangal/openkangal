// SPDX-License-Identifier: AGPL-3.0-or-later
//! The results of designs: their limits, their order and formulas.

use super::*;
use crate::analysis::{DesignTable, Formula, ResultFormula};

fn number(study: ItemId, id: &str) -> DesignResult {
    DesignResult::Number(StudyNumber {
        study,
        id: id.into(),
        place: 0,
    })
}

/// Designs of a static case with a mass and a stress each.
fn with(rows: &[(f64, f64)]) -> (Analysis, ParameterStudy) {
    let a = Analysis::with_static_case();
    let study = a.studies[0].id;
    let row = |(mass, stress): &(f64, f64)| DesignRow {
        values: Vec::new(),
        outcome: DesignOutcome::Solved {
            mass: Some(*mass),
            cases: Vec::new(),
            numbers: vec![StudyNumbers {
                study,
                numbers: BTreeMap::from([("max_von_mises".to_owned(), vec![*stress])]),
            }],
        },
        finer: None,
        mesh_kept: None,
        meshed_anew: None,
    };
    let study = ParameterStudy {
        outcome: Some(DesignTable {
            rows: rows.iter().map(row).collect(),
            ..DesignTable::default()
        }),
        ..ParameterStudy::default()
    };
    (a, study)
}

#[test]
fn the_lightest_design_within_the_limit_is_the_best() {
    let (a, mut p) = with(&[(1.0, 300.0), (2.0, 180.0), (3.0, 90.0)]);
    assert_eq!(
        a.places(&p),
        [None, None, None],
        "nothing says what is better"
    );
    p.order.push(Wish {
        result: DesignResult::Mass,
        largest: false,
        weight: 1.0,
    });
    assert_eq!(a.places(&p), [Some(1), Some(2), Some(3)]);
    let stress = number(a.studies[0].id, "max_von_mises");
    p.set_limit(Goal {
        result: stress.clone(),
        limit: 200.0,
        side: Some(LimitSide::AtMost),
    });
    assert_eq!(a.places(&p), [None, Some(1), Some(2)]);
    let rows = &p.outcome.as_ref().unwrap().rows;
    let broken = a.broken(&p, &rows[0]);
    assert_eq!(broken[0].value, Some(300.0));
    assert!(a.broken(&p, &rows[1]).is_empty());
    // The stress counts ten times as much: now the strongest is the best.
    p.order.push(Wish {
        result: stress,
        largest: false,
        weight: 10.0,
    });
    assert_eq!(a.places(&p), [None, Some(2), Some(1)]);
}

#[test]
fn a_limit_on_what_a_design_does_not_give_is_not_kept() {
    let (a, mut p) = with(&[(1.0, 300.0)]);
    p.set_limit(Goal {
        result: DesignResult::Frequency,
        limit: 50.0,
        side: None,
    });
    let rows = &p.outcome.as_ref().unwrap().rows;
    assert_eq!(a.broken(&p, &rows[0])[0].value, None);
}

#[test]
fn limits_are_one_for_each_result() {
    let (_, mut p) = with(&[]);
    let goal = |result, limit| Goal {
        result,
        limit,
        side: None,
    };
    p.set_limit(goal(DesignResult::Mass, 1.0));
    p.set_limit(goal(DesignResult::Safety, 1.5));
    p.set_limit(goal(DesignResult::Mass, 2.0));
    assert_eq!(p.all_limits().count(), 2);
    assert_eq!(p.limit_of(&DesignResult::Mass).unwrap().limit, 2.0);
    p.drop_limit(&DesignResult::Mass);
    assert_eq!(p.goal.as_ref().unwrap().result, DesignResult::Safety);
    p.drop_limit(&DesignResult::Safety);
    assert_eq!(p.all_limits().count(), 0);
}

#[test]
fn a_formula_over_results_has_its_unit() {
    let (a, mut p) = with(&[(2.0, 100.0)]);
    let stress = number(a.studies[0].id, "max_von_mises");
    let find = |name: &str| (name == "stress").then(|| Reads::Result(stress.clone()));
    p.formulas.push(ResultFormula {
        id: 1,
        name: "Force".into(),
        formula: Formula::read("stress * 10 mm * 2 mm", &find).unwrap(),
    });
    let force = DesignResult::Formula(1);
    let row = &p.outcome.as_ref().unwrap().rows[0];
    let v = a.result_of(&p, row, &force).unwrap();
    assert!((v - 2000.0).abs() < 1e-6, "{v}");
    assert_eq!(a.measures(&p, &force), Quantity::Force);
}

#[test]
fn a_long_list_keeps_its_ends() {
    let mut a = Analysis::with_static_case();
    a.studies[0].kind = StudyKind::Frequency { modes: 6 };
    let offered = a.studies[0].kind.numbers_of_design();
    assert!(offered.iter().any(|o| o.id == "frequencies.least"));
    assert!(offered.iter().any(|o| o.id == StudyNumber::MASS));
    // Not solved: nothing is known.
    assert!(StudyNumbers::of(&a.studies[0], &[]).numbers.is_empty());
    let beside = [(StudyNumber::MASS, Some(2.0)), (StudyNumber::SAFETY, None)];
    let own = StudyNumbers::of(&a.studies[0], &beside);
    assert_eq!(own.numbers.len(), 1);
}
