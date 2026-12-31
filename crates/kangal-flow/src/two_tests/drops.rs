// SPDX-License-Identifier: AGPL-3.0-or-later
//! The tension of the surface.

use super::*;
use crate::two::Tension;

fn tense(strength: f64, degrees: f64, start: Vec<Filled>) -> TwoFluids {
    let mut case = water(start);
    case.pulls.weight = DVec3::ZERO;
    case.tension = Some(Tension {
        strength,
        angle: degrees.to_radians(),
    });
    case
}

/// The pressure in a drop is higher by 2 s / r (Young and Laplace), and it lies still.
#[test]
fn a_drop_has_its_pressure_and_lies_still() {
    let (r, s) = (1e-3, 0.0728);
    // An eighth of it: the sides are planes of symmetry.
    let mesh = box_of([20, 20, 20], DVec3::splat(2.0 * r));
    let drop = Filled::Ball {
        centre: DVec3::ZERO,
        radius: r,
    };
    let mut case = tense(s, 90.0, vec![drop]);
    // Thick enough that the first swings die away.
    case.liquid.viscosity = 0.035;
    let runs = Runs {
        time: 5e-3,
        samples: 20,
        ..Runs::default()
    };
    let out = run(&mesh, &case, runs);
    let last = out.moments.last().unwrap();
    let mean = |near: &dyn Fn(f64) -> bool| {
        let own = (mesh.bounds.iter().zip(&last.pressure))
            .filter(|(b, _)| near(mesh.bound_centre(b).length()));
        let (sum, n) = own.fold((0.0, 0.0), |a, b| (a.0 + f64::from(*b.1), a.1 + 1.0));
        sum / n
    };
    let jump = mean(&|d| d < 0.7 * r) - mean(&|d| d > 1.4 * r);
    let fastest = out.samples.last().unwrap().fastest;
    println!("jump {} of {}, {fastest} m/s", jump, 2.0 * s / r);
    assert!((jump / (2.0 * s / r) - 1.0).abs() < 0.03, "{jump}");
    // Far below the speed the tension could give it, 0.38 m/s.
    let own = (s / (998.2 * r)).sqrt();
    assert!(fastest < 0.01 * own, "{fastest} of {own}");
}

#[test]
fn a_surface_between_plates_bows_by_its_angle() {
    bows(120.0);
}

#[test]
#[ignore = "known fault: the pull of a wetted wall on a surface comes out 5 % too strong"]
fn a_surface_that_wets_plates_bows_by_its_angle() {
    bows(45.0);
}

/// Between two plates the surface takes the bow its angle at the walls asks for: the
/// pressure jumps by 2 s cos a / w.
fn bows(degrees: f64) {
    let (w, s) = (2e-3, 0.0728);
    let mut mesh = box_of([16, 1, 32], DVec3::new(w, w / 16.0, 2.0 * w));
    for b in &mut mesh.bounds {
        if matches!(b.place, Place::Side(0 | 1)) {
            b.place = Place::Wall(3);
        }
    }
    let mut case = tense(s, degrees, vec![below(w)]);
    case.liquid.viscosity = 0.05;
    case.ends = vec![(Place::Side(5), End::Open(0.0))];
    let runs = Runs {
        time: 0.08,
        samples: 20,
        ..Runs::default()
    };
    let out = run(&mesh, &case, runs);
    let last = out.moments.last().unwrap();
    let floor = (mesh.bounds.iter().zip(&last.pressure))
        .find(|(b, _)| b.place == Place::Side(4))
        .map(|(_, p)| f64::from(*p))
        .unwrap();
    let told = -2.0 * s * degrees.to_radians().cos() / w;
    let fastest = out.samples.last().unwrap().fastest;
    println!(
        "{degrees}: {floor} of {told}, {fastest} m/s, {} steps",
        out.steps
    );
    assert!(
        (floor / told - 1.0).abs() < 0.03,
        "{degrees}: {floor} {told}"
    );
}
