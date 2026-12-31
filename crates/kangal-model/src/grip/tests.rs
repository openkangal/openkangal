// SPDX-License-Identifier: AGPL-3.0-or-later
//! Values worked out by hand: an upright axis through (50, 30, 0) seen from
//! (200, -300, 150), and a circle of radius 40 at height 10.

use super::*;

const EYE: DVec3 = DVec3::new(200.0, -300.0, 150.0);
const FOOT: DVec3 = DVec3::new(50.0, 30.0, 0.0);

fn over(p: DVec3, pixel: f64) -> Pointer {
    Pointer {
        ray: Ray {
            origin: EYE,
            dir: (p - EYE).normalize(),
        },
        perspective: true,
        pixel,
        up: 0.0,
        fine: false,
    }
}

fn rounding() -> Rounding {
    Rounding {
        format: NumberFormat::default(),
        quantity: Quantity::Length,
        step: None,
    }
}

#[test]
fn a_line_is_read_beside_the_axis() {
    let ray = over(DVec3::new(55.0, 33.0, 26.0), 0.1).ray;
    let t = along(FOOT, DVec3::Z, &ray).unwrap();
    assert!((t - 26.257_561_745).abs() < 1e-9, "{t}");
}

#[test]
fn a_drag_goes_on_from_the_value_and_does_not_jump() {
    let grip = Grip::line("f_length", FOOT, DVec3::Z);
    let mut hold = Hold::start(grip, 20.0, &over(FOOT + DVec3::Z * 21.5, 0.1)).unwrap();
    let at = over(FOOT + DVec3::Z * 26.7, 0.1);
    let v = hold.follow(&at);
    assert!((v - 25.2).abs() < 1e-9, "{v}");
    // One millimetre is the step where a pixel is a tenth.
    assert_eq!(rounding().apply::<()>(&grip, v, &at, &[]), (25.0, None));
    // A face less than eight pixels away wins over the step.
    let faces = [24.6, 40.0].map(|value| Catch { value, what: () });
    assert_eq!(rounding().apply(&grip, v, &at, &faces), (24.6, Some(0)));
    // With Shift only the last figure shown is rounded.
    let fine = Pointer { fine: true, ..at };
    let (v, on) = rounding().apply(&grip, v, &fine, &faces);
    assert!((v - 25.2).abs() < 1e-9 && on.is_none());
}

#[test]
fn a_circle_counts_its_turns() {
    let centre = DVec3::Z * 10.0;
    let grip = Grip::circle("f_first_angle", centre, DVec3::Z, DVec3::X, 40.0);
    let place = |k: i32| grip.on_circle(f64::from(30 * k).to_radians());
    let mut hold = Hold::start(grip, 0.0, &over(place(0), 0.1)).unwrap();
    let mut v = 0.0;
    for k in 1..=14 {
        v = hold.follow(&over(place(k), 0.1));
    }
    assert!((v.to_degrees() - 420.0).abs() < 1e-6, "{}", v.to_degrees());
    // The row takes a full turn at most.
    assert_eq!(
        rounding()
            .apply::<()>(&grip, v, &over(place(0), 0.1), &[])
            .0,
        TAU
    );
}

#[test]
fn the_step_is_a_round_number_of_eight_pixels_at_least() {
    for (pixel, want) in [(0.02, 0.2), (0.1, 1.0), (0.3, 5.0), (1.0, 10.0)] {
        assert_eq!(step(pixel).unwrap().value(), want);
    }
    assert!(step(0.0).is_none());
    // As typed, and not 24.6 with a rest in the last place.
    assert_eq!(step(0.02).unwrap().nearest(24.63), 24.6);
}

#[test]
fn an_arrow_at_the_eye_goes_by_pixels() {
    let grip = Grip::line("f_length", FOOT, (EYE - FOOT).normalize());
    let press = over(FOOT, 0.5);
    let mut hold = Hold::start(grip, 20.0, &press).unwrap();
    let v = hold.follow(&Pointer { up: 12.0, ..press });
    assert!((v - 26.0).abs() < 1e-12, "{v}");
}

#[test]
fn a_circle_seen_edge_on_goes_along_its_tangent() {
    // Seen along -y; the circle lies in the plane z = 0.
    let look = |x: f64| Pointer {
        ray: Ray {
            origin: DVec3::new(x, -500.0, 0.0),
            dir: DVec3::Y,
        },
        perspective: false,
        pixel: 0.1,
        up: 0.0,
        fine: false,
    };
    // At 270 degrees the head stands at (0, -40, 0) and moves along +x.
    let from = 1.5 * PI;
    let grip = Grip::circle("f_first_angle", DVec3::ZERO, DVec3::Z, DVec3::X, 40.0);
    let mut hold = Hold::start(grip, from, &look(0.0)).unwrap();
    let v = hold.follow(&look(4.0));
    assert!((v - (from + 0.1)).abs() < 1e-9, "{v}");
}

#[test]
fn a_point_of_space_gives_the_nearest_turn() {
    let grip = Grip::circle("f_first_angle", DVec3::ZERO, DVec3::Z, DVec3::X, 1.0);
    let v = grip.value_at(DVec3::new(0.0, -3.0, 5.0), PI).unwrap();
    assert!((v - 1.5 * PI).abs() < 1e-12, "{v}");
    let line = Grip::line("f_length", FOOT, DVec3::Z).per(2.0);
    assert_eq!(
        line.value_at(FOOT + DVec3::new(3.0, 1.0, 7.0), 0.0),
        Some(14.0)
    );
}
