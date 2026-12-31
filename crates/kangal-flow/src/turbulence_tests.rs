// SPDX-License-Identifier: AGPL-3.0-or-later
use super::law::energy_law;
use super::{friction_velocity, temperature_law, velocity_law, KAPPA};
use crate::{blocks, solve, Case, Condition, Fluid, Options, Place, Turbulence, Wall, Watch};
use glam::DVec3;

#[test]
fn the_laws_hold_in_the_film_and_beyond() {
    assert!((velocity_law(1.0, 0.0) - 1.0).abs() < 0.03);
    assert!((velocity_law(3.0, 0.0) - 3.0).abs() < 0.15);
    for y in [60.0f64, 300.0, 3000.0] {
        let log = y.ln() / KAPPA + 5.2;
        assert!((velocity_law(y, 0.0) / log - 1.0).abs() < 0.015, "{y}");
    }
    // A fully rough wall: ln(y / ks) / kappa + 8.5 (Nikuradse), within 3 %.
    let rough = velocity_law(2000.0, 200.0);
    let exact = 10f64.ln() / KAPPA + 8.5;
    assert!((rough / exact - 1.0).abs() < 0.03, "{rough} {exact}");
    // Heat: conduction alone in the film.
    assert!((temperature_law(0.5, 0.7) / 0.35 - 1.0).abs() < 0.01);
    assert!((temperature_law(0.2, 7.0) / 1.4 - 1.0).abs() < 0.02);
}

#[test]
fn the_energy_made_is_the_integral_of_the_shear() {
    for y in [1.0f64, 8.0, 40.0, 300.0] {
        let n = 20_000;
        let h = y / n as f64;
        let direct: f64 = (0..n)
            .map(|i| {
                let slope =
                    (velocity_law((i + 1) as f64 * h, 0.0) - velocity_law(i as f64 * h, 0.0)) / h;
                slope * (1.0 - slope) * h
            })
            .sum();
        let law = energy_law(y, 0.0);
        assert!((law - direct).abs() < 0.01, "{y}: {law} {direct}");
    }
}

#[test]
fn the_friction_velocity_gives_the_speed_back() {
    let (nu, apart, rough) = (1e-5, 1e-3, 2e-4);
    for star in [1e-3, 0.02, 0.5, 5.0] {
        let speed = star * velocity_law(star * apart / nu, rough * star / nu);
        let found = friction_velocity(speed, apart, nu, rough, 0.0);
        assert!((found / star - 1.0).abs() < 1e-4, "{star} {found}");
    }
}

/// A channel at a friction Reynolds number of 508, driven by a force: how much
/// the friction hangs on whether the first cell lies in the film, in the
/// logarithmic part or between them. A program of one dimension written apart
/// from this one gives 17.98 for the mean over the friction velocity with cells
/// fine enough at the wall, and the errors listed here with coarse ones: up to
/// 6 % too much between film and logarithm, 7 % too little beyond.
#[test]
fn friction_does_not_hang_on_the_first_cell() {
    let half: f64 = 508.0;
    for (first, expected) in [
        (5.0, 1.014),
        (8.0, 1.057),
        (12.0, 1.050),
        (25.0, 0.965),
        (50.0, 0.929),
    ] {
        let rows = (half / first).round() as usize;
        let mesh = blocks([1, rows, 1], [true, false, true], |p| {
            DVec3::new(0.1 * p.x, 2.0 * p.y, 0.1 * p.z)
        });
        let wall = || Condition::Wall(Wall::default());
        let fluid = Fluid {
            density: 1.0,
            viscosity: 1.0 / half,
            conductivity: 1.0,
            heat_capacity: 1.0,
            expansion: 0.0,
        };
        let mut case = Case::new(fluid)
            .with(Place::Side(2), wall())
            .with(Place::Side(3), wall());
        case.drive = DVec3::X;
        case.turbulence = Turbulence::Sst;
        let mut watch = Watch {
            stopped: &|| false,
            round: &mut |_| {},
        };
        // The force has to bring the whole channel into motion first.
        let options = Options {
            rounds: 4000,
            ..Options::default()
        };
        let flow = solve(&mesh, &case, &options, &mut watch).unwrap();
        let mean = flow.velocity.iter().map(|u| u.x).sum::<f64>() / rows as f64;
        let friction = (17.98 / mean).powi(2);
        println!(
            "first cell {first}: friction {friction:.3}, {} rounds",
            flow.rounds.len()
        );
        assert!(flow.converged, "{first}");
        assert!((friction - expected).abs() < 0.01, "{first} {friction}");
    }
}
