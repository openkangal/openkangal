// SPDX-License-Identifier: AGPL-3.0-or-later
//! Two designs of a body with the same faces, edges and vertices, joined in the same way:
//! which is which (docs/design/mesh-follow.md, "When it may be tried").

use kangal_geom::brep::{CoEdge, Edge, Solid};

/// For each vertex, edge and face of one design the one of the other.
#[derive(Clone, Debug, PartialEq)]
pub struct SameShape {
    pub(crate) vertices: Vec<usize>,
    /// With whether it runs the other way there.
    pub(crate) edges: Vec<(usize, bool)>,
    pub(crate) faces: Vec<usize>,
}

/// Is each number below `count` in `all` once?
fn is_each_once(all: &[usize], count: usize) -> bool {
    let mut seen = vec![false; count];
    let new = |i: &usize| {
        seen.get_mut(*i)
            .is_some_and(|s| !std::mem::replace(s, true))
    };
    all.len() == count && all.iter().all(new)
}

impl SameShape {
    /// `faces` and `edges`: for each of `old` the one of `new` with the same name. `None`
    /// when they are not joined in the same way.
    pub fn new(old: &Solid, new: &Solid, faces: &[usize], edges: &[usize]) -> Option<SameShape> {
        let counts = |s: &Solid| (s.vertices.len(), s.edges.len(), s.faces.len());
        let fits = counts(old) == counts(new)
            && is_each_once(faces, new.faces.len())
            && is_each_once(edges, new.edges.len());
        if !fits {
            return None;
        }
        // How each edge runs is told by the faces beside it.
        let mut turned: Vec<Option<bool>> = vec![None; edges.len()];
        for (f, g) in faces.iter().enumerate() {
            let [own, other] = [&old.faces[f].loops, &new.faces[*g].loops];
            let theirs: Vec<CoEdge> = other.iter().flatten().copied().collect();
            let own: Vec<CoEdge> = own.iter().flatten().copied().collect();
            if own.len() != theirs.len() {
                return None;
            }
            for c in own {
                let mut there = theirs.iter().filter(|d| d.edge == edges[c.edge]);
                let first = there.next()?;
                // A seam runs both ways in its face.
                if there.next().is_none() {
                    let is = first.reversed != c.reversed;
                    if *turned[c.edge].get_or_insert(is) != is {
                        return None;
                    }
                }
            }
        }
        let mut vertices: Vec<Option<usize>> = vec![None; old.vertices.len()];
        let ends = |e: &Edge, turned: bool| match turned {
            true => [e.end, e.start],
            false => [e.start, e.end],
        };
        let fits = |vertices: &[Option<usize>], e: usize, turned: bool| {
            let own = ends(&old.edges[e], false);
            let other = ends(&new.edges[edges[e]], turned);
            let same = |(v, w): (usize, usize)| vertices[v].is_none_or(|known| known == w);
            own.into_iter().zip(other).all(same)
        };
        // Those whose way is known first: they tell the vertices of the others.
        let mut order: Vec<usize> = (0..edges.len()).collect();
        order.sort_by_key(|e| turned[*e].is_none());
        let mut out: Vec<(usize, bool)> = edges.iter().map(|e| (*e, false)).collect();
        for e in order {
            let ways = turned[e].map_or(vec![false, true], |t| vec![t]);
            let way = ways.into_iter().find(|t| fits(&vertices, e, *t))?;
            out[e].1 = way;
            let other = ends(&new.edges[edges[e]], way);
            for (v, w) in ends(&old.edges[e], false).into_iter().zip(other) {
                vertices[v] = Some(w);
            }
        }
        let vertices: Vec<usize> = vertices.into_iter().collect::<Option<_>>()?;
        is_each_once(&vertices, new.vertices.len()).then(|| SameShape {
            vertices,
            edges: out,
            faces: faces.to_vec(),
        })
    }
}
