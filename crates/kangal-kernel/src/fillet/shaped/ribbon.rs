// SPDX-License-Identifier: AGPL-3.0-or-later
//! Laying a fillet on the body: its faces, one or several in a row
//! ([`Ribbon`]), the edges they share with the faces beside them, and what
//! closes the fillet at its ends (docs/design/fillet-options.md §3).

use super::super::general::{GeneralError, Section};
use super::super::open::{arc_curve, marched, Cut};
use super::super::profile::SectionShape;
use super::super::skin::Skin;
use super::cutter::{Cutter, Patch};
use super::exact;
use crate::brep::{CoEdge, EdgeId, Face, FaceId, VertexId};
use crate::bspline::BsplineCurve;
use crate::curve::{Curve, Line};
use crate::surface::Surface;
use crate::tol;
use glam::{DMat3, DVec2, DVec3};
use std::sync::Arc;

/// Points along the curve where a wall cuts a face beside the edge.
const WALL_POINTS: usize = 16;

/// Where a row of contacts lies.
pub(super) enum Lie<'a> {
    /// On the faces of its side, crossing from one to the next (or a seam)
    /// at the edges `breaks`, with the row's parameter there.
    Faces {
        breaks: Vec<(f64, EdgeId)>,
        face_at: Box<dyn Fn(f64) -> FaceId + 'a>,
    },
    /// On these edges of the faces, which the fillet keeps.
    Edges(&'a [EdgeId], Vec<FaceId>),
}

/// One face of a fillet to be.
pub(super) struct Ribbon<'a> {
    pub skin: Skin,
    pub lies: [Lie<'a>; 2],
    /// The filleted edges it runs along.
    pub edges: Vec<EdgeId>,
    pub shape: SectionShape,
    /// The outward direction at the middle of the ribbon.
    pub outward: DVec3,
}

/// Where a fillet that is stopped ends on the edge.
pub(super) struct Stop {
    /// The place on the edge.
    pub edge: EdgeId,
    pub q: DVec3,
    /// The faces beside the edge there.
    pub faces: [FaceId; 2],
    /// The surface the end face lies on, and its outward direction at `q`.
    pub wall: Face,
    pub outward: DVec3,
}

/// What closes a fillet at an end.
pub(super) enum Finish {
    /// The face the edge ends on, with the vertex where it does.
    Face(FaceId, Option<VertexId>, Cut),
    /// A new face across the edge.
    Wall(Box<Stop>, Cut),
    /// The patch of a corner, still to be made.
    Corner(Cut),
}

/// An end of a fillet a corner's patch goes on from.
pub(super) struct OpenEnd {
    /// The edge across the fillet, from the contact on side 0 to the one on
    /// side 1.
    pub edge: EdgeId,
    pub v: [VertexId; 2],
    /// The same as a curve, and the fillet's surface there.
    pub section: BsplineCurve,
    pub surface: Surface,
    /// Per side, the way the contacts go on into the corner, and the face
    /// they lie on.
    pub ways: [DVec3; 2],
    pub faces: [FaceId; 2],
}

/// What [`lay`] makes.
pub(super) struct Laid {
    pub patches: Vec<(Patch, Part)>,
    /// The ends left to a corner: at the start and at the end.
    pub open: [Option<OpenEnd>; 2],
}

/// What a new face is.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Part {
    /// Along these edges.
    Ribbon(Vec<EdgeId>),
    /// The end face at the start (0) or the end (1).
    End(usize),
}

const ODD: GeneralError =
    GeneralError::Unsupported("the fillet meets its faces in a way not supported yet");

/// The radius of the ball of a circular section.
pub(super) fn radius_of(sec: &Section) -> f64 {
    let [a, m, b] = sec.pts;
    // The tangent from the corner to a contact over the tangent of half the
    // arc's angle.
    let half = 0.5 * a.distance(b);
    let rise = (0.5 * (a + b)).distance(m);
    half * m.distance(a) / rise
}

/// The curve across a ribbon at its sample `i`.
fn across(r: &Ribbon, i: usize) -> Result<(Curve, [f64; 2]), GeneralError> {
    if r.shape == SectionShape::Circular {
        let sec = &r.skin.profiles[i].sec;
        return Ok(arc_curve(sec, radius_of(sec)));
    }
    if r.shape == SectionShape::Flat {
        let [a, _, b] = r.skin.profiles[i].sec.pts;
        return Ok((Curve::Line(Line::through(a, b)), [0.0, a.distance(b)]));
    }
    let iso = r.skin.surface.iso(0, r.skin.u[i]).map_err(|_| ODD)?;
    let range = iso.domain();
    Ok((Curve::Bspline(Arc::new(iso)), range))
}

