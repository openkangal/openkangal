// SPDX-License-Identifier: AGPL-3.0-or-later
//! A fillet or chamfer along an open chain of edges by direct B-rep surgery:
//! the variable radius fillet of a vertical edge of a block, the edge of a
//! cast housing running from its floor to its top
//! (docs/design/fillet-variable.md), a free-form edge, a rim running over an
//! earlier corner round (docs/design/fillet-general.md §8).
//!
//! The chain runs between two sides `A` and `B`, each one face or several
//! meeting smoothly at edges that end on the chain, and ends at two vertices.
//! At each end vertex a third face `E` closes the corner. Where `E` is a
//! plane square to the chain (the floor or the top of a block) the last
//! section lies in it, and its arc becomes a circle edge of `E`. Any other
//! `E` (a wall the edge runs into at an angle, a curved one) trims the
//! fillet: the sections go on past it, and the edge is the curve where the
//! swept surface crosses it. The two edges `A ∩ E` and `B ∩ E` are shortened
//! to the contacts, and a rational B-spline face (sections interpolated
//! along the chain, rows 0 and 2 the contacts) replaces the chain.

use super::fit::{arc_mid, no_ball};
use super::general::{
    centre_of, foot, out_dir, Chain, Crossing, Ctx, GeneralError, Kind, LawSpec, Section,
};
use super::profile::Profile;
use super::skin::{skin, Skin};
use crate::brep::{CoEdge, EdgeId, Face, FaceId, Solid, VertexId};
use crate::check::check_solid;
use crate::curve::{nearest_periodic, Circle, Curve, Line};
use crate::face_grid::FaceGrid;
use crate::intersect::{self, MarchedCurve};
use crate::surface::Surface;
use glam::{DVec2, DVec3};
use std::sync::Arc;

/// Chain parameters nearer than this are one place.
const SAME_PLACE: f64 = 1e-9;
/// Points of the curve where a face trims the end of the surface.
const CUT_POINTS: usize = 32;

/// One end of the chain: its vertex, the face closing it and the edges of
/// that face from the vertex along `A` and `B`.
pub(super) struct End {
    vertex: VertexId,
    pub face: FaceId,
    along: [EdgeId; 2],
    /// The face is a plane square to the chain.
    pub square: bool,
}

/// Where the swept surface ends at an end of the chain.
pub(super) struct Cut {
    /// The surface parameter of each contact row there, and the contacts.
    pub u: [f64; 2],
    pub contact: [DVec3; 2],
    /// The section's edge, from the first contact to the second.
    pub curve: Curve,
    pub range: [f64; 2],
}

/// A row of contacts cut where its side changes face (or crosses a seam):
/// the pieces are edges from one split to the next.
struct Row {
    /// Surface parameter and vertex of every split, both ends included.
    splits: Vec<(f64, VertexId)>,
    /// The chain vertex each split belongs to (`0` and the number of edges
    /// at the ends).
    at: Vec<usize>,
    /// The edge from split `i` to split `i + 1`.
    pieces: Vec<EdgeId>,
}

