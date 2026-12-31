// SPDX-License-Identifier: AGPL-3.0-or-later
//! Where along its edges a fillet runs: the whole chain, or the stretches
//! its limits leave of it (docs/design/fillet-options.md §5).

use super::super::general::{Chain, Ctx, Kind};
use super::super::{FilletError, FilletFace};
use super::FilletSpec;
use crate::brep::{EdgeId, Face, Solid, VertexId};
use crate::geom::Plane;
use crate::surface::Surface;
use crate::tol;
use glam::DVec3;

/// Places looked at along an edge for where it crosses a limit.
const LOOKS: usize = 64;
/// How far from the edges a point that limits the fillet may lie.
const ON_EDGE: f64 = 1e-4;
/// Nearer than this a place of the edge is taken to lie in the limit.
const IN_LIMIT: f64 = 0.1 * tol::LINEAR;

/// Where a fillet stops.
#[derive(Clone, Debug, PartialEq)]
pub enum LimitAt {
    /// On this plane. The fillet stays on the side its normal points to.
    Plane(Plane),
    /// On the surface of this face, carried on past its bounds; its loops
    /// are not looked at. The fillet stays on its outer side.
    Face(Face),
    /// At this point of an edge, square to it. The fillet stays on the side
    /// where the greatest coordinate of the edge's direction grows. On a
    /// closed chain two points bound the stretch between them.
    Point(DVec3),
}

/// One limit of a fillet; `flip`: the fillet stays on the other side.
#[derive(Clone, Debug, PartialEq)]
pub struct FilletLimit {
    pub at: LimitAt,
    pub flip: bool,
}

/// What a stretch ends on.
#[derive(Clone, Debug)]
pub(super) enum Bound {
    /// The chain's own end.
    Chain,
    /// A surface across the edge.
    Wall { wall: Face, of: Maker },
    /// Square to the edge, before a corner that closes the fillet.
    Corner,
    /// The plane between the edge and another whose fillet meets this one.
    Mitre(Face),
}

/// What put a wall there.
#[derive(Clone, Copy, Debug)]
pub(super) enum Maker {
    Limit(usize),
    /// Minimal propagation: the edge goes on past this vertex unfilleted.
    Vertex(VertexId),
}

/// A stretch of a chain, by chain parameter.
#[derive(Clone, Debug)]
pub(super) enum Span {
    /// All of a closed chain.
    Round,
    /// From one end to the other; on a closed chain the second may lie past
    /// the chain's first vertex, at a parameter beyond its last.
    Stretch {
        ends: [(f64, Bound); 2],
        edge: EdgeId,
    },
}

impl Span {
    /// What the wall at end `k` is in the result.
    pub fn end_face(&self, k: usize) -> Option<FilletFace> {
        let Span::Stretch { ends, edge } = self else {
            return None;
        };
        match ends[k].1 {
            Bound::Chain | Bound::Corner | Bound::Mitre(_) => None,
            Bound::Wall { of, .. } => Some(match of {
                Maker::Limit(limit) => FilletFace::Stop {
                    edge: *edge,
                    limit,
                    side: k,
                },
                Maker::Vertex(vertex) => FilletFace::End {
                    edge: *edge,
                    vertex,
                },
            }),
        }
    }
}

type Stretch = [(f64, Bound); 2];

/// The stretches of each chain that `spec` fillets, where only the edges
/// `list` are asked for.
pub(super) fn on_chains(
    solid: &Solid,
    chains: &[Chain],
    list: &[EdgeId],
    spec: &FilletSpec,
) -> Result<Vec<Vec<Span>>, FilletError> {
    // Every point belongs to a chain.
    for l in &spec.limits {
        if let LimitAt::Point(p) = l.at {
            if !chains.iter().any(|c| near(solid, c, p)) {
                return Err(FilletError::Unsupported {
                    edge: list[0],
                    faces: solid.edge_faces(list[0]),
                    what: "a point that limits the fillet is not on a filleted edge",
                });
            }
        }
    }
    chains
        .iter()
        .map(|chain| {
            on_chain(solid, chain, list, spec).map_err(|what| FilletError::Unsupported {
                edge: chain.edges[0],
                faces: chain.faces(),
                what,
            })
        })
        .collect()
}

fn near(solid: &Solid, chain: &Chain, p: DVec3) -> bool {
    chain.edges.iter().any(|&e| {
        let edge = &solid.edges[e];
        let t = edge.curve.project_in(p, edge.t0, edge.t1);
        edge.eval(t).distance(p) <= ON_EDGE
    })
}

