// SPDX-License-Identifier: AGPL-3.0-or-later
//! Puts the turned bodies and the blades together (docs/design/bladed-wheel.md).
//!
//! The blades' feet become the inner loops of the wall they stand on. Where
//! the blades end on the rim, their feet are part of the wall's outer loop
//! instead, and the rim circle is cut into arcs between and under them. The
//! wall is opened by one seam that winds through the passage beside the
//! first blade, so it never meets a foot.

use super::body::{cut_circle, WallFace};
use super::maker::{path_ends, Maker};
use super::patches::{Fit, Patches};
use super::seam::{Beside, Midway};
use super::{Built, Outer, Turned, TurnedFace, Wheel, WheelError, WheelFace};
use crate::blade::camber::turned;
use crate::blade::{Camber, Wall};
use glam::{DVec2, DVec3};
use kangal_kernel::brep::{CoEdge, Curve, EdgeId, Solid, VertexId};
use kangal_kernel::bspline::BsplineCurve;
use std::collections::HashMap;
use std::f64::consts::TAU;
use std::sync::Arc;

/// Builds the wheel. The first blade of the first row stands where its
/// camber says, the others follow in even steps.
pub fn build(wheel: &Wheel) -> Result<Built, WheelError> {
    let first = wheel.rows.first().ok_or(WheelError::BadValue("rows"))?;
    if first.count < 2 || wheel.rows.iter().any(|r| r.count != first.count) {
        return Err(WheelError::BadValue("count"));
    }
    let (outer, ring) = match &wheel.outer {
        Outer::Tip(w) => (w, None),
        Outer::Ring(t) => (&t.wall, Some(t)),
    };
    let laid = lay_out(wheel, outer)?;
    let walls: Vec<(&Turned, usize)> = std::iter::once((&wheel.hub, 0))
        .chain(ring.map(|r| (r, 1)))
        .collect();
    for (body, which) in &walls {
        room(body, *which, &laid, wheel.rim.is_some())?;
    }
    let camber = &first.skin.shape().camber;
    let cambers = wheel.cambers();
    let on: Vec<usize> = walls.iter().map(|w| w.1).collect();
    let gap = Midway::clear(&laid, &cambers, first.count, &on, Beside::Next);
    let (mut m, found) = bodies(&walls, camber, gap)?;
    for (r, (row, patches)) in wheel.rows.iter().zip(&laid).enumerate() {
        m.crown(r, row, patches, wheel.rows.len());
    }
    let arcs = walls
        .iter()
        .zip(&found)
        .map(|(&(body, which), &wall)| {
            Opening {
                body,
                which,
                wall,
                camber,
                gap,
            }
            .join(&mut m, wheel.rim.is_some())
        })
        .collect::<Result<Vec<_>, _>>()?;
    m.close_ends(outer, ring.is_none(), wheel.rim, &arcs)?;
    m.finish()
}

/// One blade of every row, clear of its neighbours.
pub(super) fn lay_out(wheel: &Wheel, outer: &Wall) -> Result<Vec<Patches>, WheelError> {
    let laid = wheel
        .rows
        .iter()
        .map(|row| {
            Fit {
                skin: &row.skin,
                hub: &wheel.hub.wall,
                outer,
                rim: wheel.rim,
            }
            .patches()
        })
        .collect::<Result<Vec<_>, _>>()?;
    apart(&laid, wheel.rows[0].count)?;
    Ok(laid)
}

/// The feet stand clear of the rims of their wall.
fn room(body: &Turned, which: usize, laid: &[Patches], cut: bool) -> Result<(), WheelError> {
    const CLEAR: f64 = 1e-4;
    for p in laid {
        let [front, back] = p.feet[which];
        if front < CLEAR || (!cut && back > body.end - CLEAR) {
            return Err(WheelError::OverEdge);
        }
    }
    Ok(())
}

/// Neighbouring feet (and heads) leave a gap between them.
fn apart(laid: &[Patches], count: usize) -> Result<(), WheelError> {
    let step = TAU / (count * laid.len()) as f64;
    for (r, p) in laid.iter().enumerate() {
        let next = &laid[(r + 1) % laid.len()];
        for outer in [false, true] {
            if !p.outline(outer).clears(&next.outline(outer), step) {
                return Err(WheelError::BladesTouch);
            }
        }
    }
    Ok(())
}

/// The turned bodies side by side, their seams opened where the passage
/// beside the first blade ends, and their walls.
fn bodies(
    walls: &[(&Turned, usize)],
    camber: &Camber,
    gap: Midway,
) -> Result<(Maker, Vec<WallFace>), WheelError> {
    let mut parts = Vec::new();
    for &(body, which) in walls {
        let [m, angle] = camber.on_wall(which as f64, body.end);
        let end = angle + gap.at(m);
        parts.push(body.solid(end)?);
    }
    let solid = Solid::side_by_side(&parts.iter().map(|p| &p.0).collect::<Vec<_>>());
    let mut faces = Vec::new();
    let mut found = Vec::new();
    for (&(body, which), (_, tags)) in walls.iter().zip(&parts) {
        let at = tags.iter().position(|t| *t == TurnedFace::Wall);
        let face = faces.len() + at.ok_or(WheelError::BadValue("wall"))?;
        let wall = WallFace::find(&solid, face, body).ok_or(WheelError::BadValue("wall"))?;
        found.push(wall);
        faces.extend(tags.iter().map(|&t| match which {
            0 => WheelFace::Hub(t),
            _ => WheelFace::Ring(t),
        }));
    }
    let maker = Maker {
        solid,
        faces,
        blades: Vec::new(),
    };
    Ok((maker, found))
}