/// The fillet or chamfer `kind` of the open `chain`, a fillet with the law
/// `law` when given; the new solid and its new face.
pub(crate) fn sweep_open(
    solid: &Solid,
    chain: &Chain,
    kind: Kind,
    law: Option<&LawSpec>,
) -> Result<(Solid, FaceId), GeneralError> {
    let un = GeneralError::Unsupported;
    if chain.closed {
        return Err(un("the chain is closed"));
    }
    let k = chain.edges.len() as f64;
    let ctx = context(solid, chain, kind, law, true)?;
    super::turns_back::lines_run_on(&ctx, chain, None)?;
    let ends: Vec<End> = [0.0, k]
        .iter()
        .map(|&s| end_at(solid, chain, s))
        .collect::<Result<_, _>>()?;
    let cross = super::general::crossings(&ctx)?;
    let past = [
        run_past(&ctx, solid, &ends[0], 0.0)?,
        run_past(&ctx, solid, &ends[1], k)?,
    ];
    let made = sections(&ctx, chain, &cross, past)?;
    let (s, u) = (&made.s, &made.u);
    let cuts = [
        end_cut(&ctx, solid, &ends[0], &made, kind, false)?,
        end_cut(&ctx, solid, &ends[1], &made, kind, true)?,
    ];
    stays_on_faces(solid, chain, &cross, &made, &cuts)?;
    let mut out = solid.clone();
    // Contacts at both ends: [end][side].
    let mut contact = [[0usize; 2]; 2];
    for (n, end) in ends.iter().enumerate() {
        for side in 0..2 {
            let v = out.add_vertex(cuts[n].contact[side]);
            contact[n][side] = v;
            let e = end.along[side];
            shorten(&mut out, e, solid.edges[e].start == end.vertex, v).map_err(|off| {
                if off {
                    un("the fillet's end section does not lie on the face closing the chain")
                } else {
                    let mut faces = chain.faces();
                    faces.push(end.face);
                    GeneralError::DoesNotFit(faces)
                }
            })?;
        }
    }
    // The contact rows, split where a side changes face, and the ends.
    let mut rows: Vec<Row> = Vec::new();
    for side in 0..2 {
        let mut row = Row {
            splits: vec![(cuts[0].u[side], contact[0][side])],
            at: vec![0],
            pieces: Vec::new(),
        };
        let mut own: Vec<_> = cross.iter().filter(|c| c.side == side).collect();
        own.sort_by(|a, b| a.s.total_cmp(&b.s));
        for c in own {
            let i = s
                .iter()
                .position(|x| (x - c.s).abs() <= SAME_PLACE)
                .ok_or(un(
                    "the fillet crosses a face boundary outside its sections",
                ))?;
            let v = out.add_vertex(made.profiles[i].sec.pts[side * 2]);
            shorten(&mut out, c.seam, c.at_start, v)
                .map_err(|_| GeneralError::DoesNotFit(chain.faces()))?;
            row.splits.push((u[i], v));
            row.at.push(c.at);
        }
        row.splits.push((cuts[1].u[side], contact[1][side]));
        row.at.push(chain.edges.len());
        let curve = Curve::Bspline(Arc::new(made.rows[side].clone()));
        for w in row.splits.clone().windows(2) {
            if w[1].0 - w[0].0 <= SAME_PLACE {
                return Err(GeneralError::DoesNotFit(chain.faces()));
            }
            let e = out.add_edge(curve.clone(), [w[0].0, w[1].0], w[0].1, w[1].1, false);
            row.pieces.push(e);
        }
        rows.push(row);
    }
    let arcs = [0usize, 1].map(|n| {
        let cut = &cuts[n];
        out.add_edge(
            cut.curve.clone(),
            cut.range,
            contact[n][0],
            contact[n][1],
            false,
        )
    });
    for (side, row) in rows.iter().enumerate() {
        for f in chain.side_faces(side) {
            rewrite(&mut out, chain, f, side, row)?;
        }
    }
    for (n, end) in ends.iter().enumerate() {
        close_end(&mut out, end, arcs[n], contact[n][0])?;
    }
    // The new face: each of its edges once, against its other use.
    let edges: Vec<EdgeId> = rows[0]
        .pieces
        .iter()
        .chain([&arcs[1]])
        .chain(&rows[1].pieces)
        .chain([&arcs[0]])
        .copied()
        .collect();
    let lp = closed_loop(&out, &edges)?;
    // Counterclockwise in (u, v) when row 0 (v = 0) runs along u: the
    // face's normal is then the surface's.
    let reversed = lp[0].reversed;
    let mid = 0.5 * k;
    let q = ctx.at(mid).0;
    let (_, na) = foot(ctx.chain_face(0, mid), q);
    let (_, nb) = foot(ctx.chain_face(1, mid), q);
    let um = made.u_at(mid);
    let n = made.surface.normal(DVec2::new(um, 0.5)) * if reversed { -1.0 } else { 1.0 };
    if n.dot(na + nb) <= 0.0 {
        return Err(un("the fillet face's orientation does not match its faces"));
    }
    let face = out.add_face(Surface::Bspline(Arc::new(made.surface)), reversed, vec![lp]);
    let shell = out
        .shells
        .iter()
        .position(|s| s.faces.contains(&chain.a))
        .unwrap_or(0);
    out.shells[shell].faces.push(face);
    super::general::drop_edges(&mut out, &chain.edges);
    check_solid(&out).map_err(GeneralError::Invalid)?;
    Ok((out, face))
}

