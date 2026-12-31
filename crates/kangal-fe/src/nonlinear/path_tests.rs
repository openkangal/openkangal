// SPDX-License-Identifier: AGPL-3.0-or-later
//! The way beyond the largest load.

use super::test_parts::*;
use super::{Follow, HistoryPoint, Keep, Stage, Study};
use crate::coupling::Model;
use kangal_field::Mesh;

pub const LENGTH: f64 = 100.0;
pub const RISE: f64 = 10.0;

/// One of the two bars of a flat roof, hinged along the middle of its ends;
/// the ridge moves up and down only.
pub fn roof(ridge: impl Fn(&mut crate::Problem, u32)) -> (Model, u32) {
    let (sin, cos) = (RISE / LENGTH, (1.0 - (RISE / LENGTH).powi(2)).sqrt());
    let turned = |p: [f64; 3]| {
        let y = p[1] - 4.0;
        [cos * p[0] - sin * y, sin * p[0] + cos * y, p[2]]
    };
    let mesh = block([LENGTH, 8.0, 4.0], [16, 2, 1], true, turned);
    let line = |mesh: &Mesh, x: f64, y: f64| -> Vec<u32> {
        let on = |p: &[f64; 3]| (p[0] - x).hypot(p[1] - y) < 1e-6;
        let all = (0u32..).zip(&mesh.nodes);
        all.filter(|n| on(n.1)).map(|n| n.0).collect()
    };
    let mut problem = empty();
    for n in line(&mesh, 0.0, 0.0) {
        pin(&mut problem, n, 0);
        pin(&mut problem, n, 1);
    }
    hold(&mut problem, &mesh, "z0", 2, 0.0);
    let top = line(&mesh, cos * LENGTH, RISE);
    assert_eq!(top.len(), 3);
    for &n in &top {
        pin(&mut problem, n, 0);
        ridge(&mut problem, n);
    }
    (one(mesh, problem), top[0])
}

fn along(history: &[HistoryPoint], down: f64, value: impl Fn(&HistoryPoint) -> f64) -> f64 {
    let at = |h: &HistoryPoint| -h.watched[0][1];
    let after = history.iter().position(|h| at(h) >= down).unwrap();
    let (a, b) = (&history[after - 1], &history[after]);
    let part = (down - at(a)) / (at(b) - at(a));
    value(a) + part * (value(b) - value(a))
}

/// A flat roof snaps through: found with the load, and once more by moving
/// the ridge, which needs no such way.
#[test]
fn a_flat_roof_snaps_through() {
    let force = 4_000.0;
    let (model, top) = roof(|p, n| {
        p.loads.push(crate::Load::Nodal {
            node: n,
            force: [0.0, -force / 3.0, 0.0],
        })
    });
    let mut study = Study {
        large: true,
        ..Study::new(&model, vec![steel()])
    };
    study.watched.push(super::NodeRef { body: 0, node: top });
    let how = Follow {
        down_to: -5.0,
        steps: 80,
        largest: 1.0,
    };
    study.stages = vec![Stage::all("Snow", 1, 1.0).following(how)];
    let found = compute(&study);
    let load = |h: &HistoryPoint| force * h.loads[0];

    let (moved, top) = roof(|p, n| {
        pin(p, n, 1);
        p.restraints.last_mut().unwrap().value = -1.7 * RISE;
    });
    let mut study = Study {
        large: true,
        ..Study::new(&moved, vec![steel()])
    };
    study.control.first = 0.03;
    study.control.largest = 0.03;
    study.keep = Keep::All;
    study.watched.push(super::NodeRef { body: 0, node: top });
    let led = compute(&study);
    let mesh = &led.meshes[0];
    let ridge: Vec<usize> = (0..mesh.nodes.len())
        .filter(|&n| {
            let (p, q) = (mesh.nodes[n], mesh.nodes[top as usize]);
            (p[0] - q[0]).hypot(p[1] - q[1]) < 1e-6
        })
        .collect();
    for kept in &led.kept {
        let reaction = &kept.bodies[0].reaction;
        let pushed: f64 = ridge.iter().map(|n| -reaction[3 * n + 1]).sum();
        let down = -led.history[kept.history].watched[0][1];
        if down > 0.5 {
            let same = along(&found.history, down, load);
            let most = force * 0.35;
            assert!(
                (same - pushed).abs() < 0.02 * most,
                "at {down}: {same}, {pushed}"
            );
        }
    }

    // Up to the flat place: turned over, the bars are pulled and the load
    // climbs again without end.
    let down = |h: &HistoryPoint| -h.watched[0][1];
    let before = found.history.iter().filter(|h| down(h) < RISE);
    let (peak, at) = before.fold((0.0, 0.0), |m: (f64, f64), h| {
        if load(h) > m.0 {
            (load(h), down(h))
        } else {
            m
        }
    });
    let end = found.history.last().unwrap();
    // The hinges are lines, about which a solid bar gives a little more than
    // one that carries evenly. How much is taken from the small push of the
    // linear solution, which knows nothing of the way.
    let small = model.solve().unwrap();
    let sinks = -small.bodies[0].solution.displacement[3 * top as usize + 1];
    let stiff = force / sinks * (LENGTH / RISE).powi(2);
    let even = YOUNG * 32.0 / LENGTH;
    println!("stiffness of the bar over E A / l: {:.4}", stiff / even);
    assert!(stiff < even && stiff > 0.8 * even);
    // Two bars that only get shorter: N = k l0 ln(l / l0), over the length
    // the log strain works on.
    let bar = |down: f64| {
        let base = LENGTH * LENGTH - RISE * RISE;
        let l = (base + (RISE - down).powi(2)).sqrt();
        stiff * LENGTH * (LENGTH / l).ln() * (RISE - down) / l * LENGTH / l
    };
    let want = (0..200).map(|i| bar(0.05 * i as f64)).fold(0.0, f64::max);
    println!(
        "peak {peak:.1} at {at:.2}, of bars alone {want:.1}, {} steps to {:.2} with {:.1}, bars {:.1}",
        found.history.len(),
        down(end),
        load(end),
        bar(down(end))
    );
    close(peak, want, 0.05, "peak");
    // It falls, passes the flat place without load and pulls down there.
    close(
        along(&found.history, 4.2, load),
        bar(4.2),
        0.05,
        "near the peak",
    );
    assert!(along(&found.history, RISE, load).abs() < 0.02 * peak);
    close(along(&found.history, 15.0, load), bar(15.0), 0.05, "beyond");
}
