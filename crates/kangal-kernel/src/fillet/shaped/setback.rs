// SPDX-License-Identifier: AGPL-3.0-or-later
//! Where the fillets of a corner stop and its patch begins: a setback along
//! every edge, given or proposed (docs/design/fillet-setback.md §2).

use super::super::general::Chain;
use super::super::FilletError;
use super::edges::Track;
use super::limits::{Bound, Span};
use super::rolled::{rolled, Rolled};
use super::{mitre, FilletSpec, SectionShape};
use crate::brep::{EdgeId, FaceId, Solid, VertexId};
use crate::curve::Curve;
use crate::surface::Surface;
use crate::tol;
use glam::DVec3;
use std::collections::BTreeMap;

/// How the corners where filleted edges meet are closed.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CornerSpec {
    /// Every such corner gets a patch, also one the rolling ball closes by
    /// itself.
    pub blended: bool,
    /// The patch meets its neighbours with their curvature, not only with
    /// their tangent planes.
    pub curvature: bool,
    /// How far from the corner, along each edge, the fillets stop; `None`:
    /// as proposed for each edge.
    pub setback: Option<f64>,
    /// Edges with a setback of their own.
    pub own: Vec<Setback>,
}

/// The setback of one edge at one of its ends.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Setback {
    pub edge: EdgeId,
    /// A place on the edge nearer to the end that is meant.
    pub near: DVec3,
    pub length: f64,
}

impl CornerSpec {
    /// Whether anything is asked for that the rolling ball does not give.
    pub fn is_default(&self) -> bool {
        *self == CornerSpec::default()
    }

    pub(super) fn valid(&self) -> bool {
        let own = self.own.iter().map(|s| s.length);
        self.setback
            .into_iter()
            .chain(own)
            .all(|x| x.is_finite() && x > 10.0 * tol::LINEAR && x < tol::MODEL_SIZE)
    }
}

/// A proposed setback goes this share of the widest fillet of the corner
/// past where the fillets beside the edge reach.
const PROPOSED: f64 = 0.5;
/// The share of what an edge has to spare that two proposals may take.
const TO_SPARE: f64 = 0.8;
/// The least cosine between a chain's end and the edge of a face there
/// that is still a corner.
const ALONG: f64 = 1e-3;

/// An end of a stretch of a filleted chain.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct EndAt {
    pub chain: usize,
    pub span: usize,
    /// The end of the stretch, not its start.
    pub last: bool,
}

/// What closes a corner.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Close {
    /// A patch between setbacks.
    Patch,
    /// The balls close it themselves.
    Rolled(Rolled),
    /// Two fillets run into each other beside an edge that stays sharp.
    Mitre,
}

/// A corner to close.
pub(super) struct Corner {
    pub vertex: VertexId,
    pub close: Close,
    /// Its fillets, each next to the one before on a common face,
    /// anticlockwise seen from outside.
    pub ends: Vec<EndAt>,
}

/// The lines the contacts of a fillet's end run along at the corner.
pub(super) struct Lines {
    /// Out of the corner along the edge.
    pub out: DVec3,
    /// Per side: the contact as seen from the corner, the face's normal and
    /// the face.
    pub side: [(DVec3, DVec3, FaceId); 2],
}

/// How far a setback has to go, and how far it would like to.
struct Want {
    least: f64,
    wish: f64,
    given: bool,
}

