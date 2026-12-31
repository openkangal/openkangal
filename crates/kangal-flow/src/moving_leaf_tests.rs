// SPDX-License-Identifier: AGPL-3.0-or-later
//! A soft leaf behind a rod in a channel, steady, against published numbers: the first
//! case of S. Turek and J. Hron, "Proposal for numerical benchmarking of fluid-structure
//! interaction between an elastic object and laminar incompressible flow", 2006.
//!
//! The leaf is a beam here: it is 17 times as long as thick and bends by a four hundredth
//! of its length.

use super::Agreement;
use crate::region::Nearest;
use crate::walls::{Block, Joined, Rod};
use crate::{
    build, solve, Case, Condition, Entering, Fineness, Flow, Fluid, Mesh, Options, Place, Room,
    Start, Velocity, Wall, Walls, Watch,
};
use glam::DVec3;
use std::sync::Arc;

const HIGH: f64 = 0.41;
const DEEP: f64 = 0.02;
const ROD: f64 = 0.05;
/// Both lie a little below the middle of the channel.
const MIDDLE: f64 = 0.2;
const ROOT: f64 = 0.248_99;
const TIP: f64 = 0.6;
const THICK: f64 = 0.02;
/// Stations along the leaf.
const PARTS: usize = 40;

/// The height of the middle line above where it was drawn, at even stations.
fn at(w: &[f64], x: f64) -> f64 {
    let s = ((x - ROOT) / (TIP - ROOT) * (PARTS - 1) as f64).clamp(0.0, (PARTS - 1) as f64);
    let i = (s as usize).min(PARTS - 2);
    let t = s - i as f64;
    w[i] * (1.0 - t) + w[i + 1] * t
}

struct Leaf(Vec<f64>);

impl Walls for Leaf {
    fn nearest(&self, p: DVec3) -> Nearest {
        // It hardly slopes: across it lies as when it was straight.
        let straight = Block {
            low: DVec3::new(ROOT - 0.02, MIDDLE - 0.5 * THICK, -1.0),
            high: DVec3::new(TIP, MIDDLE + 0.5 * THICK, 1.0),
            face: 1,
        };
        let own = straight.nearest(p - DVec3::Y * at(&self.0, p.x));
        Nearest {
            point: own.point + DVec3::Y * at(&self.0, own.point.x),
            ..own
        }
    }

    fn bounds(&self) -> (DVec3, DVec3) {
        (
            DVec3::new(ROOT, MIDDLE - THICK, -1.0),
            DVec3::new(TIP, MIDDLE + THICK, 1.0),
        )
    }
}

fn cells(w: &[f64], size: f64) -> Arc<Mesh> {
    let rod = Rod {
        through: DVec3::new(0.2, MIDDLE, 0.0),
        along: DVec3::Z,
        radius: ROD,
        face: 0,
    };
    let walls = Joined(vec![Box::new(rod), Box::new(Leaf(w.to_vec()))]);
    let room = Room::Box {
        low: DVec3::ZERO,
        high: DVec3::new(2.5, HIGH, DEEP),
        openings: Vec::new(),
        repeats: [false; 3],
    };
    let fine = Fineness {
        size: DVec3::new(size, size, DEEP),
        ..Fineness::even(size)
    };
    let made = build(&walls, &room, &fine, &|| false).unwrap_or_else(|e| panic!("{e}"));
    Arc::new(made.mesh)
}

/// The deflection under the flow, by the influence of each force on a held beam.
fn bends(flow: &Flow) -> Vec<f64> {
    const YOUNG: f64 = 1.4e6;
    const POISSON: f64 = 0.4;
    let stiff = YOUNG / (1.0 - POISSON * POISSON) * THICK.powi(3) / 12.0 * DEEP;
    let mut out = vec![0.0; PARTS];
    for piece in flow.walls.iter().filter(|p| p.place == Place::Wall(1)) {
        let f = piece.area * piece.pressure + piece.shear * piece.area.length();
        let a = piece.centre.x - ROOT;
        let turn = -(piece.centre.y - MIDDLE) * f.x;
        for (i, w) in out.iter_mut().enumerate() {
            let x = (TIP - ROOT) * i as f64 / (PARTS - 1) as f64;
            *w += match x < a {
                true => f.y * x * x * (3.0 * a - x) / 6.0 + turn * x * x / 2.0,
                false => f.y * a * a * (3.0 * x - a) / 6.0 + turn * a * (2.0 * x - a) / 2.0,
            } / stiff;
        }
    }
    out
}

#[test]
#[ignore = "long: several steady flows of 40 000 cells"]
fn a_leaf_behind_a_rod_bends_as_published() {
    // A long channel lies before it; the mean speed is 0.2 m/s.
    let comes = |p: DVec3| DVec3::X * (1.2 * p.y * (HIGH - p.y) / (HIGH * HIGH));
    let still = || Condition::Wall(Wall::default());
    let fluid = Fluid {
        density: 1000.0,
        viscosity: 1.0,
        ..Fluid::WATER
    };
    let case = Case::new(fluid)
        .with(
            Place::Side(0),
            Condition::Velocity(Velocity::Field(Arc::new(comes)), Entering::default()),
        )
        .with(
            Place::Side(1),
            Condition::Pressure(0.0, Entering::default()),
        )
        .with(Place::Side(2), still())
        .with(Place::Side(3), still())
        .with(Place::Side(4), Condition::Symmetry)
        .with(Place::Side(5), Condition::Symmetry);
    let run = |mesh: &Mesh, start: Option<Start>| {
        let options = Options {
            rounds: 3000,
            tolerance: 1e-6,
            start,
            ..Options::default()
        };
        let mut watch = Watch {
            stopped: &|| false,
            round: &mut |_| {},
        };
        solve(mesh, &case, &options, &mut watch).unwrap()
    };
    let size = 0.005;
    let mut agree = Agreement::new(0.7);
    let mut w = vec![0.0; PARTS];
    let mut mesh = cells(&w, size);
    let mut flow = run(&mesh, None);
    let mut rounds = 0;
    let (tip, force) = loop {
        let wants = bends(&flow);
        let left = (wants.iter().zip(&w)).fold(0.0f64, |m, (a, b)| m.max((a - b).abs()));
        let force = flow
            .force(|p| matches!(p, Place::Wall(_)), DVec3::ZERO)
            .total()
            / DEEP;
        let tip = wants[PARTS - 1];
        println!("{rounds}: tip {tip:e} m, left {left:e}, force {force} N/m");
        rounds += 1;
        if left < 1e-3 * tip.abs() || rounds > 12 {
            break (tip, force);
        }
        w = agree.next(&w, &wants);
        let next = cells(&w, size);
        let start = flow.as_start_on(&mesh, &next);
        flow = run(&next, Some(start));
        mesh = next;
    };
    assert!(rounds < 12);
    let near = |what: &str, got: f64, want: f64, within: f64| {
        assert!(
            (got / want - 1.0).abs() < within,
            "{what}: {got} for {want}"
        );
    };
    near("drag", force.x, 14.295, 0.03);
    near("lift", force.y, 0.7638, 0.1);
    near("tip", tip, 0.8209e-3, 0.08);
}
