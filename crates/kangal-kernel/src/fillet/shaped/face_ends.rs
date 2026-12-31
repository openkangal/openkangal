// SPDX-License-Identifier: AGPL-3.0-or-later
//! What closes a fillet between two faces at its ends: the face both end on,
//! or the one that is reached first while the other face goes on past it, as
//! a plate does past the end of a wall that stands on it
//! (docs/design/fillet-options.md §6).

use super::super::fit::no_ball;
use super::super::general::{foot, GeneralError};
use super::face_face::Roller;
use super::stretches::halved;
use crate::brep::{FaceId, VertexId};
use crate::tol;
use glam::DVec3;

/// Places looked at along the path for the one where a contact leaves.
const LOOKS: usize = 512;
/// Two faces whose normals agree this well (cosine) go on into each other.
const SMOOTH: f64 = 1.0 - 1e-6;

const ENDS_APART: GeneralError = GeneralError::Unsupported(
    "the two faces end on different faces there, so nothing closes the fillet (fillet or trim the end first)",
);

/// An end of the path.
pub(super) struct End {
    /// The face that closes the fillet.
    pub wall: FaceId,
    /// Where on the path the ball's centre stands on it.
    pub place: f64,
    /// Where `wall` meets the one of the two faces that goes on past it.
    pub corner: Option<VertexId>,
}

/// Where the contact of one side leaves its face.
#[derive(Clone, Copy)]
struct Leaving {
    /// The face on the other side of the edge it leaves over.
    wall: FaceId,
    place: f64,
    at: DVec3,
}

impl Roller<'_> {
    /// What closes the round at an end of the path.
    pub(super) fn end(&self, last: bool) -> Result<End, GeneralError> {
        let found = [self.leaving(0, last)?, self.leaving(1, last)?];
        let (wall, place, corner) = match found {
            [None, None] => return Err(ENDS_APART),
            [Some(a), Some(b)] if a.wall == b.wall => {
                let outer = if last {
                    a.place.max(b.place)
                } else {
                    a.place.min(b.place)
                };
                (a.wall, outer, None)
            }
            [a, b] => {
                let side = self.first(a, b, last)?;
                let end = found[side].ok_or(ENDS_APART)?;
                let corner = self.corner(end, 1 - side)?;
                (end.wall, end.place, Some(corner))
            }
        };
        if self.faces_at(place).contains(&wall) {
            return Err(ENDS_APART);
        }
        Ok(End {
            wall,
            place: self.standing_on(wall, place),
            corner,
        })
    }

    /// The side whose contact leaves its face first on the way to this end,
    /// with a face across its way.
    fn first(
        &self,
        a: Option<Leaving>,
        b: Option<Leaving>,
        last: bool,
    ) -> Result<usize, GeneralError> {
        let out = if last { 1.0 } else { -1.0 };
        let far = |x: Option<Leaving>| x.map_or(f64::INFINITY, |x| x.place * out);
        let (u, v) = (far(a), far(b));
        if (u - v).abs() <= tol::LINEAR {
            return Err(ENDS_APART);
        }
        let side = usize::from(v < u);
        let end = [a, b][side].ok_or(ENDS_APART)?;
        let [n, m] = [self.faces_at(end.place)[side], end.wall]
            .map(|f| foot(&self.solid.faces[f], end.at).1);
        if n.dot(m) >= SMOOTH {
            return Err(GeneralError::Unsupported(
                "one of the two faces goes on smoothly into its neighbour there, and the ball cannot follow it over",
            ));
        }
        Ok(side)
    }

    /// The vertex the wall of `end` and the face of `side`, which goes on
    /// past it, share nearest to the round.
    fn corner(&self, end: Leaving, side: usize) -> Result<VertexId, GeneralError> {
        let contact = self.contact(side, end.place).ok_or_else(no_ball)?;
        let around = |f: FaceId| -> Vec<VertexId> {
            let ces = self.solid.faces[f].loops.iter().flatten();
            ces.map(|ce| &self.solid.edges[ce.edge])
                .flat_map(|e| [e.start, e.end])
                .collect()
        };
        let own = around(self.faces_at(end.place)[side]);
        let near = |v: &VertexId| self.solid.vertices[*v].distance(contact);
        around(end.wall)
            .into_iter()
            .filter(|v| own.contains(v))
            .min_by(|a, b| near(a).total_cmp(&near(b)))
            .ok_or(GeneralError::Unsupported(
                "the face one of the two faces ends on does not reach the other one, so nothing closes the fillet there",
            ))
    }

    /// Where the contact of `side` stands at `s`.
    fn contact(&self, side: usize, s: f64) -> Option<DVec3> {
        self.section(s).map(|x| x.pts[side * 2])
    }

    /// From this end of the path back to the last place where the contact of
    /// `side` is on its face; `None`: it is still on it at the path's end.
    fn leaving(&self, side: usize, last: bool) -> Result<Option<Leaving>, GeneralError> {
        let [lo, hi] = self.span();
        let at = |i: usize| {
            let s = (hi - lo) * i as f64 / LOOKS as f64;
            if last {
                hi - s
            } else {
                lo + s
            }
        };
        let on = |s: f64| self.contact(side, s).is_some_and(|p| self.lies(side, s, p));
        let i = (0..=LOOKS).find(|&i| on(at(i))).ok_or_else(no_ball)?;
        if i == 0 {
            return Ok(None);
        }
        let inside = halved(&on, at(i), at(i - 1));
        let p = self.contact(side, inside).ok_or_else(no_ball)?;
        let f = self.faces_at(inside)[side];
        let edge = self.nearest_edge(f, p).ok_or(ENDS_APART)?;
        let mut beyond = self.solid.edge_faces(edge).into_iter();
        let wall = beyond.find(|&g| g != f).ok_or(ENDS_APART)?;
        Ok(Some(Leaving {
            wall,
            place: inside,
            at: p,
        }))
    }

    /// The place on the path, near `place`, where the ball's centre stands on
    /// face `wall`.
    fn standing_on(&self, wall: FaceId, mut place: f64) -> f64 {
        let wall = &self.solid.faces[wall];
        let off = |s: f64| {
            let q = self.at(s)?.0;
            let uv = wall.surface.project(q);
            Some((q - wall.surface.eval(uv)).dot(wall.normal(uv)))
        };
        let l = self.length();
        for _ in 0..50 {
            let around = [place, place + 1e-4, place - 1e-4].map(off);
            let [Some(here), Some(on), Some(back)] = around else {
                break;
            };
            let by = here / ((on - back) / 2e-4);
            if !by.is_finite() || by.abs() > l {
                break;
            }
            place -= by;
            if by.abs() <= 1e-13 * (1.0 + l) {
                break;
            }
        }
        place
    }
}
