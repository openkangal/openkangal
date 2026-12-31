// SPDX-License-Identifier: AGPL-3.0-or-later
use super::*;
use glam::DVec3;
use kangal_fatigue::Loading;

fn frame() -> Frame {
    Frame::new(DVec3::X, DVec3::Z).unwrap()
}

fn pull(force: DVec3) -> Forces {
    Forces {
        force,
        bending: 0.0,
    }
}

/// A fillet pulled square to its plate: normal stress and shear are both
/// F / (√2 a), and the equivalent one √2 F / a.
#[test]
fn a_fillet_pulled_off_its_plate() {
    let seam = Seam {
        kind: SeamKind::Fillet,
        throat: 4.0,
    };
    for force in [DVec3::Z, DVec3::Y] {
        let t = seam.stress(&frame(), &pull(400.0 * force)).unwrap();
        assert!((t.normal.abs() - 100.0 / 2f64.sqrt()).abs() < 1e-9);
        assert!((t.across.abs() - 100.0 / 2f64.sqrt()).abs() < 1e-9);
        assert!((t.equivalent() - 100.0 * 2f64.sqrt()).abs() < 1e-9);
    }
    let along = seam.stress(&frame(), &pull(400.0 * DVec3::X)).unwrap();
    assert!((along.equivalent() - 100.0 * 3f64.sqrt()).abs() < 1e-9);
}

#[test]
fn a_butt_weld_has_the_stress_of_the_plate() {
    let seam = Seam {
        kind: SeamKind::Butt,
        throat: 8.0,
    };
    let forces = Forces {
        force: 800.0 * DVec3::Y,
        bending: 320.0,
    };
    let t = seam.stress(&frame(), &forces).unwrap();
    assert!((t.normal.abs() - 100.0).abs() < 1e-9 && t.across.abs() < 1e-12);
    assert!((t.bending - 30.0).abs() < 1e-9);
}

/// Along the seam both rules of the code are the same; across a fillet the
/// one with directions allows √1.5 times as much.
#[test]
fn both_rules_agree_along_the_seam() {
    let (tensile, correlation, safety) = (360.0, 0.8, 1.25);
    let exact = SeamRule::of_steel(tensile, 235.0);
    let simple = SeamRule::Simple {
        tensile,
        correlation,
        safety,
    };
    let seam = Seam::fillet_of_leg(5.0);
    let used = |rule: &SeamRule, force: DVec3| {
        let at = [(frame(), pull(0.1 * force)), (frame(), pull(force))];
        let got = judge_seam(&seam, 100.0, &at, rule).unwrap();
        assert_eq!(got.place, 1);
        got.utilisation[1]
    };
    let along = 500.0 * DVec3::X;
    assert!((used(&exact, along) - used(&simple, along)).abs() < 1e-12);
    let across = 500.0 * DVec3::Z;
    let ratio = used(&simple, across) / used(&exact, across);
    assert!((ratio - 1.5f64.sqrt()).abs() < 1e-12, "{ratio}");
}

/// Two seams of a bracket with a load that hangs out: the textbook sum of an
/// even part and one from the moment. Forces and moments balance.
#[test]
fn seams_as_lines_carry_the_load() {
    let line = |x: f64| [DVec3::new(x, -30.0, 0.0), DVec3::new(x, 30.0, 0.0)];
    let load = Resultant {
        force: DVec3::new(1_000.0, -4_000.0, 500.0),
        moment: DVec3::new(0.0, 2e4, 0.0),
        at: DVec3::new(100.0, 0.0, 30.0),
    };
    // What the moments of the pieces lack, with each line cut in `count`.
    let lacking = |count: u32| {
        let fine = |[a, b]: [DVec3; 2]| -> Vec<DVec3> {
            let part = |i| f64::from(i) / f64::from(count);
            (0..=count).map(|i| a.lerp(b, part(i))).collect()
        };
        let mut pieces = stations(&fine(line(-20.0)));
        pieces.extend(stations(&fine(line(20.0))));
        let forces = resultant(&pieces, &load).unwrap();
        let sum: DVec3 = pieces.iter().zip(&forces).map(|(p, f)| p.2 * *f).sum();
        assert!((sum - load.force).length() < 1e-9 * load.force.length());
        let about = |(p, f): (&(DVec3, DVec3, f64), &DVec3)| (p.0 - load.at).cross(p.2 * *f);
        let turned: DVec3 = pieces.iter().zip(&forces).map(about).sum();
        (turned - load.moment).length()
    };
    // The pieces have a turning part of their own, which is not in the sum
    // of their forces and shrinks with the square of their length.
    let [coarse, fine] = [20, 40].map(lacking);
    assert!((coarse / fine - 4.0).abs() < 0.01, "{coarse} {fine}");
    assert!(fine < 1e-3 * load.force.length() * 100.0, "{fine}");
}

