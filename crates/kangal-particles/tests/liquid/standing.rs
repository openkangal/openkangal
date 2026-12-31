// SPDX-License-Identifier: AGPL-3.0-or-later
//! Water at rest, and water that comes in.

use crate::parts::{followed, tank, water, G};
use glam::DVec3;
use kangal_particles::liquid::{Inflow, Settings};

/// The pressure grows with the depth, the bottom carries the weight, and a side
/// half of the pressure at the bottom.
#[test]
fn water_at_rest_presses_by_its_depth() {
    let (size, high) = (DVec3::new(0.2, 0.1, 0.3), 0.2);
    let mut s = water(0.01, DVec3::new(size.x, size.y, high), tank(size));
    s.end = 1.0;
    let settings = Settings {
        measured_from: 0.4,
        ..Settings::default()
    };
    let out = followed(&s, &settings);
    let (mut told, mut found, mut count) = (0.0, 0.0, 0);
    for f in out.frames.iter().filter(|f| f.time > 0.4) {
        for p in f.parcels.iter().filter(|p| p.at.z < 0.8 * high) {
            told += 1000.0 * G * (high - p.at.z);
            found += p.pressure;
            count += 1;
        }
    }
    assert!(count > 1000);
    assert!((found / told - 1.0).abs() < 0.05, "{}", found / told);
    let weight = out.samples[0].mass * G;
    let bottom: DVec3 = out.mean[0].triangles.iter().map(|t| t.force).sum();
    assert!(
        (bottom.z / -weight - 1.0).abs() < 0.04,
        "{bottom} for {weight}"
    );
    // Triangles 0 and 1 are the side at y = 0.
    let side: f64 = out.mean[1].triangles[..2].iter().map(|t| t.force.y).sum();
    let want = -0.5 * 1000.0 * G * high * high * size.x;
    assert!((side / want - 1.0).abs() < 0.08, "{side} for {want}");
    let last = out.samples.last().unwrap();
    assert!((last.highest / high - 1.0).abs() < 0.06);
    assert!(last.fastest < 0.05 * (2.0 * G * high).sqrt());
    assert!(out.squeezed < 0.012);
    assert_eq!(last.parcels, s.start.len(), "none got through");
}

/// The volume that came is there, and stands as high as it has to.
#[test]
fn a_tank_fills_by_what_comes_in() {
    let size = DVec3::new(0.12, 0.08, 0.25);
    let mut s = water(0.008, DVec3::ZERO, tank(size));
    let at = |x: f64, y: f64| DVec3::new(x, y, 0.15);
    let c = [
        at(0.04, 0.02),
        at(0.08, 0.02),
        at(0.08, 0.06),
        at(0.04, 0.06),
    ];
    s.inflows.push(Inflow {
        name: "tap".into(),
        area: vec![[c[0], c[1], c[2]], [c[0], c[2], c[3]]],
        velocity: DVec3::NEG_Z * 0.4,
        from: 0.0,
        to: 1.0,
    });
    s.end = 1.8;
    let out = followed(&s, &Settings::default());
    let last = out.samples.last().unwrap();
    let volume = 0.04 * 0.04 * 0.4;
    assert!((s.inflows[0].flow() / volume - 1.0).abs() < 1e-12);
    assert!((last.came[0] / (1000.0 * volume) - 1.0).abs() < 0.03);
    assert!((last.mass - last.came[0]).abs() < 1e-9 && last.left[0] == 0.0);
    let high = volume / (size.x * size.y);
    assert!(
        (last.centre.z / (0.5 * high) - 1.0).abs() < 0.12,
        "{}",
        last.centre.z
    );
}

/// The same numbers to the last digit for any number of threads.
#[test]
fn threads_do_not_change_the_numbers() {
    let size = DVec3::new(0.1, 0.05, 0.1);
    let mut s = water(0.01, DVec3::new(0.05, 0.05, 0.08), tank(size));
    s.end = 0.1;
    let with = |threads| {
        let settings = Settings {
            threads: Some(threads),
            frames: 4,
            ..Settings::default()
        };
        followed(&s, &settings)
    };
    let one = with(1);
    assert_eq!(one, with(3));
    assert_eq!(one, with(7));
}

#[test]
fn a_study_that_makes_no_sense_is_refused_and_a_stop_is_heard() {
    use kangal_particles::liquid::run;
    let size = DVec3::splat(0.05);
    let mut s = water(0.01, size, tank(size));
    let go = |s: &kangal_particles::liquid::Study, keep: bool| {
        run(s, &Settings::default(), &mut |_| keep).map(|_| ())
    };
    assert_eq!(
        go(&s, false).unwrap_err(),
        kangal_particles::ParticleError::Stopped
    );
    s.liquid.density = 0.0;
    assert!(go(&s, true).unwrap_err().to_string().contains("density"));
    s.liquid.density = 1000.0;
    s.start.clear();
    assert!(go(&s, true).unwrap_err().to_string().contains("no liquid"));
}
