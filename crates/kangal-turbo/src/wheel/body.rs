// SPDX-License-Identifier: AGPL-3.0-or-later
//! The turned bodies of a wheel, the hub and an outer ring: revolved by the
//! kernel from an outline whose first edge is the wall the blades stand on.

use super::WheelError;
use crate::blade::{Meridian, Wall};
use glam::{DVec2, DVec3};
use kangal_kernel::brep::{CoEdge, EdgeId, FaceId, Solid, Surface, VertexId};
use kangal_kernel::geom::Plane;
use kangal_kernel::prism::FaceTag;
use kangal_kernel::profile::{Loop, LoopKind, Path, Region, Seg};
use kangal_kernel::revolve::{revolve, revolve_sheet};
use std::f64::consts::TAU;
use std::sync::Arc;

/// A body of revolution: its wall from the parameter 0 to `end`, closed by
/// straight lines through `outline`, in `(r, z)`, and by the `cover`, a line
/// that runs beside the wall up to a parameter of its own.
#[derive(Clone, Debug)]
pub struct Turned {
    pub wall: Wall,
    pub end: f64,
    pub outline: Vec<DVec2>,
    pub cover: Option<(Meridian, f64)>,
}

/// A face of a turned body.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TurnedFace {
    Wall,
    /// Turned from line `i` of the outline, counted from the wall's end.
    Outline(usize),
}

/// The plane through the axis at `angle`, x outwards and y along Z.
fn half_plane(angle: f64) -> Plane {
    Plane {
        origin: DVec3::ZERO,
        x: DVec3::new(angle.cos(), angle.sin(), 0.0),
        y: DVec3::Z,
    }
}

/// The line from 0 to `end` as an edge of a profile, with its end points.
fn segment(line: &Meridian, end: f64) -> Result<(Seg, [DVec2; 2]), WheelError> {
    let ends = [line.point(0.0), line.point(end)];
    let seg = match line {
        Meridian::Line { .. } => Seg::Line,
        Meridian::Curve(c) => Seg::Spline {
            curve: Arc::new(
                c.segment(0.0, end.min(1.0))
                    .map_err(|_| WheelError::BadValue("wall"))?,
            ),
            reversed: false,
        },
    };
    Ok((seg, ends))
}

/// The surface a line of the meridian sweeps in a full turn.
pub fn surface_of(line: &Meridian) -> Result<Surface, WheelError> {
    let (seg, ends) = segment(line, 1.0)?;
    let path = Path {
        points: ends.to_vec(),
        segs: vec![seg],
        src: vec![0],
        closed: false,
    };
    let (sheet, _) = revolve_sheet(&half_plane(0.0), &[path], DVec2::ZERO, DVec2::Y, TAU)
        .map_err(WheelError::Outline)?;
    Ok(sheet.faces[0].surface.clone())
}

impl Turned {
    /// The body with its seams at `angle`, and what every face is.
    pub fn solid(&self, angle: f64) -> Result<(Solid, Vec<TurnedFace>), WheelError> {
        let (seg, ends) = segment(&self.wall.line, self.end)?;
        let mut points = ends.to_vec();
        points.extend(&self.outline);
        let mut segs = vec![Seg::Line; points.len()];
        segs[0] = seg;
        if let Some((line, end)) = &self.cover {
            let (mut seg, [front, back]) = segment(line, *end)?;
            if let Seg::Spline { reversed, .. } = &mut seg {
                *reversed = true;
            }
            points.extend([back, front]);
            segs.extend([seg, Seg::Line]);
        }
        let mut outer = Loop {
            src: (0..points.len()).collect(),
            points,
            kind: LoopKind::Chain,
            segs,
        };
        if outer.exact_area() < 0.0 {
            outer = outer.reversed();
        }
        let region = Region {
            outer,
            holes: Vec::new(),
        };
        let (solid, tags) = revolve(&half_plane(angle), &[region], DVec2::ZERO, DVec2::Y, TAU)
            .map_err(WheelError::Outline)?;
        let faces = tags
            .iter()
            .map(|t| match t {
                FaceTag::Side { curve: 0 } => TurnedFace::Wall,
                FaceTag::Side { curve } => TurnedFace::Outline(curve - 1),
                FaceTag::StartCap { .. } | FaceTag::EndCap { .. } => {
                    unreachable!("a full turn has no caps")
                }
            })
            .collect();
        Ok((solid, faces))
    }
}

/// The wall of a turned body inside a solid: its face and its two rims.
#[derive(Clone, Copy, Debug)]
pub struct WallFace {
    pub face: FaceId,
    /// The rim circles at the start and at the end of the wall.
    pub rims: [EdgeId; 2],
    /// The edge that opens the wall; a flat wall has none.
    pub seam: Option<EdgeId>,
}

impl WallFace {
    pub fn find(s: &Solid, face: FaceId, body: &Turned) -> Option<WallFace> {
        let edges: Vec<EdgeId> = s.faces[face]
            .loops
            .iter()
            .flatten()
            .map(|c| c.edge)
            .collect();
        let rim = |t: f64| {
            let q = body.wall.line.point(t);
            edges.iter().copied().find(|&e| {
                let p = s.vertices[s.edges[e].start];
                s.edges[e].is_closed() && DVec2::new(p.truncate().length(), p.z).distance(q) < 1e-6
            })
        };
        Some(WallFace {
            face,
            rims: [rim(0.0)?, rim(body.end)?],
            seam: edges.iter().copied().find(|&e| s.edges[e].seam),
        })
    }
}

/// Cuts a full circle at further vertices. Every loop that used it runs
/// through the arcs instead; returns the arcs in the circle's direction,
/// the first (which keeps the edge's index) from its old vertex on.
pub fn cut_circle(s: &mut Solid, circle: EdgeId, at: &[VertexId]) -> Vec<EdgeId> {
    let whole = s.edges[circle].clone();
    let mut marks: Vec<(f64, VertexId)> = at
        .iter()
        .map(|&v| {
            let t = whole.curve.project(s.vertices[v]);
            (whole.t0 + (t - whole.t0).rem_euclid(TAU), v)
        })
        .collect();
    marks.sort_by(|a, b| a.0.total_cmp(&b.0));
    marks.push((whole.t1, whole.end));
    let mut arcs = vec![circle];
    s.edges[circle].t1 = marks[0].0;
    s.edges[circle].end = marks[0].1;
    for w in marks.windows(2) {
        let range = [w[0].0, w[1].0];
        arcs.push(s.add_edge(whole.curve.clone(), range, w[0].1, w[1].1, false));
    }
    let through = |c: CoEdge| -> Vec<CoEdge> {
        if c.edge != circle {
            vec![c]
        } else if c.reversed {
            arcs.iter().rev().map(|&e| CoEdge::rev(e)).collect()
        } else {
            arcs.iter().map(|&e| CoEdge::fwd(e)).collect()
        }
    };
    for f in &mut s.faces {
        for l in &mut f.loops {
            if l.iter().any(|c| c.edge == circle) {
                *l = l.iter().flat_map(|&c| through(c)).collect();
            }
        }
    }
    arcs
}
