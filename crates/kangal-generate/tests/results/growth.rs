// SPDX-License-Identifier: AGPL-3.0-or-later
//! Surfaces with even stress.

use crate::never;
use glam::DVec3;
use kangal_generate::{grow, Aim, Growth};
use kangal_topology::elastic::stiffness::plane_stress;
use kangal_topology::elastic::{Force, Model};
use kangal_voxel::{Dense, Frame};

fn part(moves: bool) -> f32 {
    f32::from(u8::from(moves))
}

fn sheet(wide: usize, high: usize) -> Model {
    let mut model = Model::new(Frame {
        origin: DVec3::ZERO,
        cell: 1.0,
        dims: [wide, high, 1],
    });
    model.hold_plane();
    model
}

/// A tension on a side of the sheet: `pick` its nodes, `ends` those that
/// belong to one voxel only.
fn pull(
    model: &Model,
    pick: impl Fn(DVec3) -> bool,
    end: impl Fn(DVec3) -> bool,
    total: DVec3,
) -> Force {
    let nodes = model.nodes_where(pick);
    let part = |n: usize| if end(model.node(n)) { 0.5 } else { 1.0 };
    let whole: f64 = nodes.iter().map(|n| part(*n)).sum();
    Force {
        on: nodes
            .iter()
            .map(|n| (*n, total * (part(*n) / whole)))
            .collect(),
    }
}

/// A hole in a plate pulled twice as much along x as along y. The stress
/// around a hole in a wide plate is even when it is an ellipse whose axes
/// are as the stresses, 2 to 1, and is then their sum, 3 (Cherepanov 1974);
/// around the round hole it goes from 1 to 5.
#[test]
fn a_hole_grows_into_the_ellipse_of_even_stress() {
    let side = 90;
    let far = side as f64;
    let mut model = sheet(side, side);
    // A quarter of the plate.
    model.hold_where(|p| p.x == 0.0, [true, false, false]);
    model.hold_where(|p| p.y == 0.0, [false, true, false]);
    let x = pull(
        &model,
        |p| p.x == far,
        |p| p.y == 0.0 || p.y == far,
        DVec3::X * 2.0 * far,
    );
    let y = pull(
        &model,
        |p| p.y == far,
        |p| p.x == 0.0 || p.x == far,
        DVec3::Y * far,
    );
    let mut load = x;
    load.on.extend(y.on);
    let radius = 16.0;
    let distance = Dense::of(model.frame, |p| (radius - p.x.hypot(p.y)) as f32).unwrap();
    let growth = Growth {
        moving: (0..model.frame.len())
            .map(|e| model.frame.centre(model.frame.cube(e)).length() < 45.0)
            .map(part)
            .collect(),
        material: plane_stress(1000.0, 0.3),
        loads: vec![load],
        aim: Aim::Even,
        within: None,
        reach: [14.0, 14.0],
        radius: 2.0,
        rounds: 60,
        model,
    };
    let grown = grow(&growth, &distance, &mut |_| {}, &never).unwrap();
    // Where the edge crosses the two axes.
    let cross = |along: usize| {
        let at = |n: usize| if along == 0 { [n, 0, 0] } else { [0, n, 0] };
        let n = (0..side - 1)
            .find(|n| grown.distance.get(at(*n)) > 0.0 && grown.distance.get(at(n + 1)) <= 0.0);
        let n = n.expect("the edge crosses the axis");
        let (a, b) = (grown.distance.get(at(n)), grown.distance.get(at(n + 1)));
        n as f64 + 0.5 + f64::from(a / (a - b))
    };
    let (a, b) = (cross(0), cross(1));
    let (first, last) = (grown.rounds[0], grown.rounds[grown.rounds.len() - 1]);
    let best = grown
        .rounds
        .iter()
        .map(|r| r.largest)
        .fold(f64::INFINITY, f64::min);
    println!(
        "axes {a} and {b}: {}; {first:?} to {last:?}, best {best}",
        a / b
    );
    assert!((a / b - 2.0).abs() < 0.2, "{}", a / b);
    assert!((a * b / (radius * radius) - 1.0).abs() < 0.08);
    assert!(best < 0.75 * first.largest);
    assert!(best / last.mean < 1.2);
}

/// The shoulder of a stepped bar: its fillet grows until the peak is gone.
#[test]
fn a_shoulder_grows_a_fillet_without_a_peak() {
    let (wide, high) = (100usize, 40usize);
    let mut model = sheet(wide, high);
    model.hold_where(|p| p.x == 0.0, [true, false, false]);
    model.hold_where(|p| p.y == 0.0, [false, true, false]);
    // Half the bar: 30 high up to x = 50, then 15.
    let end = |p: DVec3| p.x == wide as f64 && p.y <= 15.0;
    let load = pull(&model, end, |p| p.y == 0.0 || p.y == 15.0, DVec3::X * 15.0);
    let bar = |p: DVec3| {
        let thick = DVec3::new(p.x - 50.0, p.y - 30.0, 0.0);
        let low = p.y - 15.0;
        let high = if thick.max_element() < 0.0 || thick.x.min(thick.y) < 0.0 {
            thick.x.max(thick.y)
        } else {
            thick.x.hypot(thick.y)
        };
        low.min(high)
    };
    let distance = Dense::of(model.frame, |p| bar(p) as f32).unwrap();
    let growth = Growth {
        moving: (0..model.frame.len())
            .map(|e| {
                let p = model.frame.centre(model.frame.cube(e));
                (46.0..85.0).contains(&p.x) && p.y > 11.0 && p.y < 28.0
            })
            .map(part)
            .collect(),
        material: plane_stress(1000.0, 0.3),
        loads: vec![load],
        aim: Aim::Stress(1.05),
        within: None,
        // Only outwards: the bar keeps its thickness.
        reach: [0.0, 12.0],
        radius: 2.0,
        rounds: 80,
        model,
    };
    let grown = grow(&growth, &distance, &mut |_| {}, &never).unwrap();
    let (first, last) = (grown.rounds[0], grown.rounds[grown.rounds.len() - 1]);
    println!("{first:?} to {last:?}");
    assert!(
        first.largest > 1.4 && last.largest < 1.2,
        "{} to {}",
        first.largest,
        last.largest
    );
    // The thin part away from the shoulder is as it was.
    let thin = grown.distance.get([95, 14, 0]);
    assert!((f64::from(thin) + 0.5).abs() < 0.1, "{thin}");
    assert!(last.volume > first.volume && last.volume < 1.06 * first.volume);
}
