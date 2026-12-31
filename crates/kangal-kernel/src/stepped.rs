// SPDX-License-Identifier: AGPL-3.0-or-later
//! A wall on a sheet, of another height on every face, with steps between them
//! (docs/design/cutting-tools.md, "Stepped wall"): a laminate whose plies end
//! one after another, a pocketed skin.
//!
//! The wall is put together from faces that share their edges; nothing is
//! united. Slabs of neighbouring heights would touch along whole walls, and on
//! a free-form sheet those walls are fitted, each for itself: a union finds
//! hundreds of crossings between two surfaces that ought to be one.
//!
//! Every height is a *level*: the faces of that height, moved by it as they
//! hang together ([`offset_sheet`]). An edge between two levels gets a wall
//! from the lower to the higher one, a free edge one from the sheet up. In a
//! corner where several heights meet, the walls stand on posts parted at each
//! of the heights, so neighbouring walls have their edges in common.

use crate::body::extract_faces;
use crate::boolean::cells::enclosed;
use crate::brep::{BodyKind, CoEdge, Edge, EdgeId, Face, FaceId, Solid, VertexId};
use crate::check::check_sheet;
use crate::curve::{Curve, Line};
use crate::gsd_ops::{offset_sheet, FaceOffset, SheetOffsetError, SHARP};
use crate::parallel;
use crate::surface::Surface;
use crate::surface_solid::ThickenError;
use crate::thicken_smooth::{flat_between, length, middle_of, ruled};
use crate::tol;
use glam::DVec3;
use std::collections::HashMap;

/// Heights closer than this are one: no wall is lower.
const LEAST: f64 = 10.0 * tol::LINEAR;

/// Places along an edge that say whether it is sharp.
const ASKED: usize = 8;

/// The faces of one height, moved: numbers are those of the sheet.
#[derive(Default)]
struct Level {
    vertices: HashMap<VertexId, DVec3>,
    edges: HashMap<EdgeId, Edge>,
    surfaces: HashMap<FaceId, Surface>,
}

impl Level {
    /// `moved` has the faces, edges and vertices of the sheet that are listed,
    /// in that order.
    fn new(moved: Solid, faces: &[FaceId], edges: &[EdgeId], vertices: &[VertexId]) -> Level {
        let surfaces = moved.faces.into_iter().map(|f| f.surface);
        Level {
            vertices: vertices.iter().copied().zip(moved.vertices).collect(),
            edges: edges.iter().copied().zip(moved.edges).collect(),
            surfaces: faces.iter().copied().zip(surfaces).collect(),
        }
    }

    fn whole(moved: Solid) -> Level {
        let count = |n: usize| -> Vec<usize> { (0..n).collect() };
        let (f, e, v) = (
            count(moved.faces.len()),
            count(moved.edges.len()),
            count(moved.vertices.len()),
        );
        Level::new(moved, &f, &e, &v)
    }
}

fn moved(sheet: &Solid, by: f64) -> Result<Solid, ThickenError> {
    let offsets = vec![FaceOffset::Constant(by); sheet.faces.len()];
    match offset_sheet(sheet, &offsets, None) {
        Ok(made) => Ok(made.sheet),
        Err(SheetOffsetError::Curvature { face, .. }) => Err(ThickenError::TooThick { face }),
        Err(SheetOffsetError::Unsupported { face, .. }) => Err(ThickenError::Unsupported { face }),
        Err(_) => Err(ThickenError::Unsupported { face: 0 }),
    }
}

/// `faces` of the sheet moved by `by`. Only them, as a height may be too much
/// for the bend of another face; the whole sheet where they are no sheet on
/// their own (two of them that touch in a corner).
fn level(sheet: &Solid, faces: &[FaceId], by: f64) -> Result<Level, ThickenError> {
    let Ok(own) = extract_faces(sheet, faces) else {
        return moved(sheet, by).map(Level::whole);
    };
    let there = |face: FaceId| own.faces.get(face).copied().unwrap_or(face);
    let made = moved(&own.sheet, by).map_err(|e| match e {
        ThickenError::TooThick { face } => ThickenError::TooThick { face: there(face) },
        ThickenError::Unsupported { face } => ThickenError::Unsupported { face: there(face) },
        e => e,
    })?;
    Ok(Level::new(made, &own.faces, &own.edges, &own.vertices))
}

