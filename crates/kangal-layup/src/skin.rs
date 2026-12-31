// SPDX-License-Identifier: AGPL-3.0-or-later
//! The surface that is laid on, and walking straight ahead on it.

use crate::bend::{bends, Bend};
use crate::error::LayupError;
use glam::{DQuat, DVec2, DVec3};
use kangal_kernel::boolean::chart::{FaceChart, Where};
use kangal_kernel::brep::{BodyKind, CoEdge, Solid};
use kangal_kernel::surface::Surface;
use kangal_kernel::wireframe::Piece;
use kangal_kernel::{check_sheet, tol};
use std::sync::OnceLock;

/// Steps in which a thread is walked from one crossing to the next.
const STEPS: usize = 8;

/// A point of the skin.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spot {
    pub point: DVec3,
    /// Unit length, along the draping direction.
    pub normal: DVec3,
    pub face: usize,
    /// Its parameters on the surface of that face.
    pub uv: DVec2,
    /// Off the faces the surface of the last one goes on.
    pub inside: bool,
}

/// The faces of a sheet. The draping direction is that of their normals, or
/// against it.
#[derive(Clone, Debug)]
pub struct Skin {
    /// Faces along the draping direction.
    sheet: Solid,
    faces: Vec<FaceChart>,
    /// The edges of each face.
    rims: Vec<Vec<Piece>>,
    turned: bool,
    /// Worked out when first asked for.
    bends: OnceLock<Vec<Bend>>,
}

impl Skin {
    /// `turned`: laid against the normals of the sheet.
    pub fn new(sheet: &Solid, turned: bool) -> Result<Skin, LayupError> {
        if sheet.kind() != Some(BodyKind::Sheet) {
            return Err(LayupError::Skin("it is not a sheet".into()));
        }
        check_sheet(sheet)
            .map_err(|d| LayupError::Skin(format!("the sheet has {} defects", d.len())))?;
        let faces = sheet
            .faces
            .iter()
            .map(|f| FaceChart::new(&sheet.vertices, &sheet.edges, f))
            .collect::<Result<Vec<_>, _>>()
            .map_err(|e| LayupError::Skin(e.to_string()))?;
        let rim = |loops: &Vec<Vec<_>>| {
            let used = loops.iter().flatten();
            used.map(|c: &CoEdge| {
                let e = &sheet.edges[c.edge];
                (e.curve.clone(), [e.t0, e.t1])
            })
            .collect()
        };
        let rims = sheet.faces.iter().map(|f| rim(&f.loops)).collect();
        let mut sheet = sheet.clone();
        if turned {
            sheet.invert_faces();
        }
        Ok(Skin {
            sheet,
            faces,
            rims,
            turned,
            bends: OnceLock::new(),
        })
    }

    /// The sheet it was read from, turned to face along the draping direction.
    pub fn sheet(&self) -> &Solid {
        &self.sheet
    }

    pub(crate) fn bends(&self) -> &[Bend] {
        self.bends.get_or_init(|| bends(self))
    }

    /// Is it laid against the normals of the sheet it was read from?
    pub fn is_turned(&self) -> bool {
        self.turned
    }

    /// The surface when there is one face alone, and whether the draping
    /// direction is against its own normal.
    pub fn single(&self) -> Option<(&Surface, bool)> {
        match &self.faces[..] {
            [one] => Some((&one.surface, one.reversed != self.turned)),
            _ => None,
        }
    }

    fn spot(&self, face: usize, p: DVec3) -> Spot {
        self.spot_at(face, self.faces[face].surface.project(p), p)
    }

    /// The point of a face nearest to `p`, whose parameters are `uv`.
    fn spot_at(&self, face: usize, uv: DVec2, p: DVec3) -> Spot {
        let own = &self.faces[face];
        let beyond = carried_on(&own.surface, uv, p);
        let (uv, point) = beyond.unwrap_or_else(|| (uv, own.surface.eval(uv)));
        let normal = own.surface.normal(uv).normalize_or_zero();
        Spot {
            point,
            normal: if own.reversed != self.turned {
                -normal
            } else {
                normal
            },
            face,
            uv,
            inside: beyond.is_none() && !matches!(own.contains(point), Where::Out),
        }
    }

