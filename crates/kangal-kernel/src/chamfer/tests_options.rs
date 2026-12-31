// SPDX-License-Identifier: AGPL-3.0-or-later
//! Chamfers sized by their width or height, and chamfers that stop on the
//! way (docs/design/fillet-options.md §9).

use super::tests::*;
use super::*;
use crate::fillet::{FilletLimit, LimitAt};
use crate::measure::solid_properties;

fn mode(mode: ChamferMode) -> ChamferSpec {
    ChamferSpec {
        mode,
        ..ChamferSpec::symmetric(1.0)
    }
}

/// A limit in the plane `x = at`, the chamfer on the side of greater `x`.
fn from_x(at: f64) -> FilletLimit {
    FilletLimit {
        at: LimitAt::Plane(Plane {
            origin: DVec3::new(at, 0.0, 0.0),
            x: DVec3::Y,
            y: DVec3::Z,
        }),
        flip: false,
    }
}

#[test]
fn the_chord_and_the_height_of_a_chamfer() {
    let s = bx([0.0; 3], [10.0, 8.0, 6.0]);
    let e = edge(&s, [0.0, 0.0, 6.0], [10.0, 0.0, 6.0]);
    let angle = 30f64.to_radians();
    let by_chord = mode(ChamferMode::ChordAngle { chord: 3.0, angle });
    let r = chamfer(&s, &[e], &by_chord).unwrap();
    let area = 0.5 * 9.0 * angle.sin() * angle.cos();
    close(valid(&r), 480.0 - area * 10.0, 1e-9);
    let by_height = mode(ChamferMode::HeightAngle { height: 1.0, angle });
    let r = chamfer(&s, &[e], &by_height).unwrap();
    // The chord under a height of 1 is cot + tan long.
    let area = 0.5 * (1.0 / angle.tan() + angle.tan());
    close(valid(&r), 480.0 - area * 10.0, 1e-9);
}

#[test]
fn a_chamfer_stops_at_its_limits() {
    let s = bx([0.0; 3], [10.0, 8.0, 6.0]);
    let e = edge(&s, [0.0, 0.0, 6.0], [10.0, 0.0, 6.0]);
    let one = ChamferSpec::symmetric(2.0).with_limits(vec![from_x(4.0)]);
    let r = chamfer(&s, &[e], &one).unwrap();
    close(valid(&r), 480.0 - 2.0 * 6.0, 1e-9);
    assert_eq!(count(&r, |f| matches!(f, ChamferFace::Stop { .. })), 1);
    assert!(r.solid.faces.iter().all(|f| f.plane().is_some()));
    let mut far = from_x(7.0);
    far.flip = true;
    let two = ChamferSpec::lengths(2.0, 1.0).with_limits(vec![from_x(4.0), far]);
    let r = chamfer(&s, &[e], &two).unwrap();
    close(valid(&r), 480.0 - 1.0 * 3.0, 1e-9);
    assert_eq!(count(&r, |f| matches!(f, ChamferFace::Stop { .. })), 2);
}

#[test]
fn a_rim_is_chamfered_between_two_points() {
    let s = cyl([0.0; 3], 5.0, 8.0);
    let rim = circle(&s, [0.0, 0.0, 8.0], 5.0);
    let at = |x: f64, y: f64| FilletLimit {
        at: LimitAt::Point(DVec3::new(x, y, 8.0)),
        flip: false,
    };
    let spec = ChamferSpec::symmetric(1.0).with_limits(vec![at(5.0, 0.0), at(-5.0, 0.0)]);
    let r = chamfer(&s, &[rim], &spec).unwrap();
    valid(&r);
    // Half a turn of a triangle of area 1/2 whose middle is at 5 - 1/3.
    let off = PI * 0.5 * (5.0 - 1.0 / 3.0);
    let volume = solid_properties(&r.solid).unwrap().volume;
    close(volume, PI * 200.0 - off, 1e-7);
    let mut faces = r.solid.faces.iter();
    assert!(faces.any(|f| matches!(f.surface, Surface::Cone(_))));
}
