// SPDX-License-Identifier: AGPL-3.0-or-later
//! The check after the booleans of a fillet (docs/design/fillet.md §3, §8):
//! the result is the requested fillet and nothing else was changed, and where
//! every face of it comes from.

use super::{Corner, Element, FilletError, FilletFace, Origin, Path, Src, ToolTag};
use crate::brep::{EdgeId, FaceId, Solid, VertexId};
use std::collections::BTreeMap;

pub(super) fn all_faces(elems: &[Element]) -> Vec<FaceId> {
    let mut v: Vec<FaceId> = elems.iter().flat_map(|el| el.faces).collect();
    v.sort_unstable();
    v.dedup();
    v
}

/// Do the fillets of `result` run into each other smoothly wherever they
/// meet? So they do where two of half the thickness each have used up the face
/// between them; any larger they meet in a crease.
fn run_into_each_other(result: &Solid, origins: &[Origin]) -> bool {
    let round = |f: FaceId| {
        matches!(
            origins[f].srcs[0],
            Src::Tool(ToolTag::Fillet(_) | ToolTag::Corner(_))
        )
    };
    (0..result.edges.len()).all(|e| match result.edge_faces(e)[..] {
        [a, b] if a != b && round(a) && round(b) => crate::shell::tangent_edge(result, e, a, b),
        _ => true,
    })
}

/// Do fillets of edges that do not meet cross in a ridge? (Two that meet at a
/// vertex have their mitre.)
fn cross_in_a_ridge(input: &Solid, result: &Solid, origins: &[Origin]) -> bool {
    let edge_of = |f: FaceId| match origins[f].srcs[0] {
        Src::Tool(ToolTag::Fillet(e)) => Some(e),
        _ => None,
    };
    let meet = |a: EdgeId, b: EdgeId| {
        let ends = |e: EdgeId| [input.edges[e].start, input.edges[e].end];
        a == b || ends(a).iter().any(|v| ends(b).contains(v))
    };
    (0..result.edges.len()).any(|e| match result.edge_faces(e)[..] {
        [f, g] if f != g => match (edge_of(f), edge_of(g)) {
            (Some(a), Some(b)) => !meet(a, b) && !crate::shell::tangent_edge(result, e, f, g),
            _ => false,
        },
        _ => false,
    })
}

/// Do the rounds along the flat face `own` cross one that was made on its other
/// side before, a face of the input that goes on smoothly from it?
fn cross_an_earlier(
    input: &Solid,
    result: &Solid,
    origins: &[Origin],
    elems: &[Element],
    own: FaceId,
) -> bool {
    let beside = |f: FaceId| {
        let of = |s: &Src| match *s {
            Src::Tool(ToolTag::Fillet(e)) => {
                (elems.iter()).any(|el| el.edge == e && el.faces.contains(&own))
            }
            _ => false,
        };
        origins[f].srcs.iter().any(of)
    };
    let smooth_from = |h: FaceId| {
        (0..input.edges.len()).any(|e| {
            let faces = input.edge_faces(e);
            faces.len() == 2
                && faces.contains(&own)
                && faces.contains(&h)
                && crate::shell::tangent_edge(input, e, own, h)
        })
    };
    let earlier = |f: FaceId| {
        let input = |s: &Src| matches!(*s, Src::Input(h) if h != own && smooth_from(h));
        origins[f].srcs.iter().any(input)
    };
    (0..result.edges.len()).any(|e| match result.edge_faces(e)[..] {
        [f, g] if f != g => (beside(f) && earlier(g)) || (beside(g) && earlier(f)),
        _ => false,
    })
}

/// Does the round of `el` still touch face `own` beside its edge: do they meet
/// smoothly somewhere? A round that has eaten all of the face along its edge
/// ends on whatever comes next instead.
fn touches(result: &Solid, origins: &[Origin], el: &Element, own: FaceId) -> bool {
    let round = |f: FaceId| {
        origins[f]
            .srcs
            .contains(&Src::Tool(ToolTag::Fillet(el.edge)))
    };
    let side = |f: FaceId| origins[f].srcs.contains(&Src::Input(own));
    (0..result.edges.len()).any(|e| match result.edge_faces(e)[..] {
        [f, g] if f != g => {
            ((round(f) && side(g)) || (round(g) && side(f)))
                && crate::shell::tangent_edge(result, e, f, g)
        }
        _ => false,
    })
}