    /// The face with the edge nearest to a point off all faces: its surface goes
    /// on there, so that the skin beyond its end bends as the end does. `last`
    /// where several are as near.
    fn beside(&self, p: DVec3, last: Option<usize>) -> usize {
        let off = |(curve, [a, b]): &Piece| {
            let t = curve.project_in(p, a.min(*b), a.max(*b));
            curve.eval(t).distance(p)
        };
        let least = |rim: &Vec<Piece>| rim.iter().map(off).fold(f64::INFINITY, f64::min);
        let distances: Vec<f64> = self.rims.iter().map(least).collect();
        let nearest = distances.iter().copied().fold(f64::INFINITY, f64::min);
        let near = |f: &usize| distances[*f] <= nearest + tol::LINEAR;
        let first = (0..distances.len()).find(near);
        last.filter(near).or(first).unwrap_or(0)
    }

    /// Twice the area a closed row of points goes round in the parameters of the
    /// one face; positive when that lies to the left seen from the top. `None`
    /// with several faces, or when the row goes round an axis or over a pole.
    pub(crate) fn turn_on_face(&self, points: &[DVec3]) -> Option<f64> {
        let (surface, against) = self.single()?;
        let domain = surface.domain();
        let step = |by: f64, period: Option<f64>| match period {
            None => Some(by),
            Some(t) => {
                let short = by - t * (by / t).round();
                (short.abs() < 0.25 * t).then_some(short)
            }
        };
        let uv: Vec<DVec2> = points.iter().map(|p| surface.project(*p)).collect();
        let (mut at, mut twice, mut way) = (DVec2::ZERO, 0.0, 0.0);
        for (a, b) in uv.iter().zip(uv.iter().cycle().skip(1)) {
            let by = *b - *a;
            let by = DVec2::new(step(by.x, domain.u_period)?, step(by.y, domain.v_period)?);
            twice += at.perp_dot(at + by);
            at += by;
            way += by.length();
        }
        let closed = at.length() <= 1e-9 * way;
        closed.then_some(if against { -twice } else { twice })
    }

    /// The point of the skin nearest to `p`. `last`: the face to go on from
    /// when no face lies there.
    pub fn at(&self, p: DVec3, last: Option<usize>) -> Spot {
        if self.faces.len() == 1 {
            return self.spot(0, p);
        }
        let inside = (0..self.faces.len()).map(|f| self.spot(f, p));
        let near = |a: &Spot, b: &Spot| {
            let d = |s: &Spot| s.point.distance_squared(p);
            d(a).total_cmp(&d(b))
        };
        let found = inside.filter(|s| s.inside).min_by(near);
        found.unwrap_or_else(|| self.spot(self.beside(p, last), p))
    }

    /// [`Self::at`] for a place near one that is known: found from there, which
    /// is many times as fast on a free-form surface, and on the same sheet of
    /// one that comes back near itself.
    pub(crate) fn near(&self, p: DVec3, from: &Spot) -> Spot {
        if let Surface::Bspline(b) = &self.faces[from.face].surface {
            // Farther off, the search has run into another part of the surface.
            let within = 0.5 * from.point.distance(p);
            if let Some(uv) = b.project_from(p, from.uv, within) {
                let spot = self.spot_at(from.face, uv, p);
                if spot.inside || self.faces.len() == 1 {
                    return spot;
                }
            }
        }
        self.at(p, Some(from.face))
    }

    /// The point of the skin at `p`, refused when `p` lies off it.
    pub fn on(&self, p: DVec3) -> Result<Spot, LayupError> {
        self.on_within(p, 100.0 * tol::LINEAR)
    }