/// The corners among the ends of the stretches `spans` of `chains`. The
/// stretches are shortened to their setbacks.
pub(super) fn plan(
    solid: &Solid,
    chains: &[Chain],
    tracks: &[Option<Track>],
    spans: &mut [Vec<Span>],
    spec: &FilletSpec,
) -> Result<Vec<Corner>, FilletError> {
    let mut met: BTreeMap<VertexId, Vec<EndAt>> = BTreeMap::new();
    for (chain, own) in spans.iter().enumerate() {
        for (span, s) in own.iter().enumerate() {
            let Span::Stretch { ends, .. } = s else {
                continue;
            };
            for (k, (_, bound)) in ends.iter().enumerate() {
                if matches!(bound, Bound::Chain) {
                    let c = &chains[chain];
                    let v = c.vertex(solid, if k == 1 { c.edges.len() } else { 0 });
                    let last = k == 1;
                    met.entry(v).or_default().push(EndAt { chain, span, last });
                }
            }
        }
    }
    met.retain(|_, ends| ends.len() > 1);
    let mut corners = Vec::new();
    let mut wants: Vec<(EndAt, VertexId, Want)> = Vec::new();
    for (&vertex, ends) in &met {
        let refuse = |what| FilletError::UnsupportedVertex {
            vertex,
            faces: solid.vertex_faces(vertex),
            what,
        };
        let edges = solid
            .edges
            .iter()
            .filter(|e| e.start == vertex || e.end == vertex)
            .count();
        if (edges, ends.len()) != (3, 2) && edges != ends.len() {
            return Err(refuse(SOME_SHARP));
        }
        let lines = ends
            .iter()
            .map(|e| tracks[e.chain].as_ref()?.lines(e.last))
            .collect::<Option<Vec<_>>>()
            .ok_or_else(|| refuse(TOO_LARGE))?;
        if edges != ends.len() {
            let wall = mitre::between(solid, vertex, [lines[0].out, lines[1].out]);
            let wall = wall.ok_or_else(|| refuse(ODD))?;
            for end in ends {
                if let Span::Stretch { ends, .. } = &mut spans[end.chain][end.span] {
                    ends[usize::from(end.last)].1 = Bound::Mitre(wall.clone());
                }
            }
            corners.push(Corner {
                vertex,
                close: Close::Mitre,
                ends: ends.clone(),
            });
            continue;
        }
        let order = round(ends, &lines).ok_or_else(|| refuse(ODD))?;
        let least = least(&order, ends, &lines).ok_or_else(|| refuse(ODD))?;
        let by_balls = by_balls(solid, vertex, chains, ends, spec)
            .then(|| {
                let own = |&i: &usize| (&lines[i], ends[i].last, least[i]);
                let own: Vec<_> = order.iter().map(own).collect();
                rolled(solid.vertices[vertex], &own)
            })
            .flatten();
        let more = if by_balls.is_some() { 0.0 } else { PROPOSED };
        let widest = lines
            .iter()
            .flat_map(|l| l.side.iter().map(|s| s.0.length()))
            .fold(0.0, f64::max);
        for (i, end) in ends.iter().enumerate() {
            let c = &chains[end.chain];
            let own = own_setback(solid, c, vertex, spec).or(spec.corners.setback);
            let want = Want {
                least: least[i],
                wish: own.unwrap_or(least[i] + more * widest),
                given: own.is_some(),
            };
            if want.wish < want.least - tol::LINEAR {
                return Err(FilletError::Setback {
                    vertex,
                    edge: c.edges[if end.last { c.edges.len() - 1 } else { 0 }],
                    least: want.least,
                });
            }
            wants.push((*end, vertex, want));
        }
        corners.push(Corner {
            vertex,
            close: by_balls.map_or(Close::Patch, Close::Rolled),
            ends: order.iter().map(|&i| ends[i]).collect(),
        });
    }
    shorten(solid, tracks, spans, &mut wants)?;
    Ok(corners)
}

/// Whether nothing but balls is asked for at `vertex`, and its fillets run
/// along straight edges between planes there.
fn by_balls(
    solid: &Solid,
    vertex: VertexId,
    chains: &[Chain],
    ends: &[EndAt],
    spec: &FilletSpec,
) -> bool {
    let straight = |end: &EndAt| {
        let edges = &chains[end.chain].edges;
        let e = edges[if end.last { edges.len() - 1 } else { 0 }];
        matches!(solid.edges[e].curve, Curve::Line(_))
    };
    let faces = solid.vertex_faces(vertex);
    let flat = |&f: &FaceId| matches!(solid.faces[f].surface, Surface::Plane(_));
    spec.shape == SectionShape::Circular
        && spec.corners.is_default()
        && spec.law.is_none()
        && spec.keep.is_empty()
        && ends.iter().all(straight)
        && faces.iter().all(flat)
}

const SOME_SHARP: &str = "some of the edges that meet at this corner are filleted and others are not: select the others too, so that one patch closes the corner, or use the circular section with one radius";
const TOO_LARGE: &str =
    "the ball does not fit into the corner where the filleted edges meet: use a smaller radius";
const ODD: &str = "the faces around the corner where the filleted edges meet do not follow each other (an edge ends there twice, or two edges run on into each other)";
const TOO_SHORT: &str = "an edge of this corner is too short for the fillets that meet at its two ends: use smaller radii or setbacks";