/// The section maker along `chain`, once its edges are known to be convex
/// or concave all along; `unfold`: following the ball's own path where
/// planes square to the edge fold over.
pub(super) fn context<'a>(
    solid: &'a Solid,
    chain: &'a Chain,
    kind: Kind,
    law: Option<&LawSpec>,
    unfold: bool,
) -> Result<Ctx<'a>, GeneralError> {
    let un = GeneralError::Unsupported;
    let probe = Ctx::new(solid, chain, kind, true);
    let convex_at = |s: f64| -> Result<bool, GeneralError> {
        let (q, t) = probe.at(s);
        let (_, na) = foot(probe.chain_face(0, s), q);
        let (_, nb) = foot(probe.chain_face(1, s), q);
        let c = na.cross(t).dot(nb);
        if c.abs() <= 1e-6 {
            return Err(un("the faces are tangent along the edge"));
        }
        Ok(c < 0.0)
    };
    let convex = convex_at(0.5)?;
    let last = chain.edges.len() as f64;
    if !chain.closed && [0.0, last].iter().any(|&s| convex_at(s).is_err()) {
        return Err(un("the edge fades out at its end, where its faces become tangent (an earlier fillet meets another there): fillet this edge before those around its end"));
    }
    for j in 0..=(chain.edges.len() * 8) {
        if convex_at(j as f64 / 8.0)? != convex {
            return Err(un("the edge changes between convex and concave"));
        }
    }
    let mut ctx = Ctx::new(solid, chain, kind, convex);
    if let Some(spec) = law {
        ctx.set_law(spec).ok_or(un(
            "the radii do not make a law along the chain (two at one place, or one not positive)",
        ))?;
    }
    if unfold {
        ctx.unfold()?;
    }
    Ok(ctx)
}

/// Signed distance of `x` from `wall` (near its point `at`), positive beyond
/// it seen from the chain, whose direction out through it is `out`; `None`
/// when the chain runs along it.
pub(super) fn beyond(wall: &Face, at: DVec3, out: DVec3) -> Option<impl Fn(DVec3) -> f64 + '_> {
    let n = foot(wall, at).1.dot(out);
    (n.abs() > 0.1).then(|| {
        move |x: DVec3| {
            let (p, m) = foot(wall, x);
            (x - p).dot(m) * n.signum()
        }
    })
}

/// How far past the end of the chain at `s` (mm) the sections must go on
/// until a whole one lies beyond the face closing it; 0 where the last
/// section lies in that face.
fn run_past(ctx: &Ctx, solid: &Solid, end: &End, s: f64) -> Result<f64, GeneralError> {
    if end.square {
        return Ok(0.0);
    }
    let sign = if s <= 0.0 { -1.0 } else { 1.0 };
    let wall = (&solid.faces[end.face], solid.vertices[end.vertex]);
    until_beyond(&|d| ctx.section(s + sign * d), wall, ctx.at(s).1 * sign)
}

