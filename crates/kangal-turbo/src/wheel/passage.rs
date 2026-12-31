// SPDX-License-Identifier: AGPL-3.0-or-later
//! What surrounds the blades: the room of the fluid in one sector of the
//! wheel, for a flow analysis, and the housing the wheel turns in.
//!
//! The passage reaches over the whole lines of hub and casing, from in
//! front of the blades to behind them. Its two sides run along the camber,
//! half a pitch beside a blade; one turned by the pitch is the other. The
//! gap over free tips belongs to it. All faces are made as those of a
//! cavity (as the wheel has them) and turned over at the end.

use super::body::surface_of;
use super::build::lay_out;
use super::maker::{path_ends, short_arc, Maker};
use super::patches::{place, through_grid};
use super::seam::{Beside, Midway};
use super::{Built, Outer, Turned, TurnedFace, Wheel, WheelError, WheelFace};
use crate::blade::camber::turned;
use crate::blade::{Meridian, Wall};
use glam::{DVec2, DVec3};
use kangal_kernel::brep::{CoEdge, Curve, EdgeId, Surface, VertexId};
use kangal_kernel::bspline::BsplineSurface;
use kangal_kernel::check_solid;
use kangal_kernel::curve::Circle;
use std::f64::consts::TAU;
use std::sync::Arc;

/// Intervals of a side along the flow; twice as many when they do not do, up
/// to `MOST`.
const ALONG: usize = 30;
const MOST: usize = 16 * ALONG;
const ACROSS: usize = 10;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PassageFace {
    Hub,
    Casing,
    /// Before and behind the blades.
    Front,
    Back,
    /// The periodic sides, the second one pitch on.
    Side,
    OtherSide,
}

/// The housing: the wall of the flow path, `thickness` thick.
pub fn casing(wheel: &Wheel, thickness: f64) -> Result<Built, WheelError> {
    if !(thickness.is_finite() && thickness > 1e-3) {
        return Err(WheelError::BadValue("wall"));
    }
    let cover = wheel
        .casing
        .shifted(|_| thickness)
        .ok_or(WheelError::BadValue("wall"))?;
    let body = Turned {
        wall: Wall {
            line: wheel.casing.clone(),
            side: -1.0,
            fillet: 0.0,
        },
        end: 1.0,
        outline: Vec::new(),
        cover: Some((cover, 1.0)),
    };
    let (solid, faces) = body.solid(0.0)?;
    check_solid(&solid).map_err(WheelError::Invalid)?;
    Ok(Built {
        solid,
        faces: faces
            .into_iter()
            .map(|f| match f {
                TurnedFace::Wall => WheelFace::Passage(PassageFace::Casing),
                other => WheelFace::Ring(other),
            })
            .collect(),
    })
}

/// The edges around the passage. First index: the side (or the end), second:
/// hub and casing (or front and back for `across`).
struct Frame {
    along: [[EdgeId; 2]; 2],
    across: [[EdgeId; 2]; 2],
    around: [[EdgeId; 2]; 2],
}

/// The fluid of one sector.
pub fn passage(wheel: &Wheel) -> Result<Built, WheelError> {
    let outer = match &wheel.outer {
        Outer::Tip(w) => w,
        Outer::Ring(t) => &t.wall,
    };
    // Tips that touch the casing stand on it.
    let attached = outer.line == wheel.casing;
    let laid = lay_out(wheel, outer)?;
    let mut m = Maker::default();
    for (r, (row, patches)) in wheel.rows.iter().zip(&laid).enumerate() {
        m.stand(row, patches, (r, wheel.rows.len()), 0);
    }
    let holes = feet(&mut m, wheel, attached);
    let arcs: Vec<Vec<CoEdge>> = holes.iter().map(|h| h.arcs.clone()).collect();
    m.close_ends(outer, !attached, wheel.rim, &arcs)?;

    let step = TAU / wheel.rows[0].count as f64;
    let count = wheel.rows[0].count;
    let gap = Midway::clear(&laid, &wheel.cambers(), count, &[0, 1], Beside::Last);
    let sides = [side(wheel, gap, 0.0)?, side(wheel, gap, step)?];
    let frame = frame(&mut m, &sides);
    walls(&mut m, wheel, sides, &frame, holes)?;
    m.solid.invert_faces();
    m.finish()
}

