// SPDX-License-Identifier: AGPL-3.0-or-later
//! The patch that closes a corner of several fillets
//! (docs/design/fillet-setback.md §3): its boundary runs across the end of
//! every fillet and, between two of them, over the face they share; the fill
//! goes on from the fillets and the faces with their tangent planes or
//! curvatures.

use super::super::general::{foot, GeneralError, FIT};
use super::cutter::{Cutter, Patch};
use super::ribbon::OpenEnd;
use super::setback::sides;
use crate::brep::{CoEdge, EdgeId, Face, FaceId, VertexId};
use crate::bspline::BsplineCurve;
use crate::curve::Curve;
use crate::gsd_ops::Continuity;
use crate::gsd_surface::{fill_corner, Chain, CornerFill, FaceEdge, FillSide, SupportFace};
use crate::surface::Surface;
use crate::tol;
use glam::{DVec2, DVec3};
use std::sync::Arc;

/// Contacts nearer than this are one point: no border between them.
const ONE_POINT: f64 = 0.4 * tol::LINEAR;
/// Places along a side at which its support is told.
const SUPPORTS: usize = 16;
/// Points of a border on a curved face, tried in turn.
const BORDER_POINTS: [usize; 5] = [12, 24, 48, 96, 192];
/// Just inside a patch, in its own parameters.
const INSIDE: DVec2 = DVec2::splat(0.02);

/// What a side of the corner lies on.
enum On {
    /// The end of a fillet: the edge there, and whether the side runs along
    /// it.
    Fillet { edge: EdgeId, forward: bool },
    /// A face of the body, from one vertex to the next.
    Face {
        face: FaceId,
        from: VertexId,
        to: VertexId,
    },
}

/// One side of the corner, run with the corner on its left.
struct Side {
    curve: BsplineCurve,
    on: On,
    support: FillSide,
    /// The outward normal where the side starts.
    normal: DVec3,
}

/// The boundary of a corner.
pub(super) struct Hole {
    sides: Vec<Side>,
}

const CROSSED: GeneralError = GeneralError::Unsupported("the fillets that meet at this corner run into each other before their setbacks: give the corner larger setbacks or smaller radii");
const OTHER_FACE: GeneralError = GeneralError::Unsupported("the setback goes past the place where a face beside the edge ends and the next begins: use a smaller setback");
const NO_PATCH: GeneralError = GeneralError::Unsupported("no smooth patch closes the corner between these fillets: larger setbacks or radii nearer to each other leave it more room");
const ODD: GeneralError =
    GeneralError::Unsupported("the corner between the fillets could not be laid on its faces");

impl Hole {
    /// The boundary between `ends`, each with whether it is the last of its
    /// chain, in the order of the corner.
    pub fn new(
        cutter: &Cutter,
        ends: &[(OpenEnd, bool)],
        curvature: bool,
    ) -> Result<Hole, GeneralError> {
        let continuity = if curvature {
            Continuity::Curvature
        } else {
            Continuity::Tangent
        };
        let point = |v: VertexId| cutter.out.vertices[v];
        let mut out = Vec::new();
        for (k, (end, last)) in ends.iter().enumerate() {
            let (next, next_last) = &ends[(k + 1) % ends.len()];
            let (arrives, leaves) = sides(*last);
            let (there, _) = sides(*next_last);
            let face = end.faces[leaves];
            if next.faces[there] != face {
                return Err(OTHER_FACE);
            }
            let body = &cutter.out.faces[face];
            let normal = |p: DVec3| foot(body, p).1;
            let section = if *last {
                end.section.clone()
            } else {
                end.section.reversed()
            };
            let start = foot(&cutter.out.faces[end.faces[arrives]], section.start()).1;
            out.push(Side {
                support: support(&section, &end.surface, start, continuity),
                normal: start,
                curve: section,
                on: On::Fillet {
                    edge: end.edge,
                    forward: *last,
                },
            });
            let (from, to) = (end.v[leaves], next.v[there]);
            let (p, q) = (point(from), point(to));
            if p.distance(q) <= ONE_POINT {
                continue;
            }
            let border = border(body, [p, q], [end.ways[leaves], next.ways[there]])?;
            out.push(Side {
                support: support(&border, &body.surface, normal(p), continuity),
                normal: normal(p),
                curve: border,
                on: On::Face { face, from, to },
            });
        }
        Ok(Hole { sides: out })
    }