fn on_chain(
    solid: &Solid,
    chain: &Chain,
    list: &[EdgeId],
    spec: &FilletSpec,
) -> Result<Vec<Span>, &'static str> {
    // Only the way along the edges matters, not the ball.
    let path = Ctx::new(solid, chain, Kind::Fillet(1.0), true);
    let k = chain.edges.len() as f64;
    // `None`: all of a closed chain.
    let mut left: Option<Vec<Stretch>> =
        (!chain.closed).then(|| vec![[(0.0, Bound::Chain), (k, Bound::Chain)]]);
    let mut take = |kept: Vec<Stretch>| {
        left = Some(match left.take() {
            None => kept,
            Some(before) => common(&before, &kept, chain.closed.then_some(k)),
        });
    };
    if let Some(kept) = picked(solid, chain, &path, list) {
        take(kept);
    }
    let mut points = Vec::new();
    for (i, l) in spec.limits.iter().enumerate() {
        let wall = match &l.at {
            LimitAt::Plane(p) => Face {
                surface: Surface::Plane(*p),
                reversed: false,
                loops: Vec::new(),
            },
            LimitAt::Face(f) => Face {
                loops: Vec::new(),
                ..f.clone()
            },
            LimitAt::Point(p) => {
                if near(solid, chain, *p) {
                    points.push((i, *p, l.flip));
                }
                continue;
            }
        };
        if let Some(kept) = across(&path, chain, &wall, l.flip, i)? {
            take(kept);
        }
    }
    if !chain.closed {
        for &(i, p, flip) in &points {
            let (s, wall, along) = place(&path, k, p, false);
            let wall = Bound::Wall {
                wall,
                of: Maker::Limit(i),
            };
            take(vec![if along != flip {
                [(s, wall), (k, Bound::Chain)]
            } else {
                [(0.0, Bound::Chain), (s, wall)]
            }]);
        }
    } else if !points.is_empty() {
        let [(i, p, flip), (j, q, _)] = points[..] else {
            return Err("a closed edge needs two points to limit its fillet: the stretch between them is filleted");
        };
        let (a, b) = (place(&path, k, p, true), place(&path, k, q, true));
        // From the first point the way its side says, up to the second.
        let forward = a.2 != flip;
        let bound = |wall, i| Bound::Wall {
            wall,
            of: Maker::Limit(i),
        };
        let ((s0, w0, i0), (s1, w1, i1)) = if forward {
            ((a.0, a.1, i), (b.0, b.1, j))
        } else {
            ((b.0, b.1, j), (a.0, a.1, i))
        };
        let s1 = if s1 > s0 { s1 } else { s1 + k };
        take(vec![[(s0, bound(w0, i0)), (s1, bound(w1, i1))]]);
    }
    let Some(left) = left else {
        return Ok(vec![Span::Round]);
    };
    Ok(left
        .into_iter()
        .map(|ends| Span::Stretch {
            ends,
            edge: chain.edges[0],
        })
        .collect())
}

/// The parts of `a` that are in `b` too; `turn`: the parameters come round
/// after it.
fn common(a: &[Stretch], b: &[Stretch], turn: Option<f64>) -> Vec<Stretch> {
    let mut out = Vec::new();
    let shifts: &[f64] = if turn.is_some() {
        &[-1.0, 0.0, 1.0]
    } else {
        &[0.0]
    };
    for x in a {
        for y in b {
            for n in shifts {
                let by = n * turn.unwrap_or(0.0);
                let y = y.clone().map(|(s, w)| (s + by, w));
                let from = if y[0].0 > x[0].0 { &y[0] } else { &x[0] };
                let to = if y[1].0 < x[1].0 { &y[1] } else { &x[1] };
                if to.0 - from.0 > tol::PARAM {
                    out.push([from.clone(), to.clone()]);
                }
            }
        }
    }
    out
}

/// The runs of edges of `chain` that are asked for, when not all are.
fn picked(solid: &Solid, chain: &Chain, path: &Ctx, list: &[EdgeId]) -> Option<Vec<Stretch>> {
    let n = chain.edges.len();
    let on = |i: usize| list.contains(&chain.edges[i % n]);
    if (0..n).all(on) {
        return None;
    }
    let end = |i: usize| {
        if !chain.closed && (i == 0 || i == n) {
            return (i as f64, Bound::Chain);
        }
        let v = chain.vertex(solid, i % n);
        let (q, t) = path.at(i as f64);
        let wall = square_wall(q, t);
        let of = Maker::Vertex(v);
        (i as f64, Bound::Wall { wall, of })
    };
    let starts = |i: usize| {
        on(i)
            && if i == 0 {
                !chain.closed || !on(n - 1)
            } else {
                !on(i - 1)
            }
    };
    let runs = (0..n).filter(|&i| starts(i)).map(|i| {
        let mut j = i + 1;
        while on(j) && (chain.closed || j < n) {
            j += 1;
        }
        [end(i), end(j)]
    });
    Some(runs.collect())
}

