// SPDX-License-Identifier: AGPL-3.0-or-later
//! The check after the booleans (docs/design/chamfer.md §4).

use super::*;

/// Checks that the result is the requested chamfer and names its faces.
pub(super) fn verify(
    input: &Solid,
    elems: &[Element],
    corners: &[(VertexId, bool)],
    origins: &[Origin],
    result: &Solid,
) -> Result<Vec<ChamferFace>, ChamferError> {
    let mut allowed = vec![false; input.faces.len()];
    for el in elems {
        for f in el.faces {
            allowed[f] = true;
        }
        for c in el.caps.iter().flatten() {
            if let Some(f) = c.face {
                allowed[f] = true;
            }
            if let Some((_, f)) = c.stop {
                allowed[f] = true;
            }
        }
    }
    let mut count = vec![0usize; input.faces.len()];
    let mut modified = vec![false; input.faces.len()];
    let mut chamfers: BTreeMap<EdgeId, usize> = BTreeMap::new();
    let mut corner_count: BTreeMap<VertexId, usize> = BTreeMap::new();
    let mut end_count: BTreeMap<(EdgeId, VertexId), usize> = BTreeMap::new();
    let mut bad: Vec<FaceId> = Vec::new();
    let mut out = Vec::new();
    for o in origins {
        for s in &o.srcs {
            match *s {
                Src::Input(f) => {
                    count[f] += 1;
                    modified[f] |= o.modified;
                }
                Src::Tool(ToolTag::Chamfer(e)) => *chamfers.entry(e).or_default() += 1,
                Src::Tool(ToolTag::Corner(v)) => *corner_count.entry(v).or_default() += 1,
                Src::Tool(ToolTag::End(e, v)) => *end_count.entry((e, v)).or_default() += 1,
                Src::Tool(ToolTag::Aux) => {}
            }
        }
        out.push(match o.srcs[0] {
            Src::Input(face) => ChamferFace::Input {
                face,
                modified: o.modified,
            },
            Src::Tool(ToolTag::Chamfer(edge)) => ChamferFace::Chamfer {
                edge,
                merged: o.srcs[1..]
                    .iter()
                    .filter_map(|s| match s {
                        Src::Tool(ToolTag::Chamfer(e)) => Some(*e),
                        _ => None,
                    })
                    .collect(),
            },
            Src::Tool(ToolTag::Corner(vertex)) => ChamferFace::Corner { vertex },
            Src::Tool(ToolTag::End(edge, vertex)) => ChamferFace::End { edge, vertex },
            Src::Tool(ToolTag::Aux) => {
                // A tool reached material it should not touch.
                bad.extend(all_faces(elems));
                ChamferFace::Corner { vertex: 0 }
            }
        });
    }
    // Chamfers that only take material, and left no side of a tool behind, may
    // run over a hole or a side as if it were cut last (fillet.md §8), but not
    // over each other.
    let held = |el: &Element| {
        let own = |&f: &FaceId| meets_along(result, origins, el, f);
        el.convex && el.faces.iter().all(own)
    };
    let run_over = bad.is_empty() && elems.iter().all(held) && !cross(input, result, origins);
    let mut hit: Vec<FaceId> = Vec::new();
    for f in 0..input.faces.len() {
        if run_over && count[f] > 0 {
            continue;
        }
        if count[f] != 1 || (!allowed[f] && modified[f]) {
            hit.push(f);
        }
    }
    bad.extend(hit);
    let times = |n: Option<&usize>| n.is_some_and(|&n| n == 1 || run_over);
    let fits = elems.iter().all(|el| times(chamfers.get(&el.edge)))
        && corners.iter().all(|(v, _)| corner_count.get(v) == Some(&1))
        && elems.iter().all(|el| {
            el.caps
                .iter()
                .flatten()
                .filter_map(|c| c.stop)
                .all(|(v, _)| end_count.get(&(el.edge, v)) == Some(&1))
        });
    if !fits && bad.is_empty() {
        bad.extend(all_faces(elems));
    }
    if !bad.is_empty() {
        // Name the faces the chamfer would cut into; its own faces only
        // when no other face is hit.
        if bad.iter().any(|&f| !allowed[f]) {
            bad.retain(|&f| !allowed[f]);
        }
        bad.sort_unstable();
        bad.dedup();
        return Err(ChamferError::DoesNotFit { faces: bad });
    }
    Ok(out)
}

/// Does the chamfer of `el` still end on face `own` in a line along its edge?
/// One that has eaten all of the face there ends on whatever comes next.
fn meets_along(result: &Solid, origins: &[Origin], el: &Element, own: FaceId) -> bool {
    let made = |f: FaceId| {
        origins[f]
            .srcs
            .contains(&Src::Tool(ToolTag::Chamfer(el.edge)))
    };
    let side = |f: FaceId| origins[f].srcs.contains(&Src::Input(own));
    let along = |e: EdgeId| match (&result.edges[e].curve, el.path) {
        (Curve::Line(l), Path::Line { t, .. }) => l.dir.cross(t).length() <= 1e-9,
        (Curve::Circle(c), Path::Arc { circle, .. }) => {
            let axis = circle.normal();
            c.normal().cross(axis).length() <= 1e-9
                && (c.center - circle.center).cross(axis).length() <= tol::LINEAR
        }
        _ => false,
    };
    (0..result.edges.len()).any(|e| match result.edge_faces(e)[..] {
        [f, g] if f != g => ((made(f) && side(g)) || (made(g) && side(f))) && along(e),
        _ => false,
    })
}

/// Do chamfers of edges that do not meet run into each other?
fn cross(input: &Solid, result: &Solid, origins: &[Origin]) -> bool {
    let edge_of = |f: FaceId| match origins[f].srcs[0] {
        Src::Tool(ToolTag::Chamfer(e)) => Some(e),
        _ => None,
    };
    let ends = |e: EdgeId| [input.edges[e].start, input.edges[e].end];
    (0..result.edges.len()).any(|e| match result.edge_faces(e)[..] {
        [f, g] if f != g => match (edge_of(f), edge_of(g)) {
            (Some(a), Some(b)) => a != b && !ends(a).iter().any(|v| ends(b).contains(v)),
            _ => false,
        },
        _ => false,
    })
}