#[test]
fn a_straight_seam_cannot_hold_a_turn_about_itself() {
    let pieces = stations(&[DVec3::ZERO, 50.0 * DVec3::X, 100.0 * DVec3::X]);
    let load = |moment: DVec3| Resultant {
        moment,
        ..Resultant::default()
    };
    assert!(resultant(&pieces, &load(1e3 * DVec3::X)).is_err());
    let forces = resultant(&pieces, &load(1e3 * DVec3::Z)).unwrap();
    assert!((forces[0] + forces[1]).length() < 1e-12 && forces[1].y > 0.0);
}

/// EN 1993-1-8, table 4.1, with the yield strengths of plates up to 40 and
/// up to 80 mm; a steel between two grades is taken as the stronger one.
#[test]
fn the_correlation_factor_goes_with_the_grade() {
    for (yielding, factor) in [
        ([235.0, 215.0], 0.8),
        ([275.0, 255.0], 0.85),
        ([355.0, 335.0], 0.9),
        ([420.0, 390.0], 1.0),
        ([460.0, 430.0], 1.0),
        ([690.0, 356.0], 1.0),
    ] {
        for y in yielding {
            assert_eq!(SeamRule::correlation(y), factor, "{y}");
        }
    }
    assert_eq!(SeamRule::outside(460.0), None);
    assert!(SeamRule::outside(500.0).unwrap().contains("filler"));
    assert!(SeamRule::outside(960.0).unwrap().contains("estimate"));
}

/// S235 with a tensile strength of 360 MPa: a published example allows
/// 20.78 kN/cm2 of shear along the seam and has 8.37 in a throat of 5 mm.
#[test]
fn a_seam_of_s235_along_its_line() {
    let rule = SeamRule::Simple {
        tensile: 360.0,
        correlation: SeamRule::correlation(235.0),
        safety: 1.25,
    };
    let seam = Seam {
        kind: SeamKind::Fillet,
        throat: 5.0,
    };
    let at = [(frame(), pull(5.0 * 83.7 * DVec3::X))];
    let got = judge_seam(&seam, 100.0, &at, &rule).unwrap();
    assert!((got.demands[0].allowed - 207.8).abs() < 0.1, "{got:?}");
    assert!((got.utilisation[0] - 8.37 / 20.78).abs() < 1e-3);
    assert!(got.notes.is_empty(), "{:?}", got.notes);
}

/// The limits of 4.1, 4.5.1 and 4.5.2 are said, not passed over.
#[test]
fn seams_outside_the_rules_say_so() {
    let rule = SeamRule::of_steel(360.0, 235.0);
    let at = [(frame(), pull(DVec3::X))];
    let notes = |kind, throat, length| {
        let seam = Seam { kind, throat };
        judge_seam(&seam, length, &at, &rule).unwrap().notes.len()
    };
    assert_eq!(notes(SeamKind::Fillet, 3.0, 30.0), 0);
    assert_eq!(notes(SeamKind::Fillet, 2.9, 30.0), 1);
    assert_eq!(notes(SeamKind::Fillet, 6.0, 35.0), 1);
    assert_eq!(notes(SeamKind::Butt, 4.0, 10.0), 0);
    assert_eq!(notes(SeamKind::Butt, 3.0, 10.0), 1);
}

/// EN 1993-1-3, table 8.5, for a sheet of 1 mm with 360 MPa on one of 3 mm:
/// 2.7 t d, 0.7 d2 and 3.1 t d of a nugget of 3 mm are 8.1, 6.3 and 9.3 mm2.
#[test]
fn a_much_thicker_second_sheet_limits_the_spot() {
    let sheet = |thick| SpotSheet {
        thin: 1.0,
        thick,
        tensile: 360.0,
    };
    let spot = Spot { diameter: 3.0 };
    let beside = |thick| {
        let got = spot.judge(&sheet(thick), &SpotForces::default(), 1.25);
        got.unwrap()[0].allowed / 288.0
    };
    assert!((beside(2.5) - 8.1).abs() < 1e-9);
    assert!((beside(3.0) - 6.3).abs() < 1e-9);
}

