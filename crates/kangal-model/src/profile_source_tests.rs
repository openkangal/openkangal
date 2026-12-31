// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tests of the profile sources that need no command.

use super::*;

fn line(a: [f64; 2], b: [f64; 2]) -> SketchEntity {
    SketchEntity::Line {
        a: a.into(),
        b: b.into(),
    }
}

/// A flange plate with a bore and a boss outline beside it: one picked line
/// brings its whole outline, not the circle inside it.
#[test]
fn a_picked_element_stands_for_its_outline() {
    let mut sk = Sketch::new(Support::Plane(FeatureId(1)));
    let curves = [
        line([0.0, 0.0], [40.0, 0.0]),
        line([40.0, 0.0], [40.0, 25.0]),
        line([40.0, 25.0], [0.0, 0.0]),
        SketchEntity::Circle {
            center: DVec2::new(30.0, 8.0),
            radius: 4.0,
        },
        line([60.0, 0.0], [80.0, 0.0]),
    ];
    for (curve, id) in curves.into_iter().zip(1..) {
        sk.elements.push(Element {
            id: ElementId(id),
            curve,
            role: ElementRole::Standard,
            infinite: false,
        });
    }
    let ids = |s: &Sketch| s.elements.iter().map(|e| e.id.0).collect::<Vec<_>>();
    assert_eq!(ids(&outlines(&sk, &[ElementId(2)]).unwrap()), [1, 2, 3]);
    let both = outlines(&sk, &[ElementId(1), ElementId(4), ElementId(99)]).unwrap();
    assert_eq!(ids(&both), [1, 2, 3, 4]);
    assert_eq!(
        outlines(&sk, &[ElementId(99)]).unwrap_err().key,
        "err_profile_elements_lost"
    );
}

#[test]
fn the_plane_of_a_curve_does_not_depend_on_its_sense() {
    let mut p: Vec<DVec3> = vec![
        DVec3::new(0.0, 0.0, 3.0),
        DVec3::new(20.0, 0.0, 3.0),
        DVec3::new(20.0, 9.0, 3.0),
        DVec3::new(0.0, 9.0, 3.0),
    ];
    let up = plane_through(&p).unwrap().normal();
    p.reverse();
    assert!(up.dot(plane_through(&p).unwrap().normal()) > 0.999);
    assert!(up.z > 0.999);
    p.push(DVec3::new(5.0, 5.0, 4.0));
    assert!(plane_through(&p).is_none());
    assert!(plane_through(&p[..2]).is_none());
}
