// SPDX-License-Identifier: AGPL-3.0-or-later
//! The contact of two faces of any shape, by sampling the smaller one
//! (docs/design/connections.md, "Any other faces").
//!
//! The triangles of the smaller face are cut in two along their longest
//! side again and again, except where the distance says that nothing of
//! them can be within the tolerance; first that of the triangles, which also
//! says when no place near looks this way. The points are put on the exact
//! surface and their distance to the other face is exact; only which part
//! of a triangle is within the tolerance is a matter of sampling.

use crate::body::{tri_area, Body, Corners};
use crate::contact::{Contact, ContactKind, Gap, FACING};
use glam::DVec3;
use kangal_geom::brep::FaceId;
use kangal_geom::solid_distance::{Feature, SolidDistance};

/// Distances asked for one pair of faces, at most.
const MOST: usize = 20_000;

/// Pieces are cut until they are this part of the contact's extent.
const FINE: f64 = 0.04;

/// Without a contact, until they are this part of the smaller face's.
const FINEST: f64 = 0.01;

struct Piece {
    t: Corners,
    centre: DVec3,
    radius: f64,
    /// The signed gap at the middle, when it is within the tolerance.
    gap: Option<f64>,
}

struct Probe<'a> {
    body: &'a Body,
    face: FaceId,
    other: &'a Body,
    other_face: FaceId,
    distance: &'a SolidDistance,
    /// Marks the other face.
    marked: Vec<bool>,
    tol: f64,
}

impl Probe<'_> {
    /// The piece `t` measured at its middle, `None` when none of it can be
    /// within the tolerance.
    fn piece(&self, t: Corners) -> Option<Piece> {
        let middle = (t[0] + t[1] + t[2]) / 3.0;
        let radius = t.iter().map(|p| p.distance(middle)).fold(0.0, f64::max);
        let surface = &self.body.solid.faces[self.face].surface;
        let (uv, p) = surface.closest(middle);
        // The exact surface bends away from the triangle a little.
        let reach = self.tol + 1.1 * radius + p.distance(middle);
        let n = self.body.solid.faces[self.face].normal(uv);
        // How far the normal turns over the piece; its size falls by halves.
        let turn = t.iter().map(|p| {
            let (uv, _) = surface.closest(*p);
            let own = self.body.solid.faces[self.face].normal(uv);
            own.dot(n).clamp(-1.0, 1.0).acos()
        });
        let apart = FACING.acos() - turn.fold(0.0, f64::max);
        let skin = self.other.skin(self.other_face);
        if !skin.may_face(p, reach, n, apart) {
            return None;
        }
        let near = self
            .distance
            .nearest_on_faces_within(p, &self.marked, reach)?;
        let mut piece = Piece {
            t,
            centre: p,
            radius,
            gap: None,
        };
        let beside = matches!(near.feature, Feature::Edge(_)) && near.distance > 1e-5;
        if near.distance <= self.tol && !beside {
            let g = &self.other.solid.faces[self.other_face];
            if n.dot(g.normal(g.surface.project(near.point))) < FACING {
                piece.gap = Some((near.point - p).dot(n));
            }
        }
        Some(piece)
    }
}

/// The contact of face `i` of `x` and `j` of `y`; its bodies and faces are
/// left to the caller.
pub(crate) fn contact(x: &Body, i: FaceId, y: &Body, j: FaceId, tol: f64) -> Option<Contact> {
    let (body, face, other, other_face) = if x.net_area(i) <= y.net_area(j) {
        (x, i, y, j)
    } else {
        (y, j, x, i)
    };
    let mut marked = vec![false; other.solid.faces.len()];
    marked[other_face] = true;
    let probe = Probe {
        body,
        face,
        other,
        other_face,
        distance: other.distance()?,
        marked,
        tol,
    };
    let net = body.net_area(face);
    if net <= 0.0 {
        return None;
    }
    let mut pieces: Vec<Piece> = body.tris[face]
        .iter()
        .filter_map(|&t| probe.piece(t))
        .collect();
    let mut asked = body.tris[face].len();
    let area_in = |pieces: &[Piece]| -> f64 {
        pieces
            .iter()
            .filter(|p| p.gap.is_some())
            .map(|p| tri_area(&p.t))
            .sum()
    };
    loop {
        let found = area_in(&pieces);
        let fine = if found > 0.0 {
            (FINE * found.sqrt()).max(1e-3 * FINEST * net.sqrt())
        } else {
            FINEST * net.sqrt()
        };
        let mut next = Vec::with_capacity(2 * pieces.len());
        let mut cut = false;
        let left = pieces.len();
        for (k, p) in pieces.into_iter().enumerate() {
            if p.radius <= fine || asked + 2 * (left - k) > MOST {
                next.push(p);
                continue;
            }
            cut = true;
            asked += 2;
            next.extend(halves(&p.t).into_iter().filter_map(|t| probe.piece(t)));
        }
        pieces = next;
        if !cut || kangal_geom::interrupt::stopped() {
            break;
        }
    }
    let found = area_in(&pieces);
    if found <= 0.0 {
        return None;
    }
    let mut gap = Gap {
        min: f64::INFINITY,
        max: f64::NEG_INFINITY,
    };
    let mut centre = DVec3::ZERO;
    for (p, g) in pieces.iter().filter_map(|p| Some((p, p.gap?))) {
        gap.min = gap.min.min(g);
        gap.max = gap.max.max(g);
        centre += p.centre * (tri_area(&p.t) / found);
    }
    // Along a line or at a point the gap opens up at once: much less than
    // the whole is within a quarter of the tolerance of the nearest place.
    let close: f64 = pieces
        .iter()
        .filter(|p| p.gap.is_some_and(|g| g <= gap.min + tol / 4.0))
        .map(|p| tri_area(&p.t))
        .sum();
    let line_or_point = gap.max - gap.min > 0.5 * tol && close < 0.7 * found;
    Some(Contact {
        bodies: [0, 0],
        faces: [0, 0],
        kind: ContactKind::General { line_or_point },
        // The triangles of a curved face are a little smaller than it.
        area: found * body.face_area(face) / net,
        closed_form: false,
        gap,
        centre,
        bolt: None,
        held_by: Vec::new(),
    })
}

/// A triangle cut in two at the middle of its longest side.
fn halves(t: &Corners) -> [Corners; 2] {
    let k = (0..3)
        .max_by(|&a, &b| {
            let side = |k: usize| t[k].distance_squared(t[(k + 1) % 3]);
            side(a).total_cmp(&side(b))
        })
        .unwrap_or(0);
    let (a, b, c) = (t[k], t[(k + 1) % 3], t[(k + 2) % 3]);
    let m = (a + b) / 2.0;
    [[a, m, c], [m, b, c]]
}
