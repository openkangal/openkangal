// SPDX-License-Identifier: AGPL-3.0-or-later
//! A lattice result as beams, for file formats that know them.

use super::{display, Made};
use kangal_implicit::{Limits, NodeId, Tape};
use kangal_mesh::Quality;

/// A lattice result as beams for 3MF (its Beam Lattice extension): the
/// struts of the lattice clipped to the body it fills (to the middle of
/// the skin when there is one, so the beams reach into it), a radius at
/// each end from the radius field, and the skin meshed as triangles.
/// `None` when the result holds no lattice, or one of too many cells to
/// list; it is written as triangles then.
///
/// A node blend (`Blend`) is written as a ball at every node where beams
/// meet (3MF balls), of the largest radius there plus a quarter of the
/// blend: the material the blend adds round the node (§12).
///
/// A drilled lattice (Hole, Pocket and their patterns on the result, I3b:
/// a chain of differences over the fill) is written as beams too: the
/// clip loses the removed tools, so beams stop at the bores, and the skin
/// is drilled the same way. A result something was added to (a Pad) is
/// written as triangles.
pub fn beams(made: &Made) -> Option<crate::export::Beams> {
    use kangal_implicit::lattice::find_lattice;
    use kangal_implicit::Op;
    if made.mesh_only || made.unbound {
        return None;
    }
    let mut g = made.graph.clone();
    // The removed tools of a drilled result, outermost first.
    let mut root = made.root;
    let mut cuts: Vec<NodeId> = Vec::new();
    if made.chained {
        while let Some(Op::Difference(a, b)) = g.node(root).map(|n| n.op.clone()) {
            if find_lattice(&g, b).is_some() {
                break;
            }
            cuts.push(b);
            root = a;
        }
        if cuts.is_empty() {
            return None;
        }
    }
    let found = find_lattice(&g, root)?;
    let blend = match g.node(found.node).map(|n| &n.op) {
        Some(Op::Lattice { blend, .. }) => *blend,
        _ => 0.0,
    };
    // `node` with the removed tools taken away.
    let drilled = |g: &mut kangal_implicit::Graph, mut node: NodeId| -> Option<NodeId> {
        for &c in &cuts {
            node = g.difference(node, c).ok()?;
        }
        Some(node)
    };
    let clip_node = match found.clip {
        Some(c) => Some(drilled(&mut g, c)?),
        // A lattice with no clip has only its box; drilled, it cannot say
        // where the bores are without one.
        None if !cuts.is_empty() => return None,
        None => None,
    };
    let tape = |g: &kangal_implicit::Graph, n: NodeId| Tape::new(g, n).ok();
    let radius = tape(&g, found.radius)?;
    let clip = match clip_node {
        Some(c) => Some(tape(&g, c)?),
        None => None,
    };
    // The skin: the other side of the root's union with the clipped
    // lattice, a shell of the body.
    let skin = match g.node(root).map(|n| n.op.clone()) {
        Some(Op::Union(a, b)) => {
            let holds = |n: NodeId| kangal_implicit::lattice::find_lattice(&g, n).is_some();
            match (holds(a), holds(b)) {
                (true, false) => Some(b),
                (false, true) => Some(a),
                _ => None,
            }
        }
        _ => None,
    };
    // The skin's wall: a shell, or a shell joined to keep-out sleeves.
    let shell = |n: NodeId| match g.node(n).map(|x| &x.op) {
        Some(Op::Shell { thickness, .. }) => Some(*thickness),
        _ => None,
    };
    let skin_wall = skin
        .and_then(|n| match g.node(n).map(|x| &x.op) {
            Some(Op::Union(a, b)) => shell(*a).or_else(|| shell(*b)),
            _ => shell(n),
        })
        .unwrap_or(0.0);
    let skin = match skin {
        Some(n) => Some(drilled(&mut g, n)?),
        None => None,
    };
    let tape = |n: NodeId| Tape::new(&g, n).ok();
    let lattice = kangal_implicit::lattice::beams(
        found.kind,
        found.cell,
        made.bounds.0,
        made.bounds.1,
        clip.as_ref(),
        0.5 * skin_wall,
        &radius,
        1e-3 * found.cell,
        found.place,
    )
    .ok()?;
    let skin = match skin {
        Some(n) => {
            let t = tape(n)?;
            let c = kangal_mesh::convert(
                &t,
                made.bounds.0,
                made.bounds.1,
                made.cell,
                Quality::Export,
                Limits::default(),
            )
            .ok()?;
            display(&c.mesh)
        }
        None => kangal_kernel::geom::Mesh::default(),
    };
    let balls = if blend > 0.0 {
        node_balls(&lattice, 0.25 * blend)
    } else {
        Vec::new()
    };
    Some(crate::export::Beams {
        skin,
        lattice,
        balls,
    })
}

/// A ball at every vertex where two or more beams meet (not at a cut end),
/// of the largest beam radius there plus `extra`.
fn node_balls(l: &kangal_implicit::lattice::BeamLattice, extra: f64) -> Vec<(u32, f64)> {
    use kangal_implicit::lattice::Cap;
    let mut meet = vec![(0usize, 0.0f64, false); l.vertices.len()];
    for b in &l.beams {
        for k in 0..2 {
            let m = &mut meet[b.v[k] as usize];
            m.0 += 1;
            m.1 = m.1.max(b.r[k]);
            m.2 |= b.cap[k] == Cap::Butt;
        }
    }
    meet.iter()
        .enumerate()
        .filter(|(_, m)| m.0 >= 2 && !m.2)
        .map(|(v, m)| (v as u32, m.1 + extra))
        .collect()
}
