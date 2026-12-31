// SPDX-License-Identifier: AGPL-3.0-or-later
use super::*;

fn air() -> Medium {
    Medium::new(1.204, 343.2)
}

fn limp(mass: f64) -> Panel {
    Panel {
        mass,
        bending: 0.0,
        loss: 0.0,
    }
}

fn near(got: f64, known: f64, off: f64) {
    assert!((got - known).abs() < off, "{got} for {known}");
}

fn steel() -> Panel {
    Panel::plate(1e-3, 7850.0, 210e9, 0.3, 0.01)
}

const ALL: Comes = Comes::FromAll(0.25 * TAU);

#[test]
fn a_heavy_wall_keeps_back_by_its_mass() {
    let custom = Comes::FromAll(78f64.to_radians());
    for (mass, square, all, most) in [
        (7.85, 29.501, 21.176, 24.367),
        (25.0, 39.558, 29.963, 34.398),
    ] {
        let of = |comes| loss(limp(mass).passes(&air(), 500.0, comes).unwrap());
        near(of(Comes::Under(0.0)), square, 0.002);
        near(of(ALL), all, 0.01);
        near(of(custom), most, 0.01);
        // The closed form of the mean over all angles.
        let a2 = (TAU * 500.0 * mass / (2.0 * air().impedance())).powi(2);
        near(of(ALL), loss((1.0 + a2).ln() / a2), 0.01);
    }
}

#[test]
fn a_sheet_lets_through_where_its_waves_run_as_fast() {
    near(steel().critical(&air()).unwrap(), 11_977.09, 0.1);
    let under = Comes::Under(45f64.to_radians());
    near(
        loss(steel().passes(&air(), 8000.0, under).unwrap()),
        49.541,
        0.002,
    );
    assert_eq!(limp(1.0).critical(&air()), None);
}

#[test]
fn two_sheets_swing_against_each_other() {
    let own = steel();
    let both = [&own, &own];
    let rings = against_each_other(both, 0.1, &air());
    near(rings, 95.667, 0.001);
    for (f, known) in [(40.0, 12.156), (rings, 0.058), (500.0, 62.770)] {
        near(loss(two_pass(both, 0.1, &air(), f).unwrap()), known, 0.005);
    }
}

/// Losses that are the curve itself may lie 2 dB lower in each of the 16 bands.
#[test]
fn the_rated_loss_moves_the_curve() {
    assert_eq!(rated(&RATED), 54.0);
    assert_eq!(rated(&RATED.map(|r| r - 10.0)), 44.0);
    let mut hole = RATED;
    hole[0] -= 32.0;
    assert_eq!(rated(&hole), 52.0);
}

#[test]
fn an_angle_along_the_panel_is_refused() {
    let along = Comes::Under(0.25 * TAU);
    assert!(limp(1.0).passes(&air(), 100.0, along).is_err());
    assert!(limp(0.0).passes(&air(), 100.0, ALL).is_err());
}
