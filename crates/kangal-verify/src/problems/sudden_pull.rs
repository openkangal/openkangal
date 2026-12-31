// SPDX-License-Identifier: AGPL-3.0-or-later
//! A bar held at one end is pulled at the other from one moment on. The end
//! moves evenly until the wave has come back, `2 L / c`: then it is twice as
//! far away as under the same force at rest. Followed with equations in
//! every step.

use super::with_steel;
use crate::engine::{DENSITY, YOUNG};
use crate::impact::bar;
use crate::{Check, Input, Method, Physics, Problem, Run, Source, Status, VerifyError};
use kangal_fe::coupling::Model;
use kangal_fe::nonlinear::motion::{run, Motion};
use kangal_fe::nonlinear::{Law, NodeRef, Study, Watch};
use kangal_fe::{Load, Material};
use kangal_impact::hand;

const LENGTH: f64 = 100.0;
const SIDE: f64 = 10.0;
/// N.
const FORCE: f64 = 10_000.0;

pub fn problem() -> Problem {
    let there = hand::bar_contact_time(YOUNG, DENSITY, LENGTH);
    let rest = FORCE * LENGTH / (YOUNG * SIDE * SIDE);
    Problem {
        id: "sudden-pull",
        title: "Bar pulled at once",
        physics: Physics::Impact,
        about: "A bar held at one end is suddenly pulled at the other.",
        source: Source::ClosedForm("wave along a slender bar"),
        inputs: with_steel(vec![
            Input::new("length", LENGTH, "mm"),
            Input::new("side of the section", SIDE, "mm"),
            Input::new("force", FORCE, "N"),
            Input::new("density", DENSITY, "t/mm³"),
        ]),
        checks: vec![
            Check::exact("largest stretch", "mm", 2.0 * rest, 0.02),
            Check::exact("time to half of it", "s", 0.5 * there, 0.02),
            Check::theory("energy found over that brought in", "", 1.0, 0.03),
        ],
        status: Status::Solved(Method {
            sizes: &[10.0, 5.0, 3.334],
            judged_from: 0,
            solve,
        }),
    }
}

fn solve(size: f64) -> Result<Run, VerifyError> {
    let mesh = bar(0.0, LENGTH, SIDE, size).to_tet10();
    let mut problem = kangal_fe::Problem::new(Material { e: YOUNG, nu: 0.0 });
    problem.restrain_set(&mesh, "x0", [true; 3], 0.0)?;
    let end = &mesh.node_sets["x1"];
    // Evenly over the section: a third of each face at the middles of edges.
    let weights = even(&mesh, end);
    let force = |w: f64| [FORCE * w, 0.0, 0.0];
    let loads = end.iter().zip(&weights);
    (problem.loads).extend(loads.map(|(&node, w)| Load::Nodal {
        node,
        force: force(*w),
    }));
    let (elements, nodes) = (mesh.element_count(), mesh.nodes.len());
    let node = end[0];
    let mut model = Model::default();
    model.body("Bar", mesh, problem);
    let law = Law::Elastic {
        young: YOUNG,
        poisson: 0.0,
    };
    let mut study = Study::new(&model, vec![law]);
    study.stages.clear();
    study.watched.push(NodeRef { body: 0, node });
    let there = hand::bar_contact_time(YOUNG, DENSITY, LENGTH);
    let mut motion = Motion::until(1.3 * there, vec![DENSITY]);
    motion.loads = vec![vec![[0.0, 1.0]]];
    motion.longest = Some(0.2 * size / hand::bar_wave(YOUNG, DENSITY));
    motion.frames = 1;
    let mut watch = Watch {
        progress: &mut |_| true,
        stopped: &|| false,
        memory: usize::MAX,
    };
    let out = run(&study, &motion, &mut watch).map_err(|e| VerifyError::Engine(e.to_string()))?;
    let history = &out.outcome.history;
    let at = |i: usize| history[out.points[i].history].watched[0][0];
    let most = (0..out.points.len()).map(at).fold(0.0, f64::max);
    let half = FORCE * LENGTH / (YOUNG * SIDE * SIDE);
    let next = (1..out.points.len()).find(|&i| at(i) >= half);
    let i = next.ok_or(VerifyError::NothingToMeasure("the stretched bar"))?;
    let part = (half - at(i - 1)) / (at(i) - at(i - 1));
    let time = out.points[i - 1].time + part * out.points[i].step;
    Ok(Run {
        elements,
        nodes,
        values: vec![most, time, 1.0 - out.lost()],
    })
}

/// The part of an even force on the end that each of its nodes takes: only
/// the middles of the edges of parabolic faces do.
fn even(mesh: &kangal_field::Mesh, nodes: &[u32]) -> Vec<f64> {
    let mut parts = vec![0.0; mesh.nodes.len()];
    let block = &mesh.blocks[0];
    let mut faces = 0.0;
    for (e, f) in mesh.boundary_faces(0) {
        let own = block.element(e);
        let [a, b, c] = kangal_field::TET_FACES[f];
        if ![a, b, c].iter().all(|&i| nodes.contains(&own[i])) {
            continue;
        }
        faces += 1.0;
        for (a, b) in [(a, b), (b, c), (c, a)] {
            parts[own[kangal_field::edge_node(a, b)] as usize] += 1.0 / 3.0;
        }
    }
    nodes.iter().map(|&n| parts[n as usize] / faces).collect()
}