/// The cut of a ribbon at its first or last sample, across it.
pub(super) fn square(r: &Ribbon, last: bool) -> Result<Cut, GeneralError> {
    let i = if last { r.skin.s.len() - 1 } else { 0 };
    let sec = &r.skin.profiles[i].sec;
    let (curve, range) = across(r, i)?;
    Ok(Cut {
        u: [r.skin.u[i]; 2],
        contact: [sec.pts[0], sec.pts[2]],
        curve,
        range,
    })
}

/// Lays `ribbons`, each going on where the one before ends, on the body:
/// draws the curve around them on it and returns the new faces. Without
/// `ends` the last ribbon runs into the first (one alone closes on itself).
pub(super) fn lay(
    cutter: &mut Cutter,
    ribbons: Vec<Ribbon>,
    ends: Option<[Finish; 2]>,
) -> Result<Laid, GeneralError> {
    let n = ribbons.len();
    let mut open = [None, None];
    for (k, end) in ends.iter().flatten().enumerate() {
        if let Finish::Corner(_) = end {
            open[k] = Some(going_on(&ribbons[[0, n - 1][k]], k == 1)?);
        }
    }
    // The faces beside the fillet at its two ends.
    let beside = [0, 1].map(|k: usize| {
        let r = &ribbons[[0, n - 1][k]];
        let [a, b] = r.skin.range();
        let u = [a, b][k];
        [0, 1].map(|side: usize| match &r.lies[side] {
            Lie::Faces { face_at, .. } => Some(face_at(u + (0.5 * (a + b) - u) * 1e-6)),
            Lie::Edges(..) => None,
        })
    });
    // Across the ribbons: vertices and edge at the start of each, and at the
    // end of the last.
    let mut lines: Vec<([VertexId; 2], EdgeId)> = Vec::new();
    // Where each ribbon's rows start and end.
    let mut spans: Vec<[[f64; 2]; 2]> = ribbons
        .iter()
        .map(|r| [[r.skin.range()[0]; 2], [r.skin.range()[1]; 2]])
        .collect();
    let vertices = |cutter: &mut Cutter, r: &Ribbon, u: [f64; 2], p: [DVec3; 2]| {
        [0, 1].map(|side| match &r.lies[side] {
            Lie::Faces { face_at, .. } => {
                // A little inside, where the face is not in doubt.
                let [a, b] = r.skin.range();
                let inside = u[side] + (0.5 * (a + b) - u[side]) * 1e-6;
                cutter.vertex(face_at(inside), p[side])
            }
            Lie::Edges(edges, faces) => edges
                .iter()
                .find_map(|&e| cutter.split(e, p[side]))
                .unwrap_or_else(|| cutter.vertex(faces[0], p[side])),
        })
    };
    let closed = ends.is_none();
    if let Some([first, last]) = &ends {
        spans[0][0] = finish_cut(first).u;
        spans[n - 1][1] = finish_cut(last).u;
    }
    for (i, r) in ribbons.iter().enumerate() {
        let (cut, at_face) = match (&ends, i) {
            (Some([first, _]), 0) => (None, Some(first)),
            _ => (Some(square(r, false)?), None),
        };
        let cut = match (&cut, at_face) {
            (Some(c), _) => c,
            (None, Some(f)) => finish_cut(f),
            _ => return Err(ODD),
        };
        let v = vertices(cutter, r, cut.u, cut.contact);
        let e = line_across(cutter, cut, v, at_face, closed && n == 1);
        lines.push((v, e));
    }
    if let Some([_, last]) = &ends {
        let cut = finish_cut(last);
        let v = vertices(cutter, &ribbons[n - 1], cut.u, cut.contact);
        let e = line_across(cutter, cut, v, Some(last), false);
        lines.push((v, e));
    }
    let mut made = Vec::new();
    for (i, r) in ribbons.into_iter().enumerate() {
        let (from, to) = (&lines[i], &lines[(i + 1) % lines.len()]);
        let [start, end] = spans[i];
        let exact = exact::recognised(&r);
        let mut sides = Vec::new();
        for side in 0..2 {
            let run = row(
                cutter,
                &r,
                &exact,
                side,
                [start[side], end[side]],
                [from.0[side], to.0[side]],
            )?;
            run.iter().for_each(|&ce| cutter.cut(ce));
            sides.push(run);
        }
        // Along side 1, back over the end, along side 0, and over the start.
        let mut lp = sides.remove(1);
        lp.push(CoEdge::rev(to.1));
        lp.extend(sides.remove(0));
        lp.push(CoEdge::fwd(from.1));
        let [a, b] = r.skin.range();
        let at = r.skin.surface.eval(DVec2::new(0.5 * (a + b), 0.5));
        let surface = match exact {
            Some(e) => e.surface,
            None => Surface::Bspline(Arc::new(r.skin.surface)),
        };
        let patch = Patch {
            surface,
            at,
            outward: r.outward,
            loops: vec![lp],
        };
        made.push((patch, Part::Ribbon(r.edges)));
    }
    for (k, end) in ends.into_iter().flatten().enumerate() {
        let line = if k == 0 { &lines[0] } else { &lines[n] };
        match end {
            Finish::Face(f, corner, _) => {
                cutter.cut(CoEdge {
                    edge: line.1,
                    reversed: k == 1,
                });
                for (side, beside) in beside[k].into_iter().enumerate() {
                    let v = line.0[side];
                    if let (Some(s), Some(corner)) = (beside, corner) {
                        if cutter.is_inside(v) {
                            past_corner(cutter, [s, f], [v, corner], side == k)?;
                        }
                    }
                }
            }
            Finish::Wall(stop, _) => {
                made.push((wall(cutter, &stop, line, k == 1)?, Part::End(k)));
            }
            Finish::Corner(_) => {
                if let Some(open) = &mut open[k] {
                    (open.v, open.edge) = *line;
                    open.surface = made[[0, n - 1][k]].0.surface.clone();
                }
            }
        }
    }
    Ok(Laid {
        patches: made,
        open,
    })
}

