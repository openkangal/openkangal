// SPDX-License-Identifier: AGPL-3.0-or-later
//! The states of an impact as fields of all bodies together.

use super::super::fields::field;
use super::super::linear::Shape;
use super::super::statics::add_skin;
use super::{ImpactResult, ImpactStep};
use crate::compute::vectors;
use crate::parted::only;
use crate::Meshed;
use kangal_field::Mesh;
use kangal_impact::{Frame, Outcome};

pub(super) fn results(meshed: &[&Meshed], out: Outcome, notes: Vec<String>) -> ImpactResult {
    let shape = Shape::of(meshed);
    let steps: Vec<ImpactStep> = out.frames.iter().map(|f| step(meshed, &shape, f)).collect();
    let mut largest = Vec::with_capacity(shape.nodes.len());
    for (b, m) in meshed.iter().enumerate() {
        let elements = m.mesh.elements().map(|(_, _, own)| own);
        largest.extend(out.most_at_nodes(b, m.mesh.nodes.len(), elements));
    }
    let last = steps.last().map(|s| &s.field);
    let mut most = field(
        &shape,
        last.map(|f| f.displacement.clone()).unwrap_or_default(),
        last.map(|f| f.stress.clone()).unwrap_or_default(),
        largest,
    );
    if let Some(last) = last {
        most.skin.clone_from(&last.skin);
    }
    ImpactResult {
        verdict: out.verdict(),
        balance: out.balance(),
        history: out.history,
        steps,
        most,
        largest: out.largest,
        ending: out.ending,
        bodies: shape.bodies,
        links: Vec::new(),
        count: out.steps,
        joints: Vec::new(),
        fastened: super::Fastened::default(),
        rooms: Vec::new(),
        warnings: Vec::new(),
        notes,
    }
}

fn step(meshed: &[&Meshed], shape: &Shape, frame: &Frame) -> ImpactStep {
    let (mut displacement, mut velocity, mut stress) = (Vec::new(), Vec::new(), Vec::new());
    let (mut plastic_strain, mut whole) = (Vec::new(), Vec::new());
    for own in &frame.bodies {
        displacement.extend(vectors(&own.displacement));
        velocity.extend(vectors(&own.velocity));
        stress.extend_from_slice(&own.stress);
        plastic_strain.extend_from_slice(&own.plastic_strain);
        whole.extend_from_slice(&own.whole);
    }
    let mises = stress.iter().map(kangal_fe::von_mises).collect();
    let mut all = field(shape, displacement, stress, mises);
    if whole.iter().any(|w| !w) {
        all.skin.clear();
        for ((m, body), range) in meshed.iter().zip(&frame.bodies).zip(&shape.bodies) {
            let left = remaining(&m.mesh, &body.whole);
            add_skin(&mut all.skin, &left, range.nodes.start);
        }
    }
    ImpactStep {
        time: frame.time,
        field: all,
        velocity,
        plastic_strain,
        whole,
    }
}

/// The mesh without its broken elements, all nodes kept.
fn remaining(mesh: &Mesh, whole: &[bool]) -> Mesh {
    Mesh {
        nodes: mesh.nodes.clone(),
        blocks: only(mesh, whole),
        ..Mesh::default()
    }
}