    /// The surfaces that close it.
    pub fn fill(&self) -> Result<CornerFill, GeneralError> {
        let boundary = Chain {
            curves: self.sides.iter().map(|s| s.curve.clone()).collect(),
            closed: true,
        };
        let supports: Vec<FillSide> = self.sides.iter().map(|s| s.support.clone()).collect();
        fill_corner(&boundary, &supports).map_err(|_| NO_PATCH)
    }

    /// Draws the boundary on the body and puts the `fill` in; `patches` are
    /// those of the fillets, whose edges at the corner are parted with it.
    pub fn close(
        &self,
        cutter: &mut Cutter,
        fill: CornerFill,
        patches: &mut [Patch],
    ) -> Result<Vec<Patch>, GeneralError> {
        let n = self.sides.len();
        let one = n == 4;
        // The middle of side `k` as the patches have it.
        let middle = |k: usize| {
            let p = &fill.patches[k];
            let d = p.domain();
            p.eval(DVec2::new(d[0][1], d[1][0]))
        };
        let mut runs: Vec<Vec<CoEdge>> = Vec::new();
        for (k, side) in self.sides.iter().enumerate() {
            let at = (!one).then(|| middle(k));
            let run = match side.on {
                On::Fillet { edge, forward } => parted(cutter, edge, forward, at, patches)?,
                On::Face { face, from, to } => {
                    let run = drawn(cutter, side, face, [from, to], at)?;
                    run.iter().for_each(|&ce| cutter.cut(ce));
                    run
                }
            };
            runs.push(run);
        }
        let mut loops: Vec<Vec<CoEdge>> = Vec::new();
        if one {
            loops.push(runs.concat());
        } else {
            let p = &fill.patches[0];
            let d = p.domain();
            let centre = p.eval(DVec2::new(d[0][1], d[1][1]));
            let centre = cutter.out.add_vertex(centre);
            let mut spokes = Vec::new();
            for (k, p) in fill.patches.iter().enumerate() {
                let c = p.iso(0, p.domain()[0][1]).map_err(|_| ODD)?;
                let range = c.domain();
                let from = far_end(cutter, runs[k][0]);
                let curve = Curve::Bspline(Arc::new(c));
                spokes.push(cutter.out.add_edge(curve, range, from, centre, false));
            }
            for k in 0..n {
                let before = (k + n - 1) % n;
                loops.push(vec![
                    runs[k][0],
                    CoEdge::fwd(spokes[k]),
                    CoEdge::rev(spokes[before]),
                    runs[before][1],
                ]);
            }
        }
        let made = fill.patches.into_iter().zip(loops).enumerate();
        Ok(made
            .map(|(k, (p, lp))| {
                let d = p.domain();
                let [lo, hi] = [0, 1].map(|i| DVec2::new(d[0][i], d[1][i]));
                Patch {
                    at: p.eval(lo + (hi - lo) * INSIDE),
                    surface: Surface::Bspline(Arc::new(p)),
                    outward: self.sides[k].normal,
                    loops: vec![lp],
                }
            })
            .collect())
    }
}

fn far_end(cutter: &Cutter, ce: CoEdge) -> VertexId {
    let e = &cutter.out.edges[ce.edge];
    if ce.reversed {
        e.start
    } else {
        e.end
    }
}

/// The edge at the end of a fillet as the corner runs along it, parted at
/// `at`; the fillets' loops in `patches` take both pieces.
fn parted(
    cutter: &mut Cutter,
    edge: EdgeId,
    forward: bool,
    at: Option<DVec3>,
    patches: &mut [Patch],
) -> Result<Vec<CoEdge>, GeneralError> {
    let ce = |edge: EdgeId| CoEdge {
        edge,
        reversed: !forward,
    };
    let Some(at) = at else {
        return Ok(vec![ce(edge)]);
    };
    let rest = cutter.part_new(edge, at).ok_or(ODD)?;
    for lp in patches.iter_mut().flat_map(|p| &mut p.loops) {
        let Some(k) = lp.iter().position(|c| c.edge == edge) else {
            continue;
        };
        if lp[k].reversed {
            lp.insert(k, CoEdge::rev(rest));
        } else {
            lp.insert(k + 1, CoEdge::fwd(rest));
        }
    }
    Ok(if forward {
        vec![ce(edge), ce(rest)]
    } else {
        vec![ce(rest), ce(edge)]
    })
}