/// How far (mm) the sections, `section` at a distance past the chain's end,
/// must go on until a whole one lies beyond the face `wall`, which the chain
/// leaves through in direction `out` at the point given with it.
pub(super) fn until_beyond(
    section: &dyn Fn(f64) -> Option<Section>,
    (wall, at): (&Face, DVec3),
    out: DVec3,
) -> Result<f64, GeneralError> {
    let along = GeneralError::Unsupported("the edge runs along the face it ends on");
    let h = beyond(wall, at, out).ok_or(along)?;
    let first = section(0.0).ok_or_else(no_ball)?;
    let mut d = 0.25 * first.reach;
    for _ in 0..8 {
        let sec = section(d).ok_or_else(no_ball)?;
        let m = arc_mid(&sec);
        if [sec.pts[0], m, sec.pts[2]]
            .iter()
            .all(|&p| h(p) > 0.05 * first.reach)
        {
            return Ok(d);
        }
        d *= 1.6;
    }
    Err(GeneralError::Unsupported(
        "the fillet does not run out through the face the edge ends on",
    ))
}

/// Where the swept surface ends at `end` (the chain's last when `last`).
fn end_cut(
    ctx: &Ctx,
    solid: &Solid,
    end: &End,
    made: &Skin,
    kind: Kind,
    last: bool,
) -> Result<Cut, GeneralError> {
    let i = if last { made.s.len() - 1 } else { 0 };
    if end.square {
        let sec = &made.profiles[i].sec;
        let (curve, range) = section_curve(ctx, sec, kind, made.s[i]);
        return Ok(Cut {
            u: [made.u[i]; 2],
            contact: [sec.pts[0], sec.pts[2]],
            curve,
            range,
        });
    }
    let sign = if last { 1.0 } else { -1.0 };
    let wall = (&solid.faces[end.face], solid.vertices[end.vertex]);
    cut_off(made, wall, ctx.at(made.s[i]).1 * sign, last)
}

/// Where the face `wall` cuts the swept surface off at its end (the last
/// when `last`), the chain leaving through it in direction `out` at the
/// point given with it.
pub(super) fn cut_off(
    made: &Skin,
    (wall, at): (&Face, DVec3),
    out: DVec3,
    last: bool,
) -> Result<Cut, GeneralError> {
    let k = made.s.len() - 1;
    let odd = GeneralError::Unsupported(
        "the fillet does not cross the face the edge ends on in one curve",
    );
    let h = beyond(wall, at, out).ok_or(odd.clone())?;
    // On the line of the surface at `v`: the crossing nearest the end.
    let cross = |f: &dyn Fn(f64) -> DVec3| -> Option<f64> {
        let step = |j: usize| if last { k - j } else { j };
        let j = (1..=k).find(|&j| h(f(made.u[step(j)])) <= 0.0)?;
        let (mut inside, mut outside) = (made.u[step(j)], made.u[step(j - 1)]);
        for _ in 0..100 {
            let m = 0.5 * (inside + outside);
            if h(f(m)) <= 0.0 {
                inside = m;
            } else {
                outside = m;
            }
        }
        Some(0.5 * (inside + outside))
    };
    let u = [0, 1].map(|side| cross(&|u| made.rows[side].eval(u)));
    let [Some(ua), Some(ub)] = u else {
        return Err(odd);
    };
    let contact = [made.rows[0].eval(ua), made.rows[1].eval(ub)];
    let mut points = vec![contact[0]];
    for j in 1..CUT_POINTS {
        let v = j as f64 / CUT_POINTS as f64;
        let at = |u: f64| made.surface.eval(DVec2::new(u, v));
        points.push(at(cross(&at).ok_or(odd.clone())?));
    }
    points.push(contact[1]);
    let surface = Surface::Bspline(Arc::new(made.surface.clone()));
    let (curve, range) = marched(&surface, &wall.surface, points);
    Ok(Cut {
        u: [ua, ub],
        contact,
        curve,
        range,
    })
}

/// The curve through `points` of both `a` and `b`, and its range.
pub(super) fn marched(a: &Surface, b: &Surface, points: Vec<DVec3>) -> (Curve, [f64; 2]) {
    let region = intersect::End::Region;
    let curve = MarchedCurve::from_points(a, b, points, region, region);
    let range = curve.range();
    (Curve::Intersection(Arc::new(curve)), range)
}

