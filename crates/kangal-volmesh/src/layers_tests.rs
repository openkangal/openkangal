// SPDX-License-Identifier: AGPL-3.0-or-later
use super::*;

#[test]
fn the_levels_end_at_the_whole_thickness() {
    let l = Layers {
        faces: vec![0],
        first: 0.5,
        growth: 2.0,
        count: 3,
    };
    assert_eq!(l.thickness(), 3.5);
    let levels = l.levels();
    assert_eq!(levels, [0.0, 0.5 / 3.5, 1.5 / 3.5, 1.0]);
}

#[test]
fn a_column_leaves_every_layered_face_and_stays_on_the_others() {
    // On a face, at a square corner between two layered ones, and beside a
    // face that leans by 45 degrees.
    let d = direction(&[(DVec3::Z, -1.0)]).unwrap();
    assert!((d + DVec3::Z).length() < 1e-12);
    let d = direction(&[(DVec3::Z, -1.0), (DVec3::X, -1.0)]).unwrap();
    assert!((d + DVec3::Z + DVec3::X).length() < 1e-12);
    let lean = DVec3::new(1.0, 0.0, 1.0).normalize();
    let d = direction(&[(DVec3::Z, -1.0), (lean, 0.0)]).unwrap();
    assert!((d.z + 1.0).abs() < 1e-12 && d.dot(lean).abs() < 1e-12);
    // The other face goes on smoothly: no room.
    let nearly = DVec3::new(0.1, 0.0, 1.0).normalize();
    assert_eq!(direction(&[(DVec3::Z, -1.0), (nearly, 0.0)]), None);
}

#[test]
fn what_cannot_be_layers_is_refused() {
    let good = Layers {
        faces: vec![1],
        first: 0.5,
        growth: 1.2,
        count: 3,
    };
    assert!(good.check(2).is_ok());
    let bad = [
        Layers {
            faces: vec![2],
            ..good.clone()
        },
        Layers {
            first: 0.0,
            ..good.clone()
        },
        Layers {
            growth: 0.9,
            ..good.clone()
        },
        Layers {
            count: 0,
            ..good.clone()
        },
        Layers { count: 31, ..good },
    ];
    for l in bad {
        assert!(matches!(l.check(2), Err(MeshError::BadInput(_))), "{l:?}");
    }
}
