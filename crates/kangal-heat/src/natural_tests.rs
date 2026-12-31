// SPDX-License-Identifier: AGPL-3.0-or-later
use super::*;

/// A warm glass door, 0.71 m high and 1.02 m wide, 232 °C in a room at
/// 23 °C, gives off 1060 W (University of Sheffield, "All about
/// thermofluids", free convection, revision question 2): 7.0 W/(m²·K).
#[test]
fn an_upright_wall() {
    let door = Surface::Upright { height: 710.0 };
    let h = 1000.0 * door.film(&Fluid::air(), 505.0, 296.0);
    println!("on a warm door: {h:.3} W/(m² K)");
    assert!((h - 1060.0 / (0.71 * 1.02 * 209.0)).abs() < 0.15, "{h}");
}

#[test]
fn which_side_is_warm_counts_for_level_faces() {
    let air = Fluid::air();
    let (up, down) = (
        Surface::LooksUp { size: 50.0 },
        Surface::LooksDown { size: 50.0 },
    );
    let warm = up.film(&air, 350.0, 300.0);
    assert!(warm > 1.5 * down.film(&air, 350.0, 300.0));
    assert_eq!(warm, down.film(&air, 300.0, 350.0));
}

#[test]
fn a_ball_in_still_fluid_conducts() {
    let air = Fluid::air();
    let h = Surface::Ball { diameter: 1.0 }.film(&air, 300.0, 300.0);
    // Twice the conductivity over the diameter.
    assert!((h - 2.0 * air.conductivity.at(300.0)).abs() < 1e-15);
}

#[test]
fn the_laws_above_a_level_face_meet() {
    let ra = (0.54f64 / 0.15).powi(12);
    let (before, after) = (rising(0.9999 * ra), rising(1.0001 * ra));
    assert!((after - before).abs() < 1e-4 * after);
    // The numbers of the sources on both sides of where they change.
    assert!((rising(1e6) - 0.54 * 1e6f64.powf(0.25)).abs() < 1e-9);
    assert!((rising(1e8) - 0.15 * 1e8f64.cbrt()).abs() < 1e-9);
}

/// Table A-9 of Çengel's text book (its appendix is on the pages of Penn
/// State, me420), made from other measurements. At 1000 °C the
/// two are 4 to 6 % apart, which is not looked at here.
#[test]
fn air_agrees_with_a_second_table() {
    let air = Fluid::air();
    let celsius = |t: f64| t + crate::ZERO_CELSIUS;
    for (t, k, a, nu) in [
        (0.0, 0.02364, 18.18, 13.38),
        (100.0, 0.03095, 32.43, 23.06),
        (300.0, 0.04418, 68.71, 47.65),
        (500.0, 0.05572, 111.7, 78.06),
    ] {
        let t = celsius(t);
        let ours = [&air.conductivity, &air.diffusivity, &air.viscosity].map(|c| c.at(t));
        let apart = [ours[0] / k, ours[1] / a, ours[2] / nu].map(|r| r - 1.0);
        println!("air at {t:.0} K: {apart:.4?} apart");
        assert!(apart.iter().all(|d| d.abs() < 0.03), "{t} {apart:?}");
    }
}