/// The sections of `chain`, one at every crossing of `cross`, going on past
/// its ends by `past`, refined until the surface fits them halfway between.
fn sections(
    ctx: &Ctx,
    chain: &Chain,
    cross: &[Crossing],
    past: [f64; 2],
) -> Result<Skin, GeneralError> {
    let mut s: Vec<f64> = cross.iter().map(|c| c.s).collect();
    for i in 0..=(chain.edges.len() * 16) {
        let x = i as f64 / 16.0;
        if s.iter().all(|y| (x - y).abs() > SAME_PLACE) {
            s.push(x);
        }
    }
    let k = chain.edges.len() as f64;
    for j in 1..=4 {
        let f = j as f64 / 4.0;
        s.extend((past[0] > 0.0).then_some(-f * past[0]));
        s.extend((past[1] > 0.0).then_some(k + f * past[1]));
    }
    s.sort_by(f64::total_cmp);
    // Two sides may cross at one place.
    s.dedup_by(|a, b| (*a - *b).abs() <= SAME_PLACE);
    skin(
        &|x| ctx.section(x).map(Profile::plain),
        s,
        None,
        crate::parallel::worth_threads(ctx.solid),
    )
}

/// Every contact between the ends `cuts` lies on the face its side has
/// there: the sides change face at their crossings.
fn stays_on_faces(
    solid: &Solid,
    chain: &Chain,
    cross: &[Crossing],
    made: &Skin,
    cuts: &[Cut; 2],
) -> Result<(), GeneralError> {
    for side in 0..2 {
        let faces = &chain.sides[side];
        // The chain parameter each edge's face begins at.
        let from: Vec<f64> = (0..faces.len())
            .map(|i| {
                let c = cross.iter().find(|c| c.side == side && c.at == i && i > 0);
                c.map_or(i as f64, |c| c.s)
            })
            .collect();
        let mut grids: Vec<(FaceId, FaceGrid)> = Vec::new();
        for f in chain.side_faces(side) {
            let grid = FaceGrid::new(solid, f)
                .map_err(|_| GeneralError::Unsupported("a face of the edge cannot be sampled"))?;
            grids.push((f, grid));
        }
        for (j, profile) in made.profiles.iter().enumerate() {
            let (x, u) = (made.s[j], made.u[j]);
            if u < cuts[0].u[side] || u > cuts[1].u[side] {
                continue;
            }
            let i = from.iter().rposition(|f| *f <= x).unwrap_or(0);
            let p = profile.sec.pts[side * 2];
            let on = grids
                .iter()
                .find(|g| g.0 == faces[i])
                .is_some_and(|(_, g)| g.contains(g.uv_of(p)));
            if !on {
                return Err(GeneralError::DoesNotFit(chain.faces()));
            }
        }
    }
    Ok(())
}

/// Edge `e` cut back to vertex `v` at its start or its end. The error says
/// whether the vertex lies off the edge's curve (else beyond the edge).
pub(super) fn shorten(out: &mut Solid, e: EdgeId, at_start: bool, v: VertexId) -> Result<(), bool> {
    let p = out.vertices[v];
    let edge = &mut out.edges[e];
    let near = if at_start { edge.t0 } else { edge.t1 };
    let t = edge.curve.project(p);
    let t = match edge.curve.period() {
        Some(period) => nearest_periodic(t, near, period),
        None => t,
    };
    if edge.curve.eval(t).distance(p) > 1e-7 {
        return Err(true);
    }
    if at_start {
        edge.start = v;
        edge.t0 = t;
    } else {
        edge.end = v;
        edge.t1 = t;
    }
    if edge.t1 - edge.t0 <= 1e-9 {
        return Err(false);
    }
    Ok(())
}

