// SPDX-License-Identifier: AGPL-3.0-or-later
//! Bends against the published recursion and against series worked out apart.

use super::*;
use crate::beam::{Bar, Warp};
use crate::model::{Beam, Load, Model, Place};
use crate::{Ply, Profile, TURN_X, TURN_Y, TURN_Z, X, Y, Z};
use glam::DVec3;
use std::f64::consts::FRAC_PI_3;

#[track_caller]
fn near(got: f64, want: f64, off: f64) {
    assert!((got / want - 1.0).abs() <= off, "{got} for {want}");
}

/// `h`, how many times softer, and the peaks over `M r / I` along the middle of
/// the wall and around on the skin, then both for a moment across the plane of the
/// bend. From the smallest energy of the wall over sixty waves, worked out apart.
const KNOWN: [[f64; 6]; 6] = [
    [0.05, 33.0437, 6.146, 13.642, 7.763, 11.160],
    [0.1, 16.5177, 3.863, 8.485, 4.924, 7.017],
    [0.2, 8.2743, 2.429, 5.249, 3.135, 4.409],
    [0.3, 5.4494, 1.811, 3.943, 2.384, 3.385],
    [0.5, 3.1287, 1.216, 2.667, 1.690, 2.416],
    [1.0, 1.6352, 0.871, 1.448, 1.210, 1.400],
];

#[test]
fn a_bend_is_as_soft_and_as_stressed_as_the_series_says() {
    for [flat, times, along, around, along_across, around_across] in KNOWN {
        let own = Oval::new(flat, 0.0, 0.3);
        near(own.times, times, 1e-4);
        let peak = |way: usize, part: usize, by: f64| {
            let all = (0..720).map(|k| own.at(TAU * k as f64 / 720.0)[way][part].abs() * by);
            kangal_field::largest(all)
        };
        let skin = own.times * flat / (2.0 * 0.91);
        near(peak(0, 0, own.times), along, 1e-3);
        near(peak(0, 1, skin), around, 1e-3);
        near(peak(1, 0, own.times), along_across, 1e-3);
        near(peak(1, 1, skin), around_across, 1e-3);
        assert!(bend_peak(&own, flat, 0.3) >= 0.85 * around);
    }
    near(Oval::new(1.65, 0.0, 0.3).times, 1.2439, 1e-4);
}

const PIPE: Pipe = Pipe {
    outer: 109.55,
    inner: 101.37,
    young: 200_000.0,
    poisson: 0.3,
    pressure: 0.0,
};
const ELBOW: Bend = Bend {
    radius: 304.8,
    angle: FRAC_PI_2,
};

#[test]
fn pressure_and_straight_pipes_make_a_bend_stiffer() {
    near(PIPE.flatness(ELBOW), 0.224178, 1e-5);
    let free = PIPE.oval(ELBOW, true);
    near(free.times, 7.37329, 1e-4);
    let pressed = Pipe {
        pressure: 10.0,
        ..PIPE
    };
    near(pressed.oval(ELBOW, true).times, 6.34764, 1e-4);
    near(pressed.oval(ELBOW, false).times, 7.37329, 1e-4);
    for (degrees, times) in [(90.0f64, 6.31566), (45.0, 5.13086), (180.0, 7.15209)] {
        let bend = Bend {
            angle: degrees.to_radians(),
            ..ELBOW
        };
        near(PIPE.softness(bend, &free), times, 1e-4);
    }
    let thin = Bend {
        radius: 1500.0,
        angle: PI,
    };
    for (pressure, times) in [(0.0, 45.3459), (1.0, 19.3652), (2.0, 13.0394)] {
        let own = Pipe {
            outer: 500.0,
            inner: 494.0,
            pressure,
            ..PIPE
        };
        near(own.oval(thin, true).times, times, 1e-4);
    }
}

#[test]
fn pressure_pulls_around_and_along() {
    let own = Pipe {
        pressure: 10.0,
        ..PIPE
    };
    near(own.push(), 322_826.2, 1e-5);
    near(own.free(), -1.786772e-4, 1e-5);
    near(own.hoop(None, 0.0, false), 129.118, 1e-5);
    let thin = 128.924;
    near(
        own.hoop(Some(ELBOW), -FRAC_PI_2, false),
        1.26452 * thin,
        1e-5,
    );
    near(
        own.hoop(Some(ELBOW), FRAC_PI_2, false),
        0.871472 * thin,
        1e-5,
    );
}

