// SPDX-License-Identifier: AGPL-3.0-or-later
//! Numbers worked out by hand (docs/design/welds.md, "Known answers").

use super::*;
use std::f64::consts::FRAC_PI_2;

fn near(got: f64, want: f64) {
    let off = (got - want).abs();
    assert!(off < 6e-4_f64.max(1e-6 * want), "{got} vs {want}");
}

#[test]
fn leg_and_throat_are_not_the_same() {
    let leg = fillet([5.0, 5.0], FRAC_PI_2);
    near(leg.area, 12.5);
    near(leg.throat, 3.5355);
    let z = leg_of(5.0, FRAC_PI_2);
    near(z, 7.0711);
    near(fillet([z, z], FRAC_PI_2).area, 25.0);
    for (degrees, leg, area) in [(60.0_f64, 5.7735, 14.4338), (120.0, 10.0, 43.3013)] {
        let z = leg_of(5.0, degrees.to_radians());
        near(z, leg);
        near(fillet([z, z], degrees.to_radians()).area, area);
    }
    let unlike = fillet([5.0, 8.0], FRAC_PI_2);
    near(unlike.area, 20.0);
    near(unlike.throat, 4.2400);
    near(raised(10.0, 1.0), 6.7197);
}

#[test]
fn the_throat_to_start_from_follows_the_thinner_plate() {
    for (t, a) in [(3.0, 3.0), (6.0, 4.5), (8.0, 6.0), (10.0, 7.0)] {
        assert_eq!(usual_throat(t), a);
    }
}

#[test]
fn a_gap_takes_from_the_throat() {
    let z = leg_of(5.0, FRAC_PI_2);
    near(throat_over([z, z], FRAC_PI_2, 1.0), 4.606);
    near(throat_over([z, z], FRAC_PI_2, 2.0), 4.121);
    assert_eq!(throat_over([z, z], FRAC_PI_2, 8.0), 0.0);
}

#[test]
fn grooves_take_their_metal() {
    let of = |groove, degrees: f64, t: f64| {
        let p = Prepared {
            groove,
            gap: 2.0,
            land: 1.0,
            angle: degrees.to_radians(),
            radius: 6.0,
        };
        p.area(t).unwrap()
    };
    let t = [10.0, 20.0, 30.0];
    for (groove, angle, want) in [
        (Groove::V, 60.0, [66.765, 248.423, 545.552]),
        (Groove::DoubleV, 60.0, [43.383, 144.212, 302.776]),
        (Groove::HalfV, 45.0, [60.5, 220.5, 480.5]),
        (Groove::U, 8.0, [114.2, 277.866, 469.64]),
    ] {
        for (t, want) in t.iter().zip(want) {
            near(of(groove, angle, *t), want);
        }
    }
    near(of(Groove::Square, 0.0, 3.0), 6.0);
    let thin = Prepared {
        groove: Groove::V,
        gap: 1.0,
        land: 5.0,
        angle: 1.0,
        radius: 0.0,
    };
    assert_eq!(thin.area(4.0), None);
}

/// 4 x 50 (50) along 400: 350 used, 25 left at each end.
#[test]
fn a_broken_seam_is_centred() {
    let r = row(400.0, 50.0, 50.0, false).unwrap();
    assert_eq!((r.count, r.gap, r.rest), (4, 50.0, 25.0));
    // The same numbers read as a pitch taken for a gap.
    assert_eq!(row(400.0, 50.0, 100.0, false).unwrap().count, 3);
    let ring = row(410.0, 50.0, 50.0, true).unwrap();
    assert_eq!((ring.count, ring.gap), (4, 52.5));
    assert_eq!(row(40.0, 50.0, 50.0, false), None);
}

#[test]
fn wire_and_time_of_a_seam() {
    let [wire, minutes] = Work::default().of(0.03925);
    near(wire, 0.04361);
    assert!((minutes - 2.62).abs() < 0.005);
}