/// The curve of an end section and its range: the ball's arc, or the
/// chamfer's segment.
fn section_curve(ctx: &Ctx, sec: &Section, kind: Kind, s: f64) -> (Curve, [f64; 2]) {
    let (pa, pb) = (sec.pts[0], sec.pts[2]);
    match kind {
        Kind::Fillet(radius) => arc_curve(sec, ctx.radius(s, radius)),
        Kind::Chamfer { .. } => (
            Curve::Line(Line {
                origin: pa,
                dir: (pb - pa).normalize(),
            }),
            [0.0, (pb - pa).length()],
        ),
    }
}

/// The arc of radius `r` of a ball's section, from side 0 to side 1, and its
/// range.
pub(super) fn arc_curve(sec: &Section, r: f64) -> (Curve, [f64; 2]) {
    let (pa, pb) = (sec.pts[0], sec.pts[2]);
    let center = centre_of(sec, r);
    let x = (pa - center).normalize();
    let y = ((pb - center) - x * (pb - center).dot(x)).normalize();
    let th = (pb - center).dot(y).atan2((pb - center).dot(x));
    let circle = Circle {
        center,
        x,
        y,
        radius: r,
    };
    (Curve::Circle(circle), [0.0, th])
}

/// The loop of face `f` on side `side` that runs along the chain, with the
/// pieces of `row` in place of the chain's edges.
fn rewrite(
    out: &mut Solid,
    chain: &Chain,
    f: FaceId,
    side: usize,
    row: &Row,
) -> Result<(), GeneralError> {
    let un = GeneralError::Unsupported;
    let odd = un("the chain meets its faces in a way not supported yet");
    let index = |ce: &CoEdge| chain.edges.iter().position(|&e| e == ce.edge);
    // The split at chain vertex `v`.
    let split = |v: usize| row.at.iter().position(|&a| a == v);
    for lp in &mut out.faces[f].loops {
        if !lp.iter().any(|ce| index(ce).is_some()) {
            continue;
        }
        let first = lp
            .iter()
            .position(|ce| index(ce).is_none())
            .ok_or(un("the chain is a whole loop of a face"))?;
        lp.rotate_left(first);
        let mut new = Vec::new();
        let mut i = 0;
        while i < lp.len() {
            if index(&lp[i]).is_none() {
                new.push(lp[i]);
                i += 1;
                continue;
            }
            let run: Vec<usize> = lp[i..].iter().map_while(index).collect();
            i += run.len();
            let (lo, hi) = (
                run.iter().copied().min().unwrap_or(0),
                run.iter().copied().max().unwrap_or(0) + 1,
            );
            let (Some(a), Some(b)) = (split(lo), split(hi)) else {
                return Err(odd);
            };
            // Side 0 runs along the chain, side 1 against it.
            if side == 0 {
                new.extend(row.pieces[a..b].iter().map(|&e| CoEdge::fwd(e)));
            } else {
                new.extend(row.pieces[a..b].iter().rev().map(|&e| CoEdge::rev(e)));
            }
        }
        *lp = new;
    }
    Ok(())
}

/// The face closing an end of the chain: the section's edge `arc` (from
/// the contact `first`) between its two shortened edges.
fn close_end(out: &mut Solid, end: &End, arc: EdgeId, first: VertexId) -> Result<(), GeneralError> {
    let edges = &out.edges;
    for lp in out.faces[end.face].loops.iter_mut() {
        for i in 0..lp.len() {
            let (x, y) = (lp[i], lp[(i + 1) % lp.len()]);
            if !(end.along.contains(&x.edge) && end.along.contains(&y.edge) && x.edge != y.edge) {
                continue;
            }
            // `x` now ends at a contact, `y` starts at the other.
            let ex = &edges[x.edge];
            let from = if x.reversed { ex.start } else { ex.end };
            let ce = if from == first {
                CoEdge::fwd(arc)
            } else {
                CoEdge::rev(arc)
            };
            lp.insert(i + 1, ce);
            return Ok(());
        }
    }
    Err(GeneralError::Unsupported(
        "the face closing the chain does not run through its end",
    ))
}