/// Where face `on` beside the fillet goes on past the face `end` that closes
/// it (a rib lower than the wall it stands on), the contact `v` lies inside
/// `on`: the two faces now meet between `v` and the `corner` the edge ended
/// at. `arriving`: the curve comes to the end along this side.
fn past_corner(
    cutter: &mut Cutter,
    [on, end]: [FaceId; 2],
    [v, corner]: [VertexId; 2],
    arriving: bool,
) -> Result<(), GeneralError> {
    let faces = [on, end].map(|f| cutter.out.faces[f].clone());
    let points = [v, corner].map(|v| cutter.out.vertices[v]);
    let (curve, range, _) = between(&faces[0], &faces[1], points[0], points[1]).ok_or(ODD)?;
    let own = cutter.draw(on, curve.clone(), range, v, corner);
    let other = cutter.draw(end, curve, range, v, corner);
    cutter.cut(CoEdge {
        edge: own,
        reversed: !arriving,
    });
    cutter.cut(CoEdge {
        edge: other,
        reversed: arriving,
    });
    cutter.same(own, other);
    Ok(())
}

/// The first (or last) end of `r` as a corner sees it; its edge and surface
/// are known once the ribbon is laid.
fn going_on(r: &Ribbon, last: bool) -> Result<OpenEnd, GeneralError> {
    let [a, b] = r.skin.range();
    let (u, onward) = if last { (b, 1.0) } else { (a, -1.0) };
    let mut faces = [0; 2];
    for (side, face) in faces.iter_mut().enumerate() {
        let Lie::Faces { face_at, .. } = &r.lies[side] else {
            return Err(GeneralError::Unsupported("an edge to keep runs into the corner where filleted edges meet (let it end before, or fillet without keeping it)"));
        };
        *face = face_at(u + (0.5 * (a + b) - u) * 1e-6);
    }
    Ok(OpenEnd {
        edge: 0,
        v: [0; 2],
        section: r.skin.surface.iso(0, u).map_err(|_| ODD)?,
        surface: Surface::Bspline(Arc::new(r.skin.surface.clone())),
        ways: [0, 1].map(|side| r.skin.rows[side].d1(u).normalize_or_zero() * onward),
        faces,
    })
}

fn finish_cut(f: &Finish) -> &Cut {
    match f {
        Finish::Face(_, _, cut) | Finish::Wall(_, cut) | Finish::Corner(cut) => cut,
    }
}

/// The edge along `cut` from side 0 to side 1, drawn on the face that closes
/// the fillet there, if there is one.
fn line_across(
    cutter: &mut Cutter,
    cut: &Cut,
    v: [VertexId; 2],
    finish: Option<&Finish>,
    seam: bool,
) -> EdgeId {
    let curve = cut.curve.clone();
    match finish {
        Some(Finish::Face(f, ..)) => cutter.draw(*f, curve, cut.range, v[0], v[1]),
        _ => cutter.out.add_edge(curve, cut.range, v[0], v[1], seam),
    }
}

