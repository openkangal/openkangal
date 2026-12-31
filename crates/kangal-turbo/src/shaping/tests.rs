// SPDX-License-Identifier: AGPL-3.0-or-later
//! Shaping by hand against values known beforehand.

use super::*;
use crate::spec::{build, draft, WheelKind};

fn near(a: f64, b: f64, tol: f64) {
    assert!((a - b).abs() < tol, "{a} {b}");
}

/// A point dragged is a point of the curve; the ends do not move.
#[test]
fn curves_go_through_the_points_put() {
    for kind in [
        WheelKind::Pump,
        WheelKind::AxialFan,
        WheelKind::RadialCompressor,
    ] {
        for line in Line::ALL {
            let mut s = WheelSpec::preset(kind);
            let before = s.drawn(line).unwrap();
            assert_eq!(before.sized, before.now);
            assert_eq!(s.add_point(line), Ok(0));
            let [x, y] = s.drawn(line).unwrap().points[0];
            let by = match line {
                Line::Hub | Line::Casing => 0.02 * s.length,
                Line::Angle(_) => 0.1,
                Line::Thickness(_) => 0.2 * y,
            };
            s.put_point(line, 0, [x, y + by]).unwrap();
            let after = s.drawn(line).unwrap();
            let size = (y + by).abs().max(1.0);
            println!(
                "{kind:?} {line:?}: {:?} wanted {:?}",
                after.points[0],
                [x, y + by]
            );
            near(after.points[0][0], x, 2e-3 * size);
            near(after.points[0][1], y + by, 2e-3 * size);
            for end in [0, DRAWN] {
                near(after.now[end][0], before.now[end][0], 1e-3 * size);
                near(after.now[end][1], before.now[end][1], 1e-3 * size);
            }
            draft(&s).unwrap();
            *s.hand.of_mut(line) = Vec::new();
            assert_eq!(s, WheelSpec::preset(kind));
        }
    }
}

/// `dθ = tan β dl / r` at one radius: a wall line of a fan whose angle is
/// raised by the points turns by the integral.
#[test]
fn the_wrap_is_the_integral_of_the_angle() {
    let mut s = WheelSpec::preset(WheelKind::AxialFan);
    let turned = |s: &WheelSpec| {
        let d = s.drawn(Line::Angle(2)).unwrap().now;
        // Simpson over the points drawn.
        let f = |k: usize| d[k][1].tan();
        let sum: f64 = (0..DRAWN / 2)
            .map(|k| f(2 * k) + 4.0 * f(2 * k + 1) + f(2 * k + 2))
            .sum();
        sum / (3.0 * DRAWN as f64) * s.chords[1] / (s.front_tip / 2.0)
    };
    let sized = s.stance().unwrap().wrap[2];
    near(sized, turned(&s), 1e-4 * sized);
    s.add_point(Line::Angle(2)).unwrap();
    let [x, y] = s.drawn(Line::Angle(2)).unwrap().points[0];
    s.put_point(Line::Angle(2), 0, [x, y - 0.2]).unwrap();
    let now = s.stance().unwrap().wrap[2];
    println!("tip wraps {sized:.4}, then {now:.4} rad");
    near(now, turned(&s), 1e-4 * sized);
    assert!(now < 0.95 * sized);
}

/// A wheel shaped everywhere is still one sound solid, and a bulge makes the
/// blades heavier.
#[test]
fn a_shaped_pump_is_built() {
    let mut s = WheelSpec::preset(WheelKind::Pump);
    let plain = build(&s).unwrap();
    for (line, by) in [
        (Line::Hub, [0.0, 1.0]),
        (Line::Casing, [0.0, 1.5]),
        (Line::Angle(0), [0.0, 0.06]),
        (Line::Angle(2), [0.0, -0.05]),
        (Line::Thickness(0), [0.0, 0.8]),
        (Line::Thickness(1), [0.0, 0.8]),
    ] {
        let k = s.add_point(line).unwrap();
        let [x, y] = s.drawn(line).unwrap().points[k];
        s.put_point(line, k, [x + by[0], y + by[1]]).unwrap();
    }
    let shaped = build(&s).unwrap();
    let volume = |b: &crate::wheel::Built| {
        assert_eq!(kangal_kernel::check_solid(&b.solid), Ok(()));
        let made = kangal_kernel::measure::solid_properties(&b.solid);
        made.unwrap().volume
    };
    let (a, b) = (volume(&plain), volume(&shaped));
    println!("{a:.0} mm3 as sized, {b:.0} mm3 shaped");
    assert!(b > a);
}

/// Shapings no blade can have are refused, and points that lie on a curve do not
/// change it.
#[test]
fn what_cannot_be_is_refused() {
    let mut s = WheelSpec::preset(WheelKind::Pump);
    s.hand.hub = vec![[0.5, 0.9]];
    assert_eq!(draft(&s).unwrap_err(), WheelError::BadValue("hand_line"));
    s.hand = Shaping::default();
    s.hand.angles[1] = vec![[0.5, 1.4]];
    assert_eq!(draft(&s).unwrap_err(), WheelError::BadValue("hand_angle"));
    s.hand = Shaping::default();
    s.hand.thickness[0] = vec![[0.5, -0.95]];
    assert_eq!(
        draft(&s).unwrap_err(),
        WheelError::BadValue("hand_thickness")
    );
    s.hand = Shaping::default();
    for _ in 0..MOST {
        s.add_point(Line::Hub).unwrap();
    }
    assert!(s.add_point(Line::Hub).is_err());
    // Points on the curve as it is change nothing.
    let sized = s.drawn(Line::Hub).unwrap();
    for (a, b) in sized.now.iter().zip(&sized.sized) {
        near(a[0], b[0], 1e-3);
        near(a[1], b[1], 1e-3);
    }
}