#[test]
fn spots_outside_the_rules_say_so() {
    let sheet = |thin, thick| SpotSheet {
        thin,
        thick,
        tensile: 360.0,
    };
    let shear = SpotForces {
        shear: 500.0,
        pull: 0.0,
    };
    let notes = |spot: Spot, s: SpotSheet, f: &SpotForces| spot.notes(&s, f);
    assert!(notes(Spot::usual(3.0), sheet(3.0, 4.0), &shear).is_empty());
    let thick = notes(Spot::usual(3.2), sheet(3.2, 3.2), &shear);
    assert!(thick.len() == 1 && thick[0].contains("3.2"), "{thick:?}");
    let pulled = SpotForces {
        pull: 100.0,
        ..shear
    };
    let said = notes(Spot::usual(1.0), sheet(1.0, 1.0), &pulled);
    assert!(said.len() == 1 && said[0].contains("assumed"), "{said:?}");
    let small = notes(Spot { diameter: 4.0 }, sheet(1.0, 1.0), &shear);
    assert!(
        small.len() == 1 && small[0].contains("shear off"),
        "{small:?}"
    );
    let large = notes(Spot { diameter: 6.0 }, sheet(1.0, 1.0), &shear);
    assert!(
        large.len() == 1 && large[0].contains("without tests"),
        "{large:?}"
    );
    // 3 to 8 diameters from spot to spot.
    let row = |pitch: f64| [0.0, 1.0, 2.0].map(|k| k * pitch * DVec3::X);
    let spot = Spot { diameter: 5.0 };
    assert_eq!(spot.spacing_note(&row(15.0)), None);
    assert_eq!(spot.spacing_note(&row(40.0)), None);
    assert!(spot.spacing_note(&row(14.0)).is_some());
    assert!(spot.spacing_note(&row(41.0)).is_some());
    assert_eq!(spot.spacing_note(&[DVec3::ZERO]), None);
}

#[test]
fn a_spot_is_judged_by_sheet_and_nugget() {
    let spot = Spot::usual(1.0);
    let sheet = SpotSheet {
        thin: 1.0,
        thick: 1.5,
        tensile: 400.0,
    };
    let forces = SpotForces {
        shear: 2_000.0,
        pull: 0.0,
    };
    let got = spot.judge(&sheet, &forces, 1.25).unwrap();
    assert!((got[0].allowed - 2.7 * 5.0 * 320.0).abs() < 1e-9);
    assert!((got[3].utilisation() - 2_000.0 / (2.7 * 5.0 * 320.0)).abs() < 1e-12);
    let thin = SpotSheet {
        thick: 0.5,
        ..sheet
    };
    assert!(spot.judge(&thin, &forces, 1.25).is_err());
}

/// A range equal to the class is stood for two million repeats; shear along
/// the seam adds its own damage.
#[test]
fn a_seam_lives_as_its_class_says() {
    let across = Throat {
        normal: 36.0,
        ..Throat::default()
    };
    let both = Throat {
        along: 80.0,
        ..across
    };
    let loading = Loading::ZeroToMax;
    let classes = SeamClasses::default();
    let got = seam_life(&[across, both], &classes, &loading, 2e6).unwrap();
    assert!((got.damage[0] - 1.0).abs() < 1e-6, "{got:?}");
    assert!((got.damage[1] - 2.0).abs() < 1e-6, "{got:?}");
    assert_eq!(got.place, 1);
    assert!((got.life[1] - 1e6).abs() < 1.0);
}

/// A place whose force is no number must not look unused.
#[test]
fn a_seam_without_a_number_is_refused() {
    let rule = SeamRule::of_steel(360.0, 235.0);
    let at = [
        (frame(), pull(DVec3::X)),
        (frame(), pull(DVec3::splat(f64::NAN))),
    ];
    assert!(judge_seam(&Seam::fillet_of_leg(5.0), 100.0, &at, &rule).is_err());
}

/// 304, 520 MPa: with the factor 1 of stainless steel its throat may carry 416
/// MPa, and 374 across. By its yield strength of 210 MPa it would pass for S235
/// with 520.
#[test]
fn a_seam_of_stainless_steel_has_a_factor_of_its_own() {
    let at = [(frame(), pull(DVec3::X))];
    let of = |rule| {
        judge_seam(&Seam::fillet_of_leg(5.0), 100.0, &at, &rule)
            .unwrap()
            .demands
    };
    let own = of(SeamRule::of_other_steel(520.0));
    assert!((own[0].allowed - 416.0).abs() < 1e-9);
    assert!((own[1].allowed - 374.4).abs() < 1e-9);
    let mistaken = of(SeamRule::of_steel(520.0, 210.0));
    assert!((mistaken[0].allowed - 520.0).abs() < 1e-9);
}
