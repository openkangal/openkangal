// SPDX-License-Identifier: AGPL-3.0-or-later
//! A plane wave that meets a ball: of nothing, and of metal, whose
//! echo is a known series (G. Mie; numbers worked out beside the program).

mod common;

use common::{bend, close, faces, grid, model, near};
use kangal_waves::far::{directions, pattern, Mirror};
use kangal_waves::{
    c64, Fill, Incoming, Medium, Metal, Open, Wall, WallKind, WaveMesh, WaveOptions, Waves,
};
use std::f64::consts::PI;

const WAVE: Incoming = Incoming {
    towards: [0.0, 0.0, 1.0],
    field: [c64::new(1.0, 0.0), c64::new(0.0, 0.0), c64::new(0.0, 0.0)],
};

/// Shells of a cube made round; half of them, `y` above 0. Region 1 is the
/// ball of radius 1. Beside it the faces of the cut.
fn ball(within: &[f64], shells: &[f64]) -> (WaveMesh, Vec<[u32; 3]>) {
    let out: Vec<f64> = within.iter().chain(shells).copied().collect();
    let mut axis: Vec<f64> = out.iter().filter(|r| **r > 0.0).map(|r| -r).rev().collect();
    axis.extend(&out);
    let largest = |p: [f64; 3]| p.iter().fold(0.0f64, |m, v| m.max(v.abs()));
    let mut mesh = grid(&axis, &out, &axis, |p| u32::from(largest(p) < 1.0));
    let cut = faces(&mesh, |p| near(p[1], 0.0));
    bend(&mut mesh, |p| {
        let length = p.iter().map(|v| v * v).sum::<f64>().sqrt();
        let by = if length > 0.0 {
            largest(p) / length
        } else {
            1.0
        };
        p.map(|v| by * v)
    });
    (mesh, cut)
}

fn open(inner: f64, outer: f64) -> Option<Open> {
    Some(Open {
        centre: [0.0; 3],
        inner,
        outer,
        free: [true; 3],
    })
}

const HALF: Mirror = Mirror {
    axis: 1,
    at: 0.0,
    side: 1.0,
    metal: false,
};

#[test]
fn a_ball_of_nothing_lets_the_wave_through() {
    let (mesh, cut) = ball(&[0.0, 1.0], &[2.0, 3.0, 4.0]);
    let mut model = model(&mesh, WallKind::Absorbing);
    model.fills.push(Fill::Wave(Medium::EMPTY));
    model.walls.push(Wall {
        faces: cut,
        kind: WallKind::Mirror,
    });
    model.open = open(3.0, 4.0);
    let mut waves = Waves::new(&model, WaveOptions::default()).unwrap();
    let k = 0.5;
    let met = waves.met(k, &WAVE).unwrap();
    // In the ball there is the wave, and hardly anything goes back.
    let of_mesh = waves.elements_of_mesh().to_vec();
    for (t, own) in of_mesh.iter().enumerate() {
        if mesh.region[*own as usize] != 1 {
            continue;
        }
        let fields = waves.corner_fields(&met.whole, k, t);
        for (e, v) in fields.e.iter().zip(mesh.tets[*own as usize]) {
            let turn = -k * mesh.nodes[v as usize][2];
            let wanted = c64::new(turn.cos(), turn.sin());
            assert!((e[0] - wanted).norm() < 0.05, "{} {wanted}", e[0]);
            assert!(e[1].norm() < 0.05 && e[2].norm() < 0.05);
        }
    }
    let far = waves.far_field(&met.sent_back, k, &[HALF]).unwrap();
    let part = far.power.abs() / (WAVE.density() * PI);
    assert!(part < 1e-2, "{part}");
}

#[test]
#[cfg_attr(not(feature = "slow-tests"), ignore = "takes minutes")]
fn a_ball_of_metal_has_the_echo_of_its_series() {
    let (mesh, cut) = ball(
        &[0.0, 0.35, 0.7, 1.0],
        &[1.3, 1.7, 2.2, 2.8, 3.4, 4.0, 5.0, 6.0],
    );
    let mut model = model(&mesh, WallKind::Absorbing);
    model.fills.push(Fill::Metal(Metal::Perfect));
    model.walls.push(Wall {
        faces: cut,
        kind: WallKind::Mirror,
    });
    model.open = open(4.0, 6.0);
    let mut waves = Waves::new(&model, WaveOptions::default()).unwrap();
    let k = 1.0;
    let met = waves.met(k, &WAVE).unwrap();
    let far = waves.far_field(&met.sent_back, k, &[HALF]).unwrap();
    // `4π r² |Es|² / |Ei|²` over `π a²`; 0.3 dB is 7 %.
    let back = far.intensity(directions(PI, 0.0)[0]);
    close(4.0 * PI * back / WAVE.density() / PI, 3.637567, 7e-2);
    let sent = 2.0 * pattern(&far, 36).power;
    close(sent / WAVE.density() / PI, 2.035864, 3e-2);
    let ahead = far.at(WAVE.towards);
    close(WAVE.taken_out(k, ahead), sent, 2e-2);
}