/// The side of a fillet's end where the boundary of the corner arrives, seen
/// from outside with the corner on its left, and the one where it leaves.
pub(super) fn sides(last: bool) -> (usize, usize) {
    if last {
        (0, 1)
    } else {
        (1, 0)
    }
}

/// The ends in the order the corner's boundary meets them.
fn round(ends: &[EndAt], lines: &[Lines]) -> Option<Vec<usize>> {
    let mut order = vec![0];
    loop {
        let i = *order.last()?;
        let face = lines[i].side[sides(ends[i].last).1].2;
        let mut next =
            (0..ends.len()).filter(|&j| j != i && lines[j].side[sides(ends[j].last).0].2 == face);
        let j = next.next()?;
        if next.next().is_some() {
            return None;
        }
        if j == 0 {
            return (order.len() == ends.len()).then_some(order);
        }
        if order.contains(&j) {
            return None;
        }
        order.push(j);
    }
}

/// How far from the corner along each edge the contact lines of the fillets
/// beside it have crossed its own.
fn least(order: &[usize], ends: &[EndAt], lines: &[Lines]) -> Option<Vec<f64>> {
    let mut out = vec![0.0f64; ends.len()];
    for (k, &i) in order.iter().enumerate() {
        let j = order[(k + 1) % order.len()];
        let (p, n, _) = lines[i].side[sides(ends[i].last).1];
        let (q, _, _) = lines[j].side[sides(ends[j].last).0];
        let (a, b) = (lines[i].out, lines[j].out);
        let turn = n.dot(a.cross(b));
        if turn.abs() < ALONG {
            return None;
        }
        // p + x a = q + y b in the face's tangent plane.
        let x = n.dot((q - p).cross(b)) / turn;
        let y = n.dot((q - p).cross(a)) / turn;
        out[i] = out[i].max(x);
        out[j] = out[j].max(y);
    }
    Some(out)
}

/// The setback asked for one end only.
fn own_setback(solid: &Solid, chain: &Chain, at: VertexId, spec: &FilletSpec) -> Option<f64> {
    let far = [0, chain.edges.len()]
        .map(|i| chain.vertex(solid, i))
        .into_iter()
        .find(|&v| v != at)?;
    let own = spec.corners.own.iter().rev();
    own.filter(|s| chain.edges.contains(&s.edge))
        .find(|s| {
            let d = |v: VertexId| solid.vertices[v].distance(s.near);
            d(at) <= d(far)
        })
        .map(|s| s.length)
}

/// Moves the ends of the stretches to their setbacks. What is proposed gives
/// way where an edge is short; what is given does not.
fn shorten(
    solid: &Solid,
    tracks: &[Option<Track>],
    spans: &mut [Vec<Span>],
    wants: &mut [(EndAt, VertexId, Want)],
) -> Result<(), FilletError> {
    for (c, own) in spans.iter_mut().enumerate() {
        for (k, span) in own.iter_mut().enumerate() {
            let (Span::Stretch { ends, .. }, Some(track)) = (span, &tracks[c]) else {
                continue;
            };
            let mut here: Vec<&mut (EndAt, VertexId, Want)> = wants
                .iter_mut()
                .filter(|w| w.0.chain == c && w.0.span == k)
                .collect();
            let Some(vertex) = here.first().map(|w| w.1) else {
                continue;
            };
            let length = track.length(ends[0].0, ends[1].0);
            let sure: f64 = here
                .iter()
                .map(|w| if w.2.given { w.2.wish } else { w.2.least })
                .sum();
            let spare = TO_SPARE * (length - sure);
            if spare <= 10.0 * tol::LINEAR {
                return Err(FilletError::UnsupportedVertex {
                    vertex,
                    faces: solid.vertex_faces(vertex),
                    what: TOO_SHORT,
                });
            }
            let more: f64 = here.iter().map(|w| w.2.wish.max(w.2.least)).sum::<f64>() - sure;
            let share = if more > spare { spare / more } else { 1.0 };
            for w in &mut here {
                let want = &w.2;
                let far = if want.given {
                    want.wish
                } else {
                    want.least + share * (want.wish - want.least)
                };
                let (end, sign) = if w.0.last { (1, -1.0) } else { (0, 1.0) };
                ends[end] = (track.on(ends[end].0, sign * far), Bound::Corner);
            }
        }
    }
    Ok(())
}
