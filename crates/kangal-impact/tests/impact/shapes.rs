// SPDX-License-Identifier: AGPL-3.0-or-later
//! Bodies of bricks, wedges and pyramids beside tetrahedra.

use crate::parts::{balanced, elastic, flowing, follow, near, node, DENSITY, SOUND};
use kangal_field::generate::{box_mixed, linspace, Cell};
use kangal_field::Mesh;
use kangal_impact::{Body, Ending, Hold, NodeRef, Settings, Spin, Study};
use kangal_response::Curve;

const ROW: [Cell; 4] = [Cell::Wedges, Cell::Brick, Cell::Joint, Cell::Tets];

/// A bar along x from 0, with the shape `cell` gives for each place along it.
fn bar(length: f64, side: f64, cells: [usize; 2], cell: impl Fn(usize) -> Cell) -> Mesh {
    let across = linspace(0.0, side, cells[1]);
    let along = linspace(0.0, length, cells[0]);
    box_mixed(&along, &across, &across, |[i, _, _]| cell(i))
}

/// The front `rho c v` of `a_wave_runs_along_a_bar`, in bricks, in wedges and
/// through a bar whose shapes change on the way.
#[test]
fn a_wave_runs_through_every_shape() {
    let kinds: [fn(usize) -> Cell; 3] = [
        |_| Cell::Brick,
        |_| Cell::Wedges,
        |i| match i {
            0..=30 => Cell::Wedges,
            31..=60 => Cell::Brick,
            61 => Cell::Joint,
            _ => Cell::Tets,
        },
    ];
    for kind in kinds {
        let mesh = bar(100.0, 5.0, [100, 4], kind);
        let pushed = mesh.node_sets["x0"].clone();
        let watched = node(&mesh, [40.0, 2.5, 2.5]);
        let mut study = Study::new(
            vec![Body::new("bar", mesh, elastic(0.0), DENSITY)],
            Settings::until(1.8e-5),
        );
        study.curves.push(Curve::constant(1000.0));
        study.watched.push(NodeRef {
            body: 0,
            node: watched,
        });
        study.holds.extend(pushed.into_iter().map(|node| Hold {
            body: 0,
            node,
            direction: [1.0, 0.0, 0.0],
            speed: Some(0),
        }));
        let out = follow(&study);
        assert_eq!(out.ending, Ending::Complete);
        let passed = out.history.iter().find(|h| h.watched[0][1][0] > 500.0);
        near(passed.expect("it passes").time, 40.0 / SOUND, 0.04);
        let last = &out.history[out.history.len() - 1];
        near(last.watched[0][1][0], 1000.0, 0.03);
        let end = &out.frames[out.frames.len() - 1].bodies[0];
        near(end.stress[watched as usize][0], -40.0, 0.04);
        balanced(&out, 0.01);
    }
}

/// A free body of all shapes that turns keeps its energy and its momentum,
/// and stays without stress but for the pull of its own weight.
#[test]
fn a_turning_bar_of_all_shapes_stays_as_it_is() {
    for parabolic in [false, true] {
        let mut mesh = bar(8.0, 4.0, [4, 2], |i| ROW[i]);
        if parabolic {
            mesh = mesh.to_parabolic();
        }
        let speed = 2000.0;
        let mut body = Body::new("bar", mesh, elastic(0.3), DENSITY);
        body.spin = Some(Spin {
            point: [4.0, 2.0, 2.0],
            speed: [speed, 0.0, 0.0],
        });
        let turn = std::f64::consts::TAU / speed;
        let out = follow(&Study::new(vec![body], Settings::until(0.25 * turn)));
        assert_eq!(out.ending, Ending::Complete);
        balanced(&out, 1e-3);
        let (start, last) = (&out.history[0], &out.history[out.history.len() - 1]);
        near(last.energies.kinetic, start.energies.kinetic, 1e-3);
        assert!(last.stress.value < 2.0, "{}", last.stress.value);
    }
}

/// A bar is pulled at one end until all of it flows: the stress is that of
/// the curve, whatever the shape, and nothing is made or lost.
#[test]
fn a_bar_of_all_shapes_flows_at_the_stress_of_its_curve() {
    let mesh = bar(8.0, 4.0, [4, 2], |i| ROW[i]);
    let far = mesh.node_sets["x1"].clone();
    let body = Body::new("bar", mesh, flowing(300.0), DENSITY);
    let rate = 2000.0;
    let mut study = Study::new(vec![body], Settings::until(8e-5));
    assert!(study.hold_set(0, "x0", [true, false, false]));
    assert!(study.hold_set(0, "x1", [true, false, false]));
    study.curves.push(Curve::constant(rate));
    for hold in &mut study.holds {
        if far.contains(&hold.node) {
            hold.speed = Some(0);
        }
    }
    let out = follow(&study);
    assert_eq!(out.ending, Ending::Complete);
    // The true strain less the elastic part; the curve rises by 100 MPa for 1.
    let strain = (1.0 + rate * 8e-5 / 8.0f64).ln();
    let want = 300.0 + 100.0 * (strain - 300.0 / crate::parts::YOUNG);
    let last = &out.frames[out.frames.len() - 1].bodies[0];
    let middle = last.stress.iter().map(|s| s[0]).sum::<f64>() / last.stress.len() as f64;
    near(middle, want, 0.03);
    balanced(&out, 0.02);
}

/// A load on a side with four corners that is there, and one that is not.
#[test]
fn a_pressure_acts_on_the_sides_of_bricks() {
    let mesh = bar(8.0, 4.0, [2, 1], |_| Cell::Brick);
    let side = mesh.outer_faces().into_iter().find(|&(e, f)| {
        let nodes = mesh.face_nodes(e as usize, f as usize).expect("a side");
        nodes.iter().all(|n| mesh.nodes[*n as usize][0] < 1e-9)
    });
    let with = |face: (u32, u8)| {
        let body = Body::new("bar", mesh.clone(), elastic(0.3), DENSITY);
        let mut study = Study::new(vec![body], Settings::until(1e-5));
        study.curves.push(Curve::constant(1.0));
        study.loads.push(kangal_impact::Load::Pressure {
            body: 0,
            faces: vec![face],
            value: 10.0,
            curve: 0,
        });
        study
    };
    let out = follow(&with(side.expect("the end of the bar")));
    // Force times time: 10 MPa on 16 mm².
    let last = &out.history[out.history.len() - 1];
    near(last.momentum[0], 160.0 * 1e-5, 0.01);
    let mut watch = kangal_impact::Watch {
        progress: &mut |_| true,
        stopped: &|| false,
    };
    assert!(kangal_impact::run(&with((0, 6)), &mut watch).is_err());
}
