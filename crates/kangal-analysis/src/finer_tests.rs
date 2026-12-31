// SPDX-License-Identifier: AGPL-3.0-or-later
use super::*;
use kangal_field::{ElementBlock, ElementType, Mesh};

/// An estimate of one element with these errors.
fn estimate(error: f64, norm: f64) -> ErrorEstimate {
    let mesh = Mesh {
        nodes: vec![
            [0.0, 0.0, 0.0],
            [1.0, 0.0, 0.0],
            [0.0, 1.0, 0.0],
            [0.0, 0.0, 1.0],
        ],
        blocks: vec![ElementBlock {
            ty: ElementType::Tet4,
            conn: vec![0, 1, 2, 3],
        }],
        ..Mesh::default()
    };
    let flat = kangal_fe::error::Flux::new(&mesh, 1, vec![1.0]).unwrap();
    let mut out =
        kangal_fe::error::estimate(&mesh, &flat, &[], |_, q| q[0] * q[0], &|| false).unwrap();
    out.element_error = vec![error];
    (out.error, out.norm) = (error, norm);
    out
}

fn round(error: f64, change: Option<f64>) -> Round {
    Round {
        nodes: 10,
        elements: 5,
        error: Some(error),
        value: Some(1.0),
        change,
    }
}

#[test]
fn the_error_of_several_bodies_is_that_of_their_energy() {
    let judged = Judged {
        errors: Some(vec![estimate(3.0, 0.0), estimate(0.0, 4.0)]),
        followed: Vec::new(),
    };
    assert!((judged.percent().unwrap() - 60.0).abs() < 1e-12);
    assert_eq!(Judged::default().percent(), None);
}

#[test]
fn shapes_count_alike_and_moments_by_their_energy() {
    // One is a tenth wrong, the other not at all; the second is a hundred
    // times as large.
    let cases = || {
        let wrong = 0.1f64;
        vec![
            vec![estimate(wrong, (1.0 - wrong * wrong).sqrt())],
            vec![estimate(0.0, 100.0)],
        ]
    };
    let percent = |errors| {
        let judged = Judged {
            errors,
            followed: Vec::new(),
        };
        judged.percent().unwrap()
    };
    let alike = percent(together(cases(), true));
    assert!((alike - 10.0 / 2f64.sqrt()).abs() < 1e-9, "{alike}");
    let by_energy = percent(together(cases(), false));
    assert!((by_energy - 10.0 / 10_001f64.sqrt()).abs() < 1e-9);
    assert!(together(Vec::new(), true).is_none());
}

#[test]
fn it_goes_on_until_the_error_is_small_and_the_value_stands() {
    let refine = Refine {
        target: 5.0,
        passes: 3,
        settles: Some(1.0),
        ..Refine::default()
    };
    assert_eq!(go_on(&refine, &[round(20.0, None)]), Ok(5.0));
    // Small, but nothing is known of the value yet.
    assert_eq!(go_on(&refine, &[round(4.0, None)]), Ok(2.0));
    let moved = [round(9.0, None), round(4.0, Some(1.5))];
    assert_eq!(go_on(&refine, &moved), Ok(2.0));
    let stands = [round(9.0, None), round(4.0, Some(0.5))];
    assert_eq!(go_on(&refine, &stands), Err(Ending::Reached));
    let used_up = [round(9.0, None), round(8.0, None), round(7.0, None)];
    assert_eq!(go_on(&refine, &used_up), Err(Ending::Rounds));
    let wide = Refine {
        passes: 6,
        ..refine
    };
    assert_eq!(go_on(&wide, &used_up), Ok(5.0));
    let stuck = [round(9.0, None), round(7.0, None), round(6.9, None)];
    assert_eq!(go_on(&wide, &stuck), Err(Ending::Stuck));
    // Without a value to follow the error alone decides.
    assert_eq!(
        go_on(&Refine::default(), &[round(4.0, None)]),
        Err(Ending::Reached)
    );
}

#[test]
fn a_change_is_measured_against_what_it_belongs_to() {
    let of = |value, against| Followed {
        value,
        against,
        ..Followed::default()
    };
    assert_eq!(of(102.0, 40.0).change(&of(100.0, 40.0)), 5.0);
    assert_eq!(of(0.0, 0.0).change(&of(0.0, 0.0)), 0.0);
    assert_eq!(
        Followed::itself(-50.0).change(&Followed::itself(-49.0)),
        2.0
    );
    let judged = |followed: Vec<Followed>| Judged {
        errors: None,
        followed,
    };
    let two = judged(vec![of(1.0, 1.0), of(2.0, 1.0)]);
    assert_eq!(two.change(&judged(vec![of(1.0, 1.0)])), None);
    assert_eq!(judged(Vec::new()).change(&judged(Vec::new())), Some(0.0));
}

#[test]
fn a_wider_mesh_keeps_its_small_places() {
    let spec = MeshSpec::of_size(8.0);
    assert_eq!(wider(&spec, None, 100.0), spec);
    let wide = wider(&spec, Some(2.0), 100.0);
    assert_eq!(wide.size, 16.0);
    assert_eq!(limits_of(&wide).min_size, limits_of(&spec).min_size);
    // Five from corner to corner at least, but never smaller than asked for.
    assert_eq!(wider(&spec, Some(4.0), 100.0).size, 20.0);
    assert_eq!(wider(&spec, Some(4.0), 10.0).size, 8.0);
    assert_eq!(span(&[[0.0, 1.0, 0.0], [3.0, 1.0, 4.0]]), 5.0);
}

#[test]
fn few_of_many_are_spread_with_both_ends() {
    assert_eq!(spread(3, 5), [0, 1, 2]);
    assert_eq!(spread(11, 3), [0, 5, 10]);
    assert_eq!(spread(4, 1), [3]);
    assert!(spread(0, 4).is_empty());
}
