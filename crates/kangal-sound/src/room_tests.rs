// SPDX-License-Identifier: AGPL-3.0-or-later
use super::*;
use crate::hand::boxed;
use crate::Medium;
use kangal_field::Mesh;
use kangal_linsolve::never;

const LENGTH: f64 = 1.0;
const WIDE: f64 = 0.05;

fn air() -> Medium {
    Medium::new(1.2, 343.0)
}

fn pipe() -> Mesh {
    boxed([LENGTH, WIDE, WIDE], WIDE).to_tet10()
}

fn one() -> c64 {
    c64::new(1.0, 0.0)
}

fn enters(space: &Space) -> Source {
    Source::steady(Moving::Wave {
        faces: space.faces("x0").unwrap().to_vec(),
        pressure: one(),
    })
}

fn end(space: &Space, wall: Wall) -> Border {
    Border {
        faces: space.faces("x1").unwrap().to_vec(),
        wall,
    }
}

#[test]
fn a_plane_wave_runs_through_a_pipe_without_an_echo() {
    // At 1000 Hz a wave is only seven of the cells of `pipe` long, and its
    // elements alone send 1.1 % back; with half the size it is 0.15 %. Both
    // agree with the same elements put together outside this program.
    let mesh = boxed([LENGTH, WIDE, WIDE], 0.5 * WIDE).to_tet10();
    let space = Space::of(&mesh, air(), &never).unwrap();
    let room = Room {
        borders: vec![end(&space, Wall::Endless)],
        sources: vec![enters(&space)],
        ..Room::default()
    };
    let at = [100.0, 250.0, 500.0, 750.0, 1000.0];
    let sound = room.solve(&space, &at, &never).unwrap();
    for (i, f) in at.iter().enumerate() {
        let k = TAU * f / 343.0;
        for (p, x) in sound.pressure(i).iter().zip(&mesh.nodes) {
            let known = c64::from_polar(1.0, -k * x[0]);
            assert!((*p - known).norm() < 0.003, "{f} Hz: {p} for {known}");
        }
        // All of the energy leaves at the far end.
        let known = 0.5 * WIDE * WIDE / air().impedance();
        assert!((sound.taken(0)[i] / known - 1.0).abs() < 0.01);
        assert!((sound.mean_square()[i] - 1.0).abs() < 0.01);
    }
}

#[test]
fn a_wall_that_swallows_half_sends_half_back() {
    let mesh = pipe();
    let space = Space::of(&mesh, air(), &never).unwrap();
    let room = Room {
        borders: vec![end(&space, Wall::Share(0.5))],
        sources: vec![enters(&space)],
        ..Room::default()
    };
    let at: Vec<f64> = (1..=40).map(|i| 20.0 * f64::from(i)).collect();
    let sound = room.solve(&space, &at, &never).unwrap();
    assert!(sound.solutions() < 30, "{}", sound.solutions());
    let place = space.at([0.3, 0.02, 0.02]).unwrap();
    for (f, p) in at.iter().zip(sound.read(&place)) {
        let k = TAU * f / 343.0;
        let back = c64::from_polar(0.5f64.sqrt(), -k * (2.0 * LENGTH - 0.3));
        let known = c64::from_polar(1.0, -k * 0.3) + back;
        assert!((p - known).norm() < 0.01, "{f} Hz: {p} for {known}");
    }
}

/// Far below the first resonance the whole space is pressed together evenly:
/// `p = rho c² Q / (j w V)`.
#[test]
fn a_slow_source_compresses_the_whole_space() {
    let mesh = boxed([0.5, 0.5, 0.5], 0.125);
    let space = Space::of(&mesh, air(), &never).unwrap();
    let flow = c64::new(0.0, 1e-3);
    let point = Moving::Point {
        at: [0.2, 0.25, 0.3],
        flow,
    };
    let wall = Moving::Wall {
        faces: space.faces("z0").unwrap().to_vec(),
        velocity: flow / 0.25,
    };
    for moving in [point, wall] {
        let room = Room {
            sources: vec![Source::steady(moving)],
            ..Room::default()
        };
        let sound = room.solve(&space, &[5.0], &never).unwrap();
        let known = 1.2 * 343.0f64.powi(2) * 1e-3 / (TAU * 5.0 * 0.125);
        let got = sound.read(&space.at([0.5, 0.0, 0.0]).unwrap())[0];
        assert!((got.re / known - 1.0).abs() < 0.01, "{got} for {known}");
        assert!(got.im.abs() < 1e-3 * known);
    }
}

