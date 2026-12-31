// SPDX-License-Identifier: AGPL-3.0-or-later
//! The search alone, on shapes whose best sizes are known by hand.

use super::*;
use std::f64::consts::PI;

fn range(from: f64, to: f64, now: f64) -> Range {
    Range {
        from,
        to,
        now,
        step: 0.001,
    }
}

fn cylinder(v: &[f64]) -> Weighed {
    let (r, h) = (0.5 * v[0], v[1]);
    let volume = PI * r * r * h;
    Weighed {
        mass: volume,
        area: 2.0 * PI * r * (r + h),
        volume,
    }
}

/// A block, 40 x 20 at the foot, as high as `v[0]`.
fn block(v: &[f64]) -> Weighed {
    let volume = 800.0 * v[0];
    Weighed {
        mass: volume,
        area: 1600.0 + 120.0 * v[0],
        volume,
    }
}

fn wish<'a>(sizes: &'a [Range], least: Least, volume: Option<f64>) -> Wish<'a> {
    Wish {
        sizes,
        least,
        volume,
        most: 600,
    }
}

/// d A / d r = 0 at V = pi r² h gives h = 2 r: as high as it is wide.
#[test]
fn a_can_of_a_wished_volume_is_as_high_as_it_is_wide() {
    let sizes = [range(20.0, 200.0, 60.0), range(20.0, 400.0, 90.0)];
    let found = best(&wish(&sizes, Least::Area, Some(1.0e6)), |v| {
        Some(cylinder(v))
    });
    let found = found.unwrap();
    let side = (4.0e6 / PI).cbrt();
    assert!((found.values[0] / side - 1.0).abs() < 1.0e-4, "{found:?}");
    assert!((found.values[1] / side - 1.0).abs() < 1.0e-4, "{found:?}");
    assert!((found.is.volume / 1.0e6 - 1.0).abs() < 1.0e-6);
    assert!(!found.cut_short && !found.all_alike, "{found:?}");
}

/// The lightest of a wished volume is any design of it.
#[test]
fn designs_as_heavy_as_each_other_are_told() {
    let sizes = [range(20.0, 200.0, 60.0), range(20.0, 400.0, 90.0)];
    let found = best(&wish(&sizes, Least::Mass, Some(1.0e6)), |v| {
        Some(cylinder(v))
    });
    assert!(found.unwrap().all_alike);
}

#[test]
fn one_size_is_set_to_a_volume_or_goes_to_its_limit() {
    let sizes = [range(5.0, 50.0, 10.0)];
    let found = best(&wish(&sizes, Least::Mass, Some(20_000.0)), |v| {
        Some(block(v))
    });
    assert!((found.unwrap().values[0] - 25.0).abs() < 1.0e-5);
    let found = best(&wish(&sizes, Least::Mass, None), |v| Some(block(v)));
    assert_eq!(found.unwrap().values, [5.0]);
    let too_much = wish(&sizes, Least::Mass, Some(1.0e6));
    assert_eq!(best(&too_much, |v| Some(block(v))), None);
}

/// Designs that cannot be stop the search: v >= 12.3456 for one size, and
/// a b >= 400 for two, whose least a + b is 40 with both 20.
#[test]
fn it_stops_where_designs_can_no_longer_be() {
    let one = [range(5.0, 50.0, 40.0)];
    let found = best(&wish(&one, Least::Mass, None), |v| {
        (v[0] >= 12.3456).then(|| block(v))
    });
    assert!((found.unwrap().values[0] - 12.346).abs() < 1.0e-9);
    let two = [range(5.0, 50.0, 10.0), range(5.0, 50.0, 50.0)];
    let found = best(&wish(&two, Least::Mass, None), |v| {
        let mass = v[0] + v[1];
        (v[0] * v[1] >= 400.0).then_some(Weighed {
            mass,
            ..Weighed::default()
        })
    });
    let found = found.unwrap();
    assert!((40.0..40.1).contains(&found.is.mass), "{found:?}");
}