/// Do the faces beside an edge meet at an angle there?
fn is_sharp(sheet: &Solid, e: EdgeId, beside: &[(FaceId, CoEdge)]) -> bool {
    let edge = &sheet.edges[e];
    let normal = |f: FaceId, p: DVec3| {
        let face = &sheet.faces[f];
        face.normal(face.surface.project(p))
    };
    (0..=ASKED).any(|k| {
        let p = edge.eval(edge.t0 + (edge.t1 - edge.t0) * k as f64 / ASKED as f64);
        let turned = |w: &[(FaceId, CoEdge)]| {
            let angle = normal(w[0].0, p).angle_between(normal(w[1].0, p));
            !(angle <= SHARP)
        };
        beside.windows(2).any(turned)
    })
}

/// The wall as it is put together. Vertices, edges and posts are known by
/// their number in the sheet and by their level, 0 being the sheet itself.
struct Wall<'a> {
    levels: Vec<Level>,
    sheet: &'a Solid,
    /// The levels around each vertex, from the lowest up, the sheet first.
    around: Vec<Vec<usize>>,
    out: Solid,
    vertices: HashMap<(VertexId, usize), VertexId>,
    edges: HashMap<(EdgeId, usize), EdgeId>,
    /// From a level down to the one before it.
    posts: HashMap<(VertexId, usize), EdgeId>,
}

impl Wall<'_> {
    fn vertex(&mut self, v: VertexId, at: usize) -> Option<VertexId> {
        if let Some(known) = self.vertices.get(&(v, at)) {
            return Some(*known);
        }
        let own = self.out.add_vertex(*self.levels[at].vertices.get(&v)?);
        self.vertices.insert((v, at), own);
        Some(own)
    }

    fn edge(&mut self, e: EdgeId, at: usize) -> Option<EdgeId> {
        if let Some(known) = self.edges.get(&(e, at)) {
            return Some(*known);
        }
        let mut own = self.levels[at].edges.get(&e)?.clone();
        // The ends are those of the sheet; a moved edge keeps its way round.
        let ends = [self.sheet.edges[e].start, self.sheet.edges[e].end];
        own.start = self.vertex(ends[0], at)?;
        own.end = self.vertex(ends[1], at)?;
        self.out.edges.push(own);
        let id = self.out.edges.len() - 1;
        self.edges.insert((e, at), id);
        Some(id)
    }

    /// Face `f` at a level, turned over on the sheet itself.
    fn face(&mut self, f: FaceId, at: usize) -> Option<()> {
        let face = &self.sheet.faces[f];
        let mut own = Face {
            surface: self.levels[at].surfaces.get(&f)?.clone(),
            reversed: face.reversed,
            loops: face.loops.clone(),
        };
        for ce in own.loops.iter_mut().flatten() {
            ce.edge = self.edge(ce.edge, at)?;
        }
        if at == 0 {
            own.invert();
        }
        self.out.faces.push(own);
        Some(())
    }

    /// The posts at a vertex from level `high` down to `low`.
    fn posts(&mut self, v: VertexId, [low, high]: [usize; 2]) -> Option<Vec<EdgeId>> {
        let on: Vec<usize> = (self.around[v].iter().copied())
            .filter(|l| (low..=high).contains(l))
            .collect();
        let mut out = Vec::new();
        for w in on.windows(2).rev() {
            let known = self.posts.get(&(v, w[1])).copied();
            out.push(match known {
                Some(post) => post,
                None => {
                    let (a, b) = (self.vertex(v, w[1])?, self.vertex(v, w[0])?);
                    let [p, q] = [a, b].map(|n| self.out.vertices[n]);
                    let line = Curve::Line(Line::through(p, q));
                    let post = self.out.add_edge(line, [0.0, p.distance(q)], a, b, false);
                    self.posts.insert((v, w[1]), post);
                    post
                }
            });
        }
        Some(out)
    }

    /// The wall along the edge that `ce` of face `f` runs along, from level
    /// `low` up to `high`, the level of `f`: it looks away from `f`.
    fn along(&mut self, f: FaceId, ce: CoEdge, [low, high]: [usize; 2]) -> Option<()> {
        let sheet = self.sheet;
        let edge = &sheet.edges[ce.edge];
        let face = &sheet.faces[f];
        let middle = middle_of(edge);
        let (p, way) = (edge.eval(middle), edge.curve.d1(middle));
        let way = if ce.reversed { -way } else { way };
        let out = way.cross(face.normal(face.surface.project(p)));

        let (top, foot) = (self.edge(ce.edge, high)?, self.edge(ce.edge, low)?);
        let (above, below) = (self.out.edges[top].clone(), self.out.edges[foot].clone());
        let run = |edge, reversed| CoEdge { edge, reversed };
        let flat = flat_between(&above, &below, out);
        let loops = if edge.is_closed() && flat.is_some() {
            // A ring, its larger rim outside.
            let (a, b) = (vec![run(top, !ce.reversed)], vec![run(foot, ce.reversed)]);
            match length(&above) >= length(&below) {
                true => vec![a, b],
                false => vec![b, a],
            }
        } else {
            let start = self.posts(edge.start, [low, high])?;
            let end = self.posts(edge.end, [low, high])?;
            let down = |posts: Vec<EdgeId>| posts.into_iter().map(move |e| run(e, false));
            let up = |posts: Vec<EdgeId>| posts.into_iter().rev().map(move |e| run(e, true));
            let mut l = vec![run(top, !ce.reversed)];
            match ce.reversed {
                true => {
                    l.extend(down(end));
                    l.push(run(foot, true));
                    l.extend(up(start));
                }
                false => {
                    l.extend(down(start));
                    l.push(run(foot, false));
                    l.extend(up(end));
                }
            }
            vec![l]
        };
        let surface = match flat {
            Some(plane) => Surface::Plane(plane),
            None => ruled(&above, &below, &face.surface)?,
        };
        let between = 0.5 * (above.eval(middle_of(&above)) + below.eval(middle_of(&below)));
        let reversed = surface.normal(surface.project(between)).dot(out) < 0.0;
        self.out.add_face(surface, reversed, loops);
        Some(())
    }
}

