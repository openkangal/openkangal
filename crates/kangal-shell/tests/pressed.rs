// SPDX-License-Identifier: AGPL-3.0-or-later
//! Walls that buckle under a pressure that stays square to them
//! (docs/design/loaded-states.md, "Pressure that turns with its face").

use glam::DVec3;
use kangal_shell::cases::plate;
use kangal_shell::grid::{grid, Cells};
use kangal_shell::*;
use std::f64::consts::{FRAC_PI_2, PI};

const YOUNG: f64 = 210_000.0;
const POISSON: f64 = 0.3;

/// A quarter of a tube of radius 100 and this length, the normal outwards; it
/// stays its own mirror where it is cut.
fn quarter(length: f64, thickness: f64, cells: [usize; 2]) -> Model {
    let mut m = Model {
        layers: vec![Layers::even(thickness, Ply::even(YOUNG, POISSON, 0.0))],
        ..Model::default()
    };
    let at = |s: f64, t: f64| {
        let (sin, cos) = (FRAC_PI_2 * s).sin_cos();
        DVec3::new(100.0 * cos, 100.0 * sin, length * t)
    };
    grid(&mut m, cells, Cells::Quads, 0, |_| DVec3::Z, at).unwrap();
    m
}

/// Holds `unknowns` of every point that is `at`, each once.
fn hold(m: &mut Model, at: impl Fn(DVec3) -> Vec<usize>) {
    for n in 0..m.points.len() {
        let mut own = at(m.points[n]);
        own.sort_unstable();
        own.dedup();
        m.hold(n as u32, &own);
    }
}

/// What the cuts of the quarter hold.
fn cut(p: DVec3) -> Vec<usize> {
    let mut out = Vec::new();
    if p.y.abs() < 1e-9 {
        out.extend([Y, TURN_X, TURN_Z]);
    }
    if p.x.abs() < 1e-9 {
        out.extend([X, TURN_Y, TURN_Z]);
    }
    out
}

fn from_outside(m: &Model) -> Vec<Load> {
    let one = |shell| Load::Pressure {
        shell,
        pressure: -1.0,
    };
    (0..m.shells.len()).map(one).collect()
}

/// `3 E I / R³` with `E / (1 - nu²)`: 0.4615 MPa for a wall of 2, and not the
/// 0.6154 of a pressure that keeps its direction.
#[test]
fn a_long_tube_buckles_in_two_waves() {
    let mut m = quarter(5.0, 2.0, [32, 1]);
    // No strain along the tube.
    hold(&mut m, |p| [cut(p), vec![Z, TURN_X, TURN_Y]].concat());
    let b = m.buckle(&from_outside(&m), 1, &|| false).unwrap();
    let want = YOUNG / (1.0 - POISSON * POISSON) * 8.0 / 4.0 / 100f64.powi(3);
    println!("{} for {want}", b.modes[0].factor);
    assert!((b.modes[0].factor / want - 1.0).abs() < 0.02);
    assert!(!b.keeps);
}

/// A closed tube whose ends stay round but may turn and come closer, pressed
/// all round and on its ends (von Mises 1929, as Windenburg and Trilling 1934
/// give it): it gives way in four waves, and with `l = pi R / L`
/// `p = E t / R / (n² - 1 + l² / 2) (1 / (n² / l² + 1)²
/// + t² / (12 R² (1 - nu²)) (n² - 1 + l²)²)`. Half its length is computed.
#[test]
fn a_closed_tube_between_stiff_ends_buckles_in_four_waves() {
    let (length, t) = (300.0, 2.0);
    let mut m = quarter(0.5 * length, t, [32, 24]);
    hold(&mut m, |p| {
        let mut out = cut(p);
        if p.z == 0.0 {
            out.extend([X, Y]);
        }
        if (p.z - 0.5 * length).abs() < 1e-9 {
            out.extend([Z, TURN_X, TURN_Y]);
        }
        out
    });
    let mut loads = from_outside(&m);
    // The pressure on the end, on its rim.
    let rim = DVec3::Z * 50.0;
    loads.extend((0..32).map(|i| Load::OnEdge {
        shell: i,
        ends: [i as u32, i as u32 + 1],
        force: [rim; 2],
    }));
    let b = m.buckle(&loads, 1, &|| false).unwrap();
    let l2 = (PI * 100.0 / length).powi(2);
    let wall = t * t / (12.0 * 1e4 * (1.0 - POISSON * POISSON));
    let of = |n: f64| {
        let n2 = n * n;
        let bent = wall * (n2 - 1.0 + l2).powi(2);
        YOUNG * t / 100.0 / (n2 - 1.0 + 0.5 * l2) * ((n2 / l2 + 1.0).powi(-2) + bent)
    };
    // The quarter knows even numbers of waves only.
    let want = of(4.0);
    assert!(want < of(2.0) && want < of(6.0));
    println!("{} for {want}", b.modes[0].factor);
    assert!((b.modes[0].factor / want - 1.0).abs() < 0.06);
    assert!(!b.keeps);
}

/// On a flat wall held at its edges it hardly counts whether a pressure across
/// it turns with it.
#[test]
fn a_pressure_across_a_flat_wall_changes_little() {
    let layers = Layers::even(2.0, Ply::even(YOUNG, POISSON, 0.0));
    let mut m = plate(12, Cells::Quads, layers, 0.0).unwrap();
    let side = 200.0;
    let on = |a: f64, b: f64| (a - b).abs() < 1e-9;
    m.hold_where(|p| on(p.x, 0.0), &[X]);
    m.hold_where(|p| on(p.x, 0.0) && on(p.y, 0.0), &[Y]);
    let mut loads: Vec<Load> = (m.points.iter().enumerate())
        .filter(|(_, p)| on(p.x, side))
        .map(|(n, p)| Load::Force {
            place: Place::Point(n as u32),
            force: DVec3::NEG_X
                * if on(p.y, 0.0) || on(p.y, side) {
                    0.5
                } else {
                    1.0
                },
            moment: DVec3::ZERO,
        })
        .collect();
    let edges = loads.len();
    loads.extend((0..m.shells.len()).map(|shell| Load::Pressure {
        shell,
        pressure: 5e-4,
    }));
    let turned = m.buckle(&loads, 1, &|| false).unwrap();
    loads.truncate(edges);
    loads.extend((0..m.shells.len()).map(|shell| Load::OnShell {
        shell,
        force: DVec3::Z * 5e-4,
    }));
    let still = m.buckle(&loads, 1, &|| false).unwrap();
    let (a, b) = (turned.modes[0].factor, still.modes[0].factor);
    println!("{a} for {b}");
    assert!((a / b - 1.0).abs() < 2e-3);
}
