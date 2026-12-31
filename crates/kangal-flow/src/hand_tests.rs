// SPDX-License-Identifier: AGPL-3.0-or-later
use super::*;

#[test]
fn formulas_give_the_values_of_the_tables() {
    // Moody's chart: smooth at 1e5 0.0180, relative roughness 0.001 at 1e6
    // 0.0199.
    assert!((pipe_friction(1e5, 0.0).unwrap() - 0.0180).abs() < 1e-4);
    assert!((pipe_friction(1e6, 1e-3).unwrap() - 0.0199).abs() < 1e-4);
    assert_eq!(pipe_friction(1000.0, 0.0), Some(0.064));
    assert!(pipe_friction(-1.0, 0.0).is_none());
    // Ball at Re 100: 1.09.
    assert!((ball_drag(100.0).unwrap() - 1.09).abs() < 0.01);
    assert!((rod_shedding(100.0).unwrap() - 0.167).abs() < 1e-3);
    // By hand: f / 8 = 0.002249, 158.1 / (1 - 0.1229).
    let nu = pipe_nusselt(1e5, 0.71, Held::Flux).unwrap();
    assert!((nu / 180.2 - 1.0).abs() < 1e-3, "{nu}");
    assert!((plate_friction(1e6, true).unwrap() - 0.00447).abs() < 1e-4);
    assert_eq!(pipe_nusselt(3000.0, 0.7, Held::Flux), None);
}

#[test]
fn a_garden_hose_loses_what_the_books_say() {
    // 0.2 l/s of water in 10 m of 12.5 mm smooth hose: Re 20 300, f 0.0258.
    let speed = pipe_speed(2e-4, 0.0125);
    let loss = pipe_loss(&Fluid::WATER, speed, 10.0, 0.0125, 0.0).unwrap();
    assert!((loss / 27_350.0 - 1.0).abs() < 0.02, "{loss}");
}

#[test]
fn a_tee_loses_less_when_the_flow_parts_evenly() {
    let [branch, straight] = tee_loss(0.5).unwrap();
    assert!((branch - 0.811_675).abs() < 1e-9 && (straight + 0.012_325).abs() < 1e-9);
    // Nothing leaves: the whole motion is lost for the branch, none straight on.
    assert_eq!(tee_loss(0.0), Some([1.0, 0.0]));
    assert_eq!(tee_loss(1.2), None);
}

/// Worked out apart from this code: water in a bore, air along a plate.
#[test]
fn the_friction_velocity_tells_how_low_the_first_cell_has_to_be() {
    let near = |a: f64, b: f64, off: f64| assert!((a / b - 1.0).abs() < off, "{a} {b}");
    let kinematic = |nu: f64| Fluid {
        density: 1.0,
        viscosity: nu,
        ..Fluid::AIR
    };
    // The constant of the friction is 0.8 there and 0.7993 here.
    let star = bore_star(&kinematic(1e-6), 2.0, 0.02).unwrap();
    near(star, 0.104818, 2e-4);
    near(2.0 * 1e-6 / star, 1.90806e-5, 2e-4);
    let air = kinematic(1.5e-5);
    let star = plate_star(&air, 50.0, 1.0, true).unwrap();
    near(star, 1.918935, 1e-5);
    near(2.0 * 1.5e-5 / star, 1.56337e-5, 1e-5);
    near(plate_layer(&air, 50.0, 1.0, true).unwrap(), 18.945e-3, 1e-4);
    // Laminar at 1e5: 0.0021 of the pressure of the motion.
    let star = plate_star(&air, 1.5, 1.0, false).unwrap();
    near(2.0 * (star / 1.5).powi(2), 0.0021, 1e-3);
    assert_eq!(plate_star(&air, 0.0, 1.0, true), None);
}
