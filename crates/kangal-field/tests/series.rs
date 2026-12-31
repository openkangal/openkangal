// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tests of fields over steps: storage, steps and interpolation.

use kangal_field::{
    FieldInfo, FieldKind, FieldLocation, FieldSeries, Precision, SeriesError, Step, StepKind,
};

fn series(kind: StepKind, precision: Precision) -> FieldSeries {
    let info = FieldInfo {
        name: "displacement".into(),
        unit: "mm".into(),
        location: FieldLocation::Node,
        kind: FieldKind::Vector,
    };
    FieldSeries::new(info, kind, 2, precision)
}

const A: [f64; 6] = [0.1, 2.0, 3.0, 4.0, 5.0, 6.0];

#[test]
fn values_come_back_and_equal_steps_share_memory() {
    for (precision, tol, each) in [(Precision::Double, 0.0, 48), (Precision::Single, 1e-7, 24)] {
        let mut s = series(StepKind::Time, precision);
        s.push(Step::new(0.0, "start"), &[0.0; 6]).unwrap();
        s.push(Step::new(1.0, ""), &A).unwrap();
        s.push(Step::new(2.0, ""), &A).unwrap();
        assert_eq!((s.len(), s.items()), (3, 2));
        assert_eq!(s.values(0).as_ref(), &[0.0; 6]);
        for (got, want) in s.values(2).iter().zip(A) {
            assert!((got - want).abs() <= tol * want.abs());
        }
        assert_eq!(s.value(1, 1, 2), 6.0);
        assert_eq!(s.field(1).data.len(), 6);
        // The zero step is one item of three numbers.
        assert_eq!(s.value_bytes(), 24 + each);
    }
}

#[test]
fn values_beyond_single_precision_are_not_spoiled() {
    let mut s = series(StepKind::Case, Precision::Single);
    let mut wide = A;
    wide[0] = 1e200;
    wide[1] = 1e-200;
    s.push(Step::new(0.0, "wide"), &wide).unwrap();
    assert_eq!(s.values(0).as_ref(), &wide);
}

#[test]
fn between_two_steps_values_are_linear() {
    let mut s = series(StepKind::Time, Precision::Double);
    s.push(Step::new(1.0, ""), &[0.0; 6]).unwrap();
    s.push(Step::new(3.0, ""), &[4.0, 8.0, 0.0, 0.0, 0.0, 2.0])
        .unwrap();
    assert_eq!(s.at(1.5).unwrap(), [1.0, 2.0, 0.0, 0.0, 0.0, 0.5]);
    assert_eq!(s.at(1.0).unwrap(), [0.0; 6]);
    assert_eq!(s.at(3.0).unwrap()[0], 4.0);
    for value in [0.9, 3.1, f64::INFINITY] {
        assert_eq!(s.at(value), Err(SeriesError::OutOfRange { value }));
    }
}

#[test]
fn wrong_steps_are_refused() {
    let mut s = series(StepKind::LoadStep, Precision::Double);
    s.push(Step::new(1.0, ""), &A).unwrap();
    assert_eq!(
        s.push(Step::new(1.0, ""), &A),
        Err(SeriesError::NotRising {
            previous: 1.0,
            got: 1.0
        })
    );
    assert_eq!(
        s.push(Step::new(2.0, ""), &A[..3]),
        Err(SeriesError::WrongSize {
            expected: 6,
            got: 3
        })
    );
    let mut bad = A;
    bad[5] = f64::NAN;
    assert_eq!(
        s.push(Step::new(2.0, ""), &bad),
        Err(SeriesError::NotFinite { index: 5 })
    );
    assert_eq!(s.len(), 1);

    // Two modes may share a frequency; there is nothing between them.
    let mut s = series(StepKind::Mode, Precision::Double);
    s.push(Step::new(120.0, "bending y"), &A).unwrap();
    s.push(Step::new(120.0, "bending z"), &A).unwrap();
    assert_eq!(s.at(120.0), Err(SeriesError::NotOrdered));
}