/// What a wall puts in is what the others and the medium take out.
#[test]
fn energy_is_kept() {
    let mesh = boxed([0.6, 0.4, 0.3], 0.1).to_tet10();
    let space = Space::of(&mesh, air(), &never).unwrap();
    let moved = space.faces("x0").unwrap().to_vec();
    let of = |name: &str, wall| Border {
        faces: space.faces(name).unwrap().to_vec(),
        wall,
    };
    let porous = Wall::Porous {
        resistivity: 10_000.0,
        thickness: 0.05,
    };
    let room = Room {
        borders: vec![of("z1", Wall::Share(0.3)), of("y0", porous)],
        sources: vec![Source::steady(Moving::Wall {
            faces: moved.clone(),
            velocity: one(),
        })],
        ..Room::default()
    };
    let at = [150.0, 288.0, 430.0, 600.0];
    let sound = room.solve(&space, &at, &never).unwrap();
    let on = space.weights(&moved);
    let on: Vec<(u32, f64)> = (0..).zip(on).filter(|w| w.1 != 0.0).collect();
    let given = sound.read(&on);
    let (a, b) = (sound.taken(0), sound.taken(1));
    for i in 0..at.len() {
        let given = 0.5 * given[i].re;
        assert!(((a[i] + b[i]) / given - 1.0).abs() < 1e-3);
    }
}

#[test]
fn a_course_scales_a_source() {
    let mesh = pipe();
    let space = Space::of(&mesh, air(), &never).unwrap();
    let mut source = enters(&space);
    source.course = vec![(100.0, 1.0), (200.0, 3.0)];
    let room = Room {
        borders: vec![end(&space, Wall::Endless)],
        sources: vec![source],
        ..Room::default()
    };
    let sound = room.solve(&space, &[100.0, 150.0, 200.0], &never).unwrap();
    let place = space.at([0.5, 0.025, 0.025]).unwrap();
    for (p, known) in sound.read(&place).iter().zip([1.0, 2.0, 3.0]) {
        assert!((p.norm() - known).abs() < 0.01 * known);
    }
}

#[test]
fn what_cannot_be_is_refused() {
    let mesh = pipe();
    let space = Space::of(&mesh, air(), &never).unwrap();
    let room = Room {
        sources: vec![enters(&space)],
        ..Room::default()
    };
    for bad in [vec![0.0], vec![200.0, 100.0], vec![f64::NAN]] {
        let got = room.solve(&space, &bad, &never);
        assert!(matches!(got, Err(SoundError::BadValue(_))));
    }
    assert!(space.at([5.0, 0.0, 0.0]).is_err());
    let open = Room {
        open: vec![1_000_000],
        ..Room::default()
    };
    let got = open.solve(&space, &[100.0], &never);
    assert!(matches!(got, Err(SoundError::BadReference(_))));
}

/// A narrow slit all along: the wave dies out and goes on without an echo.
#[test]
fn a_wave_dies_out_in_a_narrow_slit() {
    use crate::filling::{Filling, Inside};
    use crate::gas::{Gas, Section};
    let mesh = boxed([LENGTH, WIDE, WIDE], WIDE).to_tet10();
    let filling = Filling {
        gas: Gas::air(20.0, 101_325.0),
        inside: Inside::Passage(Section::Slit { width: 0.2e-3 }),
    };
    let free = Medium::new(filling.gas.density, filling.gas.speed);
    let space = Space::of(&mesh, free, &never).unwrap();
    let room = Room {
        borders: vec![end(&space, Wall::Endless)],
        sources: vec![enters(&space)],
        filling: Some(filling),
        ..Room::default()
    };
    let sound = room.solve(&space, &[100.0, 200.0], &never).unwrap();
    for (i, f) in [100.0, 200.0].into_iter().enumerate() {
        let (k, _) = filling.wave(f);
        for (p, x) in sound.pressure(i).iter().zip(&mesh.nodes) {
            let known = (k * c64::new(0.0, -x[0])).exp();
            assert!((*p - known).norm() < 0.005, "{f} Hz: {p} for {known}");
        }
        let (_, loss) = filling.runs(f);
        assert!(loss > 30.0);
    }
}