/// The border `side` drawn on its face, in two pieces when `at` parts it.
fn drawn(
    cutter: &mut Cutter,
    side: &Side,
    face: FaceId,
    [from, to]: [VertexId; 2],
    at: Option<DVec3>,
) -> Result<Vec<CoEdge>, GeneralError> {
    let curve = Curve::Bspline(Arc::new(side.curve.clone()));
    let [a, b] = side.curve.domain();
    let Some(at) = at else {
        let e = cutter.draw(face, curve, [a, b], from, to);
        return Ok(vec![CoEdge::fwd(e)]);
    };
    let (m, on) = side.curve.closest(at);
    if m <= a || m >= b {
        return Err(ODD);
    }
    let v = cutter.vertex(face, on);
    let first = cutter.draw(face, curve.clone(), [a, m], from, v);
    let second = cutter.draw(face, curve, [m, b], v, to);
    Ok(vec![CoEdge::fwd(first), CoEdge::fwd(second)])
}

/// What a side along `curve` asks of the fill: to go on from `surface`,
/// which lies on its right; `outward` is the way out of the material where
/// the curve starts.
fn support(
    curve: &BsplineCurve,
    surface: &Surface,
    outward: DVec3,
    continuity: Continuity,
) -> FillSide {
    let normal = |p: DVec3| surface.normal(surface.project(p)).normalize_or_zero();
    let sign = if normal(curve.start()).dot(outward) < 0.0 {
        -1.0
    } else {
        1.0
    };
    let [a, b] = curve.domain();
    let edges = (0..SUPPORTS)
        .map(|i| {
            let x = a + (b - a) * (i as f64 + 0.5) / SUPPORTS as f64;
            let at = curve.eval(x);
            let t = curve.d1(x).normalize_or_zero();
            FaceEdge {
                at,
                t,
                into: t.cross(normal(at) * sign).normalize_or_zero(),
            }
        })
        .collect();
    FillSide {
        continuity,
        faces: vec![SupportFace {
            surface: surface.clone(),
            edges,
        }],
    }
}

/// The curve on `face` from `ends[0]` to `ends[1]` that goes on from the
/// contact lines there, which run into the corner along `ways`.
fn border(face: &Face, ends: [DVec3; 2], ways: [DVec3; 2]) -> Result<BsplineCurve, GeneralError> {
    let [p, q] = ends;
    let [s, t] = ways;
    let n = foot(face, 0.5 * (p + q)).1;
    let chord = p.distance(q);
    // p + a s = q + b t, as seen along the normal.
    let turn = n.dot(s.cross(t));
    let (a, b) = if turn.abs() > 1e-9 {
        (
            n.dot((q - p).cross(t)) / turn,
            n.dot((q - p).cross(s)) / turn,
        )
    } else {
        (f64::INFINITY, f64::INFINITY)
    };
    let slack = -10.0 * tol::LINEAR;
    if a < slack || b < slack {
        return Err(CROSSED);
    }
    // The share of the way to the crossing a circle's arc of this turn has.
    let angle = s.angle_between(-t);
    let share = if angle > 1e-6 {
        4.0 / 3.0 * (0.25 * angle).tan() / (0.5 * angle).tan()
    } else {
        2.0 / 3.0
    };
    // Where one end is farther from the crossing the curve keeps to its line
    // until it is as near as the other: a corner drawn out bends no sharper.
    let short = a.min(b);
    let reach = |x: f64| (x - (1.0 - share) * short).clamp(0.05 * chord, chord);
    let bend = BsplineCurve::bezier(vec![p, p + s * reach(a), q + t * reach(b), q], None)
        .map_err(|_| ODD)?;
    if matches!(face.surface, Surface::Plane(_)) {
        return Ok(bend);
    }
    on_surface(face, &bend).ok_or(ODD)
}

/// `bend` laid on the surface of `face`, leaving its ends the same way.
fn on_surface(face: &Face, bend: &BsplineCurve) -> Option<BsplineCurve> {
    let [a, b] = bend.domain();
    let ends = [bend.d1(a), bend.d1(b)];
    for n in BORDER_POINTS {
        let at: Vec<f64> = (0..=n).map(|i| a + (b - a) * i as f64 / n as f64).collect();
        let mut points: Vec<DVec3> = at.iter().map(|&x| foot(face, bend.eval(x)).0).collect();
        points[0] = bend.start();
        points[n] = bend.end();
        let c = BsplineCurve::interpolate_clamped(&points, &at, ends).ok()?;
        let off = at.windows(2).map(|w| {
            let x = c.eval(0.5 * (w[0] + w[1]));
            foot(face, x).0.distance(x)
        });
        if off.fold(0.0, f64::max) <= FIT {
            return Some(c);
        }
    }
    None
}