/// The feet of the blades on the hub, or their heads on the casing.
#[derive(Default)]
struct Holes {
    loops: Vec<Vec<CoEdge>>,
    /// Under blades cut at the rim: the arc, in the direction of the feet.
    arcs: Vec<CoEdge>,
}

fn feet(m: &mut Maker, wheel: &Wheel, attached: bool) -> Vec<Holes> {
    let mut out = Vec::new();
    for which in 0..if attached { 2 } else { 1 } {
        let mut holes = Holes::default();
        for b in &m.blades {
            let mut path = b.feet[which].clone();
            if let Some(radius) = wheel.rim {
                let [a, c] = path_ends(&m.solid, &path);
                let arc = short_arc(&mut m.solid, radius, a, c);
                path.push(CoEdge {
                    reversed: !arc.reversed,
                    ..arc
                });
                holes.arcs.push(arc);
            }
            holes.loops.push(path);
        }
        out.push(holes);
    }
    out
}

/// One side of the passage: along the flow, then from hub to casing.
fn side(wheel: &Wheel, gap: Midway, turn: f64) -> Result<Arc<BsplineSurface>, WheelError> {
    let camber = &wheel.rows[0].skin.shape().camber;
    let (hub, casing) = (&wheel.hub.wall.line, &wheel.casing);
    let point = |x: f64, s: f64| {
        let [a, b, c] = camber.across(x).map(|[m, angle]| angle - gap.at(m));
        let angle =
            a * (1.0 - s) * (1.0 - 2.0 * s) + b * 4.0 * s * (1.0 - s) + c * s * (2.0 * s - 1.0);
        turned(hub.point(x).lerp(casing.point(x), s), angle + turn)
    };
    let mut n = ALONG;
    loop {
        let at = |i: usize| place(i as f64 / n as f64);
        let grid: Vec<Vec<DVec3>> = (0..=n)
            .map(|i| {
                (0..=ACROSS)
                    .map(|j| point(at(i), j as f64 / ACROSS as f64))
                    .collect()
            })
            .collect();
        let s = through_grid(&grid)?;
        let near = |line: &Meridian, v: f64| {
            (0..n)
                .map(|i| {
                    let u = 0.5 * (at(i) + at(i + 1));
                    let p = s.eval(DVec2::new(u, v));
                    let q = DVec2::new(p.truncate().length(), p.z);
                    line.point(line.closest_from(q, u)).distance(q)
                })
                .all(|d| d < 4e-7)
        };
        if (near(hub, 0.0) && near(casing, 1.0)) || n >= MOST {
            return Ok(s);
        }
        n *= 2;
    }
}

fn frame(m: &mut Maker, sides: &[Arc<BsplineSurface>; 2]) -> Frame {
    let s = &mut m.solid;
    let v: Vec<[[VertexId; 2]; 2]> = sides
        .iter()
        .map(|f| [0.0, 1.0].map(|x| [0.0, 1.0].map(|h| s.add_vertex(f.eval(DVec2::new(x, h))))))
        .collect();
    let mut iso = |k: usize, dir: usize, at: usize, a: VertexId, b: VertexId| {
        let c = sides[k].iso(dir, at as f64).expect("an edge of the side");
        s.add_edge(Curve::Bspline(Arc::new(c)), [0.0, 1.0], a, b, false)
    };
    let along = [0, 1].map(|k| [0, 1].map(|h| iso(k, 1, h, v[k][0][h], v[k][1][h])));
    let across = [0, 1].map(|k| [0, 1].map(|x| iso(k, 0, x, v[k][x][0], v[k][x][1])));
    let around = [0, 1].map(|x| [0, 1].map(|h| arc(m, v[0][x][h], v[1][x][h])));
    Frame {
        along,
        across,
        around,
    }
}