/// Checks that the result is the requested fillet and names its faces.
/// `ridge`: fillets that overlap may meet in an edge.
pub(super) fn verify(
    input: &Solid,
    elems: &[Element],
    corners: &[Corner],
    origins: &[Origin],
    result: &Solid,
    ridge: bool,
) -> Result<Vec<FilletFace>, FilletError> {
    let mut allowed = vec![false; input.faces.len()];
    for el in elems {
        for f in el.faces {
            allowed[f] = true;
        }
        for c in el.caps.iter().flatten() {
            if let Some(f) = c.face {
                allowed[f] = true;
            }
        }
        for &f in &el.extra {
            allowed[f] = true;
        }
    }
    let mut count = vec![0usize; input.faces.len()];
    let mut modified = vec![false; input.faces.len()];
    let mut fillets: BTreeMap<EdgeId, usize> = BTreeMap::new();
    let mut corner_count: BTreeMap<VertexId, usize> = BTreeMap::new();
    let mut bad: Vec<FaceId> = Vec::new();
    let mut out = Vec::new();
    for o in origins {
        for s in &o.srcs {
            match *s {
                Src::Input(f) => {
                    count[f] += 1;
                    modified[f] |= o.modified;
                }
                Src::Tool(ToolTag::Fillet(e)) => *fillets.entry(e).or_default() += 1,
                Src::Tool(ToolTag::Corner(v)) => *corner_count.entry(v).or_default() += 1,
                Src::Tool(ToolTag::Aux | ToolTag::Junction | ToolTag::End(..)) => {}
            }
        }
        // The wall of a hole a round runs over goes on through the round: the
        // tool's side there is the wall.
        let own = |s: &Src| matches!(s, Src::Input(f) if allowed[*f]);
        let aux = o.srcs[0] == Src::Tool(ToolTag::Aux);
        let first = o.srcs.iter().find(|s| aux && own(s)).unwrap_or(&o.srcs[0]);
        out.push(match *first {
            Src::Input(face) => FilletFace::Input {
                face,
                modified: o.modified,
            },
            Src::Tool(ToolTag::Fillet(edge)) => FilletFace::Fillet {
                edge,
                merged: o.srcs[1..]
                    .iter()
                    .filter_map(|s| match s {
                        Src::Tool(ToolTag::Fillet(e)) => Some(*e),
                        _ => None,
                    })
                    .collect(),
            },
            Src::Tool(ToolTag::Corner(vertex)) => FilletFace::Corner { vertex },
            Src::Tool(ToolTag::End(edge, vertex)) => FilletFace::End { edge, vertex },
            Src::Tool(ToolTag::Aux | ToolTag::Junction) => {
                // A tool reached material it should not touch.
                bad.extend(all_faces(elems));
                FilletFace::Corner { vertex: 0 }
            }
        });
    }
    // Rounds that only take material, and left no side of a tool behind, took
    // what lies outside their balls and nothing else. A hole, a slot or a side
    // they run over is cut shorter, and may part them: the same as a round made
    // before the hole.
    let only_rounds = bad.is_empty()
        && elems.iter().all(|el| {
            let held = |&f: &FaceId| count[f] == 0 || touches(result, origins, el, f);
            el.convex && el.faces.iter().all(held)
        });
    let ridged = cross_in_a_ridge(input, result, origins);
    let run_over = only_rounds && (ridge || !ridged);
    let parted = |el: &Element| run_over || (bad.is_empty() && !el.trim.is_empty());
    // A face between two rounds of half its width is used up.
    let used_up = |f: FaceId| {
        let beside = elems.iter().filter(|el| el.faces.contains(&f)).count();
        let round = |el: &Element| {
            el.faces.contains(&f) && matches!(el.path, Path::Arc { closed: true, .. })
        };
        count[f] == 0 && (beside > 1 || elems.iter().any(round))
    };
    let meet = (0..count.len()).any(used_up)
        && (run_into_each_other(result, origins) || (ridge && only_rounds && ridged));
    let over_earlier = |f: FaceId| {
        ridge && only_rounds && count[f] == 0 && cross_an_earlier(input, result, origins, elems, f)
    };
    let mut hit: Vec<FaceId> = Vec::new();
    for f in 0..input.faces.len() {
        if (meet && used_up(f)) || (run_over && count[f] > 0) || over_earlier(f) {
            continue;
        }
        if count[f] != 1 || (!allowed[f] && modified[f]) {
            hit.push(f);
        }
    }
    let times = |n: Option<&usize>, parted: bool| n.is_some_and(|&n| n == 1 || parted);
    let fits = elems
        .iter()
        .all(|el| times(fillets.get(&el.edge), parted(el)))
        && corners
            .iter()
            .all(|c| times(corner_count.get(&c.vertex), run_over));
    bad.extend(hit);
    if !fits && bad.is_empty() {
        bad.extend(all_faces(elems));
    }
    if !bad.is_empty() {
        // Name the faces the fillet would cut into; its own faces (split
        // where it runs into them) only when no other face is hit.
        if bad.iter().any(|&f| !allowed[f]) {
            bad.retain(|&f| !allowed[f]);
        }
        bad.sort_unstable();
        bad.dedup();
        return Err(FilletError::DoesNotFit { faces: bad });
    }
    Ok(out)
}