/// The plane through `q` square to `t`, as a face.
pub(super) fn square_wall(q: DVec3, t: DVec3) -> Face {
    let x = t.any_orthonormal_vector();
    Face {
        surface: Surface::Plane(Plane {
            origin: q,
            x,
            y: t.cross(x),
        }),
        reversed: false,
        loops: Vec::new(),
    }
}

/// The chain parameter nearest to `p`, the wall there, and whether the
/// greatest coordinate of the chain's direction grows along it.
fn place(path: &Ctx, k: f64, p: DVec3, closed: bool) -> (f64, Face, bool) {
    let n = k as usize;
    let mut best = (f64::INFINITY, 0.0);
    for i in 0..n {
        let f = path.share(i, p);
        let s = i as f64 + f;
        let d = path.at_edge(i, f).0.distance(p);
        if d < best.0 {
            best = (d, if closed { s % k } else { s });
        }
    }
    let (q, t) = path.at(best.1);
    let most = t.abs().max_element() - 1e-6;
    let lead = t.to_array().into_iter().find(|c| c.abs() >= most);
    (best.1, square_wall(q, t), lead.unwrap_or(1.0) > 0.0)
}

/// The stretches of the chain on the outer side of `wall` (the inner one
/// with `flip`); `None`: all of it.
fn across(
    path: &Ctx,
    chain: &Chain,
    wall: &Face,
    flip: bool,
    limit: usize,
) -> Result<Option<Vec<Stretch>>, &'static str> {
    let n = chain.edges.len() * LOOKS;
    let k = chain.edges.len() as f64;
    let side = |s: f64| {
        let (q, _) = path.at(s);
        let uv = wall.surface.project(q);
        let d = (q - wall.surface.eval(uv)).dot(wall.normal(uv));
        if flip {
            -d
        } else {
            d
        }
    };
    // A closed chain is looked at from a place off the limit on, or a
    // crossing at its first vertex would not be seen.
    let place = |i: usize| k * i as f64 / n as f64;
    let from = (0..n).find(|&i| side(place(i)).abs() > IN_LIMIT);
    let first = if chain.closed { from.unwrap_or(0) } else { 0 };
    let at = |i: usize| place(first + i);
    // Which side each place is on; one in the limit goes with its
    // neighbours.
    let known: Vec<Option<bool>> = (0..=n)
        .map(|i| {
            Some(side(at(i)))
                .filter(|d| d.abs() > IN_LIMIT)
                .map(|d| d > 0.0)
        })
        .collect();
    let first = known.iter().flatten().next().copied();
    let Some(first) = first else {
        return Err("the edge runs along the limiting element");
    };
    let mut signs = Vec::with_capacity(n + 1);
    let mut before = first;
    for s in &known {
        before = s.unwrap_or(before);
        signs.push(before);
    }
    let mut changes: Vec<(f64, bool)> = Vec::new();
    for i in 0..n {
        if signs[i] == signs[i + 1] {
            continue;
        }
        // The last place known to be on the side before.
        let from = (0..=i).rev().find(|&j| known[j].is_some()).unwrap_or(i);
        let (mut lo, mut hi) = (at(from), at(i + 1));
        for _ in 0..100 {
            let m = 0.5 * (lo + hi);
            if (side(m) > 0.0) == signs[i] {
                lo = m;
            } else {
                hi = m;
            }
        }
        let s = 0.5 * (lo + hi);
        let (q, t) = path.at(s);
        if wall.normal(wall.surface.project(q)).dot(t).abs() <= 0.1 {
            return Err("the edge runs almost along the limiting element where it crosses it");
        }
        changes.push((s, signs[i + 1]));
    }
    if changes.is_empty() {
        return Ok((!first).then(Vec::new));
    }
    let bound = |s: f64| {
        let wall = wall.clone();
        let of = Maker::Limit(limit);
        (s, Bound::Wall { wall, of })
    };
    let mut kept = Vec::new();
    if !chain.closed && first {
        kept.push([(0.0, Bound::Chain), bound(changes[0].0)]);
    }
    for (i, &(s, inside)) in changes.iter().enumerate() {
        if !inside {
            continue;
        }
        kept.push(match changes.get(i + 1) {
            Some(next) => [bound(s), bound(next.0)],
            None if chain.closed => [bound(s), bound(changes[0].0 + k)],
            None => [bound(s), (k, Bound::Chain)],
        });
    }
    Ok(Some(kept))
}