/// The row of contacts of `side` between parameters `u` and vertices `v`,
/// run with what goes on its left: along the fillet on side 1, back on
/// side 0.
fn row(
    cutter: &mut Cutter,
    r: &Ribbon,
    exact: &Option<exact::Exact>,
    side: usize,
    u: [f64; 2],
    v: [VertexId; 2],
) -> Result<Vec<CoEdge>, GeneralError> {
    let (breaks, face_at) = match &r.lies[side] {
        Lie::Edges(edges, faces) => {
            let (from, to) = if side == 0 {
                (v[1], v[0])
            } else {
                (v[0], v[1])
            };
            return cutter
                .walk(edges, faces, from, to)
                .ok_or(GeneralError::Unsupported(
                "the edge to keep does not go on along the whole stretch the fillet reaches it on",
            ));
        }
        Lie::Faces { breaks, face_at } => (breaks, face_at),
    };
    let curve = &r.skin.rows[side];
    let mut splits = vec![(u[0], v[0])];
    for &(at, edge) in breaks {
        if at <= u[0] || at >= u[1] {
            continue;
        }
        let w = cutter.split(edge, curve.eval(at)).ok_or(ODD)?;
        if w != v[0] && w != v[1] {
            splits.push((at, w));
        }
    }
    splits.sort_by(|a, b| a.0.total_cmp(&b.0));
    splits.push((u[1], v[1]));
    let mut run = Vec::new();
    for w in splits.windows(2) {
        let ((a, va), (b, vb)) = (w[0], w[1]);
        let face = face_at(0.5 * (a + b));
        let (line, range) = match exact {
            Some(e) => e.row(side, [a, b]),
            None => (Curve::Bspline(Arc::new(curve.clone())), [a, b]),
        };
        let e = cutter.draw(face, line, range, va, vb);
        run.push(CoEdge {
            edge: e,
            reversed: side == 0,
        });
    }
    if side == 0 {
        run.reverse();
    }
    Ok(run)
}

/// The end face of a fillet stopped at `stop`: between the fillet's `line`
/// there and the two curves where its surface cuts the faces beside the
/// edge.
fn wall(
    cutter: &mut Cutter,
    stop: &Stop,
    line: &([VertexId; 2], EdgeId),
    last: bool,
) -> Result<Patch, GeneralError> {
    let q = cutter.split(stop.edge, stop.q).ok_or(ODD)?;
    let ([a, b], arc) = *line;
    // With what goes on the left: at the end of the fillet from side 1 over
    // the edge to side 0, at its start the other way.
    let mut lp = Vec::new();
    for (side, from, to) in if last {
        [(1, b, q), (0, q, a)]
    } else {
        [(0, a, q), (1, q, b)]
    } {
        let f = stop.faces[side];
        let face = cutter.out.faces[f].clone();
        let (p0, p1) = (cutter.out.vertices[from], cutter.out.vertices[to]);
        let (curve, range, mid) = between(&face, &stop.wall, p0, p1).ok_or(ODD)?;
        let ce = match cutter.along(from, to, mid) {
            Some(ce) => ce,
            None => CoEdge::fwd(cutter.draw(f, curve, range, from, to)),
        };
        cutter.cut(ce);
        lp.push(ce);
    }
    lp.push(CoEdge {
        edge: arc,
        reversed: !last,
    });
    Ok(Patch {
        surface: stop.wall.surface.clone(),
        at: stop.q,
        outward: stop.outward,
        loops: vec![lp],
    })
}

/// The curve where `face` and `wall` meet from `a` to `b`, points of both,
/// with its range and its middle.
fn between(face: &Face, wall: &Face, a: DVec3, b: DVec3) -> Option<(Curve, [f64; 2], DVec3)> {
    let mid = 0.5 * (a + b);
    if let (Surface::Plane(_), Surface::Plane(_)) = (&face.surface, &wall.surface) {
        return Some((Curve::Line(Line::through(a, b)), [0.0, a.distance(b)], mid));
    }
    let along = (b - a).try_normalize()?;
    let mut points = vec![a];
    for k in 1..WALL_POINTS {
        let o = a.lerp(b, k as f64 / WALL_POINTS as f64);
        points.push(meet(face, wall, o, along)?);
    }
    points.push(b);
    let mid = points[WALL_POINTS / 2];
    let (curve, range) = marched(&face.surface, &wall.surface, points);
    Some((curve, range, mid))
}

/// The point of both faces in the plane through `o` square to `along`,
/// nearest to `o`.
fn meet(face: &Face, wall: &Face, o: DVec3, along: DVec3) -> Option<DVec3> {
    let mut x = o;
    for _ in 0..60 {
        let [(d, n), (e, m)] = [face, wall].map(|f| {
            let uv = f.surface.project(x);
            let n = f.normal(uv);
            ((x - f.surface.eval(uv)).dot(n), n)
        });
        let off = DVec3::new(d, e, (x - o).dot(along));
        if off.length() <= 1e-3 * tol::PARAM {
            return Some(x);
        }
        let j = DMat3::from_cols(n, m, along).transpose();
        if j.determinant().abs() <= 1e-9 {
            return None;
        }
        x -= j.inverse() * off;
        if !x.is_finite() {
            return None;
        }
    }
    None
}