/// The arc about the axis from `a` on to `b`.
fn arc(m: &mut Maker, a: VertexId, b: VertexId) -> EdgeId {
    let (p, q) = (m.solid.vertices[a], m.solid.vertices[b]);
    let radius = p.truncate().length();
    let x = DVec3::new(p.x, p.y, 0.0) / radius;
    let y = DVec3::Z.cross(x);
    let sweep = q.dot(y).atan2(q.dot(x)).rem_euclid(TAU);
    let circle = Circle {
        center: DVec3::Z * p.z,
        x,
        y,
        radius,
    };
    m.solid
        .add_edge(Curve::Circle(circle), [0.0, sweep], a, b, false)
}

/// The six faces around the passage, their normals into it.
fn walls(
    m: &mut Maker,
    wheel: &Wheel,
    sides: [Arc<BsplineSurface>; 2],
    e: &Frame,
    holes: Vec<Holes>,
) -> Result<(), WheelError> {
    let ring = |edges: [(EdgeId, bool); 4], turned_over: bool| -> Vec<CoEdge> {
        let mut lp: Vec<CoEdge> = edges
            .iter()
            .map(|&(edge, reversed)| CoEdge { edge, reversed })
            .collect();
        if turned_over {
            lp = kangal_kernel::brep::reversed_loop(&lp);
        }
        lp
    };
    // Along the flow, about the axis, from the hub outwards: right-handed.
    let level = |h: usize| {
        [
            (e.along[0][h], false),
            (e.around[1][h], false),
            (e.along[1][h], true),
            (e.around[0][h], true),
        ]
    };
    let lines = [&wheel.hub.wall.line, &wheel.casing];
    let mut holes = holes.into_iter();
    for (h, name) in [(0, PassageFace::Hub), (1, PassageFace::Casing)] {
        let surface = surface_of(lines[h])?;
        let sign = if h == 0 { 1.0 } else { -1.0 };
        let reversed = turned_away(&surface, lines[h], sign);
        let mut loops = vec![ring(level(h), h == 1)];
        loops.extend(holes.next().unwrap_or_default().loops);
        m.solid.add_face(surface, reversed, loops);
        m.faces.push(WheelFace::Passage(name));
    }
    let names = [PassageFace::Side, PassageFace::OtherSide];
    for (k, surface) in sides.into_iter().enumerate() {
        let lp = [
            (e.across[k][0], false),
            (e.along[k][1], false),
            (e.across[k][1], true),
            (e.along[k][0], true),
        ];
        // Along the flow x outwards points against the turning.
        m.solid
            .add_face(Surface::Bspline(surface), k == 0, vec![ring(lp, k == 1)]);
        m.faces.push(WheelFace::Passage(names[k]));
    }
    for (x, name) in [(0, PassageFace::Front), (1, PassageFace::Back)] {
        let line = Meridian::line(lines[0].point(x as f64), lines[1].point(x as f64));
        let surface = surface_of(&line)?;
        // The line runs outwards; the flow passes it to its right.
        let sign = if x == 0 { -1.0 } else { 1.0 };
        let reversed = turned_away(&surface, &line, sign);
        let lp = [
            (e.around[x][0], false),
            (e.across[1][x], false),
            (e.around[x][1], true),
            (e.across[0][x], true),
        ];
        m.solid.add_face(surface, reversed, vec![ring(lp, x == 1)]);
        m.faces.push(WheelFace::Passage(name));
    }
    Ok(())
}

/// Whether the surface a line sweeps has its normal against the line's left
/// (`side` = 1) or right (-1).
fn turned_away(surface: &Surface, line: &Meridian, side: f64) -> bool {
    let [q, d, _] = line.at(0.5);
    let wanted = turned(d.normalize_or_zero().perp() * side, 0.0);
    let n = surface.normal(surface.project(turned(q, 0.0)));
    n.dot(wanted) < 0.0
}