/// 2 m straight, the bend, 2 m straight, held at one end.
fn corner(soft: f64) -> Model {
    let ply = Ply::even(PIPE.young, PIPE.poisson, 0.0);
    let section = Profile::Tube {
        diameter: 2.0 * PIPE.outer,
        wall: PIPE.wall(),
    };
    let straight = Bar::new(section.section().unwrap(), &ply);
    let bent = Bar {
        soft,
        ..straight.clone()
    };
    let (long, r) = (2000.0, ELBOW.radius);
    let mut model = Model {
        bars: vec![straight, bent],
        points: vec![DVec3::ZERO],
        ..Model::default()
    };
    let pieces = 48;
    for k in 0..=pieces {
        let (s, c) = (FRAC_PI_2 * k as f64 / pieces as f64).sin_cos();
        let at = DVec3::new(long + r * s, r * (1.0 - c), 0.0);
        model.points.push(at);
    }
    let end = DVec3::new(long + r, r + long, 0.0);
    model.points.push(end);
    let last = model.points.len() as u32 - 1;
    model.beams.extend((0..last).map(|k| Beam {
        ends: [k, k + 1],
        bar: usize::from(k > 0 && k + 1 < last),
        up: DVec3::Z,
        offset: [0.0; 2],
        warp: [Warp::Free; 2],
    }));
    model.hold(0, &[X, Y, Z, TURN_X, TURN_Y, TURN_Z]);
    model
}

#[test]
fn a_moment_turns_a_corner_by_its_soft_bend() {
    for (soft, turn) in [
        (7.37329, 0.0124725633),
        (6.31566, 0.0116338419),
        (1.0, 0.0074184),
    ] {
        let model = corner(soft);
        let end = Place::Point(model.points.len() as u32 - 1);
        let load = Load::Force {
            place: end,
            force: DVec3::ZERO,
            moment: DVec3::Z * 1e7,
        };
        let r = model.rest(&[vec![load]], &|| false).unwrap().remove(0);
        // The outline of the section has its area and moments to a thousandth.
        near(r.at(end).unwrap()[1].z, turn, 1e-3);
    }
}

/// The signs: a pull of the outside of the bend makes it rounder there, and the
/// flanks bow outward.
#[test]
fn a_moment_that_closes_a_bend_bows_its_flanks() {
    let model = corner(7.37329);
    let end = Place::Point(model.points.len() as u32 - 1);
    let turn = |by: f64| {
        let load = Load::Force {
            place: end,
            force: DVec3::ZERO,
            moment: DVec3::Z * by,
        };
        model.rest(&[vec![load]], &|| false).unwrap().remove(0)
    };
    let wall = PipeWall {
        pipe: PIPE,
        bend: Some((ELBOW, PIPE.oval(ELBOW, true))),
    };
    let section = &model.bars[1].section;
    let r = turn(1e7);
    let forces = &r.beams[20];
    let nominal = 1e7 * PIPE.middle() / PIPE.second();
    let at = |around: f64, outside| wall.stress(section, forces, 0.5, around, outside);
    // The bend turns to the left, so its middle lies on `y`: a moment to the left
    // closes it, and pulls the outside of the bend.
    // There the oval takes the stress away, so 60° to the side of it.
    let [out, inside] = [true, false].map(|skin| at(2.0 * FRAC_PI_3, skin).along);
    let ring = 0.5 * (out + inside);
    assert!(
        ring > nominal && ring < 3.0 * nominal,
        "{ring} for {nominal}"
    );
    let flank = at(FRAC_PI_2, true).hoop;
    assert!(flank > 4.0 * nominal, "{flank} for {nominal}");
    near(at(FRAC_PI_2, false).hoop, -flank, 1e-9);
    near(at(-FRAC_PI_2, true).hoop, flank, 1e-6);
    let back = turn(-1e7);
    let same = wall.von_mises(section, &back.beams[20], 0.5);
    near(wall.von_mises(section, forces, 0.5), same, 1e-9);
}

/// A pipe between hinged guides that carry no push in its wall goes sideways
/// under what is inside alone.
#[test]
fn pressure_alone_bows_a_pipe_sideways() {
    let bar = corner(1.0).bars.remove(0);
    let long = 6000.0;
    let pieces = 16u32;
    let mut model = Model {
        bars: vec![Bar {
            inner: 322_826.2,
            ..bar
        }],
        points: (0..=pieces)
            .map(|k| DVec3::X * (long * k as f64 / pieces as f64))
            .collect(),
        ..Model::default()
    };
    model.beams.extend((0..pieces).map(|k| Beam {
        ends: [k, k + 1],
        bar: 0,
        up: DVec3::Z,
        offset: [0.0; 2],
        warp: [Warp::Free; 2],
    }));
    model.hold(0, &[X, Y, Z, TURN_X]);
    model.hold(pieces, &[Y, Z]);
    let still = Load::Force {
        place: Place::Point(0),
        force: DVec3::ZERO,
        moment: DVec3::ZERO,
    };
    let found = model.buckle(&[still], 1, &|| false).unwrap();
    // 51.27 MPa for a slim pipe; the shear of the wall takes a little of it.
    let pressure = 10.0 * found.modes[0].factor;
    assert!(pressure < 51.4 && pressure > 49.0, "{pressure} MPa");
}