/// `edges` as one loop, each used against its other use in `out`, starting
/// with the first.
fn closed_loop(out: &Solid, edges: &[EdgeId]) -> Result<Vec<CoEdge>, GeneralError> {
    let un = GeneralError::Unsupported;
    let mut uses: Vec<CoEdge> = Vec::new();
    for &e in edges {
        let other = out
            .faces
            .iter()
            .flat_map(|f| f.loops.iter().flatten())
            .find(|ce| ce.edge == e)
            .ok_or(un("an edge of the fillet face is not used"))?;
        uses.push(CoEdge {
            edge: e,
            reversed: !other.reversed,
        });
    }
    let ends_of = |ce: &CoEdge| {
        let e = &out.edges[ce.edge];
        if ce.reversed {
            (e.end, e.start)
        } else {
            (e.start, e.end)
        }
    };
    let open = un("the fillet face's edges do not close");
    let mut lp = vec![uses.remove(0)];
    while !uses.is_empty() {
        let at = ends_of(&lp[lp.len() - 1]).1;
        let next = uses
            .iter()
            .position(|ce| ends_of(ce).0 == at)
            .ok_or(open.clone())?;
        lp.push(uses.remove(next));
    }
    if ends_of(&lp[lp.len() - 1]).1 != ends_of(&lp[0]).0 {
        return Err(open);
    }
    Ok(lp)
}

/// Whether one more face closes each end of the open `chain`; why not.
pub(super) fn closes(solid: &Solid, chain: &Chain) -> Result<(), &'static str> {
    for s in [0.0, chain.edges.len() as f64] {
        if let Err(GeneralError::Unsupported(what)) = end_at(solid, chain, s) {
            return Err(what);
        }
    }
    Ok(())
}

/// The end of `chain` at parameter `s` (0 or the number of edges).
pub(super) fn end_at(solid: &Solid, chain: &Chain, s: f64) -> Result<End, GeneralError> {
    let un = GeneralError::Unsupported;
    let k = chain.edges.len();
    // The faces of the edge that ends there.
    let [a, b] = [0, 1].map(|side| chain.sides[side][if s <= 0.0 { 0 } else { k - 1 }]);
    let vertex = chain.vertex(solid, if s <= 0.0 { 0 } else { k });
    let others: Vec<EdgeId> = (0..solid.edges.len())
        .filter(|g| !chain.edges.contains(g))
        .filter(|&g| solid.edges[g].start == vertex || solid.edges[g].end == vertex)
        .collect();
    let refuse = un(
        "the open chain must end where one more face closes the corner (two more edges at its end vertex)",
    );
    if others.len() != 2 {
        return Err(refuse);
    }
    let faces_of = |g: EdgeId| {
        let mut f = solid.edge_faces(g);
        f.sort_unstable();
        f.dedup();
        f
    };
    let mut along = [usize::MAX; 2];
    let mut closing = None;
    for &g in &others {
        let f = faces_of(g);
        if f.len() != 2 {
            return Err(refuse);
        }
        let (side, e) = if f.contains(&a) {
            (0, if f[0] == a { f[1] } else { f[0] })
        } else if f.contains(&b) {
            (1, if f[0] == b { f[1] } else { f[0] })
        } else {
            return Err(refuse);
        };
        if closing.is_some_and(|c| c != e) || along[side] != usize::MAX {
            return Err(refuse);
        }
        closing = Some(e);
        along[side] = g;
    }
    let face = closing.ok_or(refuse)?;
    // Square to the chain there.
    let e = if s <= 0.0 {
        chain.edges[0]
    } else {
        chain.edges[k - 1]
    };
    let t = out_dir(solid, e, vertex);
    let (_, n) = foot(&solid.faces[face], solid.vertices[vertex]);
    let square =
        matches!(solid.faces[face].surface, Surface::Plane(_)) && n.cross(t).length() <= 1e-9;
    Ok(End {
        vertex,
        face,
        along,
        square,
    })
}