/// The wall on `sheet` that is `heights[f]` high on face `f`, along its
/// normals. Without a wall where the height is 0. Refused on a sheet with sharp
/// edges, as [`crate::surface_solid::thicken`] refuses a face that has no
/// offset.
pub fn stepped(sheet: &Solid, heights: &[f64]) -> Result<Solid, ThickenError> {
    if sheet.kind() != Some(BodyKind::Sheet) || sheet.faces.len() != heights.len() {
        return Err(ThickenError::NotSheet);
    }
    check_sheet(sheet).map_err(ThickenError::InvalidInput)?;
    if !heights.iter().all(|h| *h >= 0.0 && h.is_finite()) {
        return Err(ThickenError::BadThickness);
    }
    let mut known: Vec<f64> = heights.iter().copied().filter(|h| *h > LEAST).collect();
    known.sort_by(f64::total_cmp);
    known.dedup_by(|b, a| *b - *a <= LEAST);
    if known.is_empty() {
        return Err(ThickenError::BadThickness);
    }
    let level_of: Vec<usize> = heights
        .iter()
        .map(|h| match *h > LEAST {
            true => 1 + known.iter().rposition(|k| *k <= *h).unwrap_or(0),
            false => 0,
        })
        .collect();
    let made = parallel::map(known.len(), |k| {
        let own: Vec<FaceId> = (0..heights.len())
            .filter(|f| level_of[*f] == k + 1)
            .collect();
        level(sheet, &own, known[k])
    });
    let mut levels = vec![Level::whole(sheet.clone())];
    for own in made {
        levels.push(own?);
    }

    let mut uses: Vec<Vec<(FaceId, CoEdge)>> = vec![Vec::new(); sheet.edges.len()];
    let mut around: Vec<Vec<usize>> = vec![vec![0]; sheet.vertices.len()];
    for (f, face) in sheet.faces.iter().enumerate() {
        for ce in face.loops.iter().flatten() {
            uses[ce.edge].push((f, *ce));
            for v in [sheet.edges[ce.edge].start, sheet.edges[ce.edge].end] {
                around[v].push(level_of[f]);
            }
        }
    }
    for own in &mut around {
        own.sort_unstable();
        own.dedup();
    }
    let mut wall = Wall {
        levels,
        sheet,
        around,
        out: Solid::default(),
        vertices: HashMap::new(),
        edges: HashMap::new(),
        posts: HashMap::new(),
    };
    for f in (0..sheet.faces.len()).filter(|f| level_of[*f] > 0) {
        let lost = ThickenError::Unsupported { face: f };
        wall.face(f, 0).ok_or(lost.clone())?;
        wall.face(f, level_of[f]).ok_or(lost)?;
    }
    for own in &uses {
        // The higher of the two sides, and how high the other one is.
        let (high, low) = match own[..] {
            [one] => (one, 0),
            [a, b] if level_of[a.0] >= level_of[b.0] => (a, level_of[b.0]),
            [a, b] => (b, level_of[a.0]),
            _ => continue,
        };
        let (f, ce) = high;
        if level_of[f] > low {
            let lost = ThickenError::Unsupported { face: f };
            // Moved off a sharp edge, the two levels stand over different
            // places and no wall joins them.
            if low > 0 && is_sharp(sheet, ce.edge, own) {
                return Err(lost);
            }
            wall.along(f, ce, [low, level_of[f]]).ok_or(lost)?;
        }
    }
    enclosed(&wall.out).map_err(ThickenError::Boolean)
}

#[cfg(test)]
#[path = "stepped_tests.rs"]
mod tests;