    /// The point of the skin at `p`, which may lie as far off it as `close`,
    /// also beside its edge: a curve drawn or fitted to that tolerance on the
    /// edge lies outside of it as often as not.
    pub(crate) fn on_within(&self, p: DVec3, close: f64) -> Result<Spot, LayupError> {
        let spot = self.at(p, None);
        let off = spot.point.distance(p);
        if spot.inside && off <= close {
            return Ok(spot);
        }
        let on_rim = |(curve, [a, b]): &Piece| {
            let q = curve.eval(curve.project_in(p, a.min(*b), a.max(*b)));
            (q.distance(p), q)
        };
        let rims = self.rims.iter().flatten().map(on_rim);
        match rims.min_by(|a, b| a.0.total_cmp(&b.0)) {
            Some((d, point)) if d <= close => Ok(Spot {
                point,
                inside: true,
                ..self.at(point, Some(spot.face))
            }),
            Some((distance, _)) if !spot.inside => Err(LayupError::OffSkin {
                at: p,
                distance,
                allowed: close,
                beside: true,
            }),
            _ => Err(LayupError::OffSkin {
                at: p,
                distance: off,
                allowed: close,
                beside: false,
            }),
        }
    }

    /// Goes straight ahead by `length`; the direction there comes along. Over
    /// a sharp edge the direction turns with the surface, as on an unfolded
    /// sheet.
    pub fn walk(&self, from: Spot, along: DVec3, length: f64) -> (Spot, DVec3) {
        let mut spot = from;
        let mut along = along.reject_from(from.normal).normalize_or_zero();
        let step = length / STEPS as f64;
        for _ in 0..STEPS {
            let next = self.near(spot.point + along * step, &spot);
            let turn = DQuat::from_rotation_arc(spot.normal, next.normal);
            along = (turn * along).reject_from(next.normal).normalize_or_zero();
            spot = next;
        }
        (spot, along)
    }

    /// Goes ahead until the straight distance is `chord`.
    pub(crate) fn stride(&self, from: Spot, along: DVec3, chord: f64) -> (Spot, DVec3) {
        let mut length = chord;
        let mut reached = self.walk(from, along, length);
        for _ in 0..4 {
            let is = reached.0.point.distance(from.point);
            if (is - chord).abs() <= 1e-12 * chord || is <= 0.0 {
                break;
            }
            length *= chord / is;
            reached = self.walk(from, along, length);
        }
        reached
    }
}

/// How far outside of its parameters, as a share of them, a place is off a
/// surface and not on its edge to rounding.
const PAST: f64 = 1e-7;

/// The place under `p` where a free-form surface has ended: the surface goes
/// on flat from the nearest place of its edge. Its own formula goes on too, but
/// curls up within a few meshes of the edge, and cloth that hangs over the edge
/// of the part would lock in the curl. `None` within the surface.
fn carried_on(surface: &Surface, uv: DVec2, p: DVec3) -> Option<(DVec2, DVec3)> {
    let Surface::Bspline(b) = surface else {
        return None;
    };
    let (domain, limits) = (b.domain(), surface.domain());
    let past = |k: usize, period: Option<f64>| {
        let [low, high] = domain[k];
        let by = PAST * (high - low);
        period.is_none() && (uv[k] < low - by || uv[k] > high + by)
    };
    if !(past(0, limits.u_period) || past(1, limits.v_period)) {
        return None;
    }
    let (uv, _) = b.nearest_side_within(p, uv, f64::INFINITY)?;
    let (edge, normal) = (surface.eval(uv), surface.normal(uv).normalize_or_zero());
    Some((uv, p - normal * (p - edge).dot(normal)))
}

/// The angle from `a` to `b` about `normal`, radians, anticlockwise seen
/// against it.
pub(crate) fn angle_about(normal: DVec3, a: DVec3, b: DVec3) -> f64 {
    normal.dot(a.cross(b)).atan2(a.dot(b))
}

/// `along` turned within the surface.
pub(crate) fn turned_about(normal: DVec3, along: DVec3, angle: f64) -> DVec3 {
    let (s, c) = angle.sin_cos();
    along * c + normal.cross(along) * s
}