/// A wall to be opened for the blades on it: the hub (0) or the ring (1).
struct Opening<'a> {
    body: &'a Turned,
    which: usize,
    wall: WallFace,
    camber: &'a Camber,
    gap: Midway,
}

impl Opening<'_> {
    /// Opens a wall for the feet on it. Returns, for every blade that ends
    /// on the rim, the arc under it as the wall would run it.
    fn join(&self, m: &mut Maker, cut: bool) -> Result<Vec<CoEdge>, WheelError> {
        let (body, which, wall) = (self.body, self.which, self.wall);
        let (s, blades) = (&mut m.solid, &m.blades);
        // The rim: arcs between and under the blades.
        let mut under: HashMap<EdgeId, usize> = HashMap::new();
        if cut {
            let ends: Vec<[VertexId; 2]> = blades
                .iter()
                .map(|b| path_ends(s, &b.feet[which]))
                .collect();
            let marks: Vec<VertexId> = ends.iter().flatten().copied().collect();
            for arc in cut_circle(s, wall.rims[1], &marks) {
                let (a, b) = (s.edges[arc].start, s.edges[arc].end);
                let blade = ends.iter().position(|e| *e == [a, b] || *e == [b, a]);
                if let Some(k) = blade {
                    under.insert(arc, k);
                }
            }
            if under.len() != blades.len() {
                return Err(WheelError::BladesTouch);
            }
        }
        let mut arcs = vec![CoEdge::fwd(0); if cut { blades.len() } else { 0 }];
        let mut around = |lp: Vec<CoEdge>| -> Result<Vec<CoEdge>, WheelError> {
            let mut out = Vec::new();
            for c in lp {
                match under.get(&c.edge) {
                    None => out.push(c),
                    Some(&k) => {
                        arcs[k] = c;
                        out.extend(&blades[k].feet[which]);
                    }
                }
            }
            Ok(out)
        };
        let loops = if let Some(seam) = wall.seam {
            let start = s.edges[wall.rims[0]].start;
            let end = s.edges[wall.rims[1]].start;
            let line = |t: f64| {
                let [m, angle] = self.camber.on_wall(which as f64, t);
                turned(body.wall.line.point(t), angle + self.gap.at(m))
            };
            let curve = curve_on_wall(line, body)?;
            let first = curve.start();
            let start = if s.vertices[start].distance(first) < 1e-7 {
                start
            } else {
                let v = s.add_vertex(first);
                cut_circle(s, wall.rims[0], &[v]);
                v
            };
            let e = &mut s.edges[seam];
            e.curve = Curve::Bspline(Arc::new(curve));
            [e.t0, e.t1] = [0.0, 1.0];
            [e.start, e.end] = [start, end];
            let old = &s.faces[wall.face].loops[0];
            let at: Vec<usize> = (0..old.len()).filter(|&i| old[i].edge == seam).collect();
            let [i, j] = at[..] else {
                return Err(WheelError::BadValue("wall"));
            };
            let inner = old[i + 1..j].to_vec();
            let outer: Vec<CoEdge> = old[j + 1..].iter().chain(&old[..i]).copied().collect();
            let on = |v: VertexId, p: &[CoEdge]| p.iter().position(|&c| s.coedge_start(c) == v);
            let (a, b) = if on(start, &inner).is_some() {
                (inner, outer)
            } else {
                (outer, inner)
            };
            let from = |mut p: Vec<CoEdge>, v: VertexId| {
                let k = on(v, &p).ok_or(WheelError::BadValue("wall"))?;
                p.rotate_left(k);
                Ok(p)
            };
            let mut lp = from(a, start)?;
            lp.push(CoEdge::fwd(seam));
            lp.extend(around(from(b, end)?)?);
            lp.push(CoEdge::rev(seam));
            vec![lp]
        } else {
            let old = s.faces[wall.face].loops.clone();
            old.into_iter().map(around).collect::<Result<Vec<_>, _>>()?
        };
        s.faces[wall.face].loops = loops;
        if !cut {
            let holes = blades.iter().map(|b| b.feet[which].clone());
            s.faces[wall.face].loops.extend(holes);
        }
        Ok(arcs)
    }
}

/// The curve through `line(t)` along the wall, close enough to it.
fn curve_on_wall(line: impl Fn(f64) -> DVec3, body: &Turned) -> Result<BsplineCurve, WheelError> {
    let bad = |_| WheelError::BadValue("wall");
    let mut n = 24;
    loop {
        let us: Vec<f64> = (0..=n).map(|i| f64::from(i) / f64::from(n)).collect();
        let points: Vec<DVec3> = us.iter().map(|u| line(u * body.end)).collect();
        let c = BsplineCurve::interpolate_at(&points, &us, 5, false).map_err(bad)?;
        let mut off = us.windows(2).map(|w| {
            let u = 0.5 * (w[0] + w[1]);
            let p = c.eval(u);
            let q = DVec2::new(p.truncate().length(), p.z);
            let t = body.wall.line.closest_from(q, u * body.end);
            body.wall.line.point(t).distance(q)
        });
        if off.all(|d| d < 4e-7) || n > 300 {
            return Ok(c);
        }
        n *= 2;
    }
}
