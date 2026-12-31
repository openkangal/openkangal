// SPDX-License-Identifier: AGPL-3.0-or-later
//! Up to a curved surface: the kernel side of a Pad, Pocket or Hole limited
//! by a cylinder, cone, sphere or torus (docs/design/up-to-surface.md).
//!
//! The extrusion runs from its start plane along `dir`. Every ray of the
//! profile stops where it crosses the limiting surface `S`: at its first
//! crossing, or for Up to Next / Last at the crossing the chosen face lies
//! on (the second one when the extrusion passes through a convex `S` from
//! outside, e.g. a pocket through a round boss).
//!
//! The caller builds a long tool (a prism or a revolved hole) that reaches
//! [`SurfaceLimit::far`] beyond the start plane; [`SurfaceLimit::trim`]
//! keeps the part before the crossing, exactly, with booleans:
//!
//! 1. `S` becomes a finite solid (a cylinder or cone long enough, the
//!    sphere, the torus) and is clipped to the half-space in front of the
//!    start plane: `O = S ∩ box` when the profile starts outside `S`,
//!    `O = box − S` when it starts inside.
//! 2. `E = tool − O`. The lumps of `E` that reach the start plane are the
//!    part before the first crossing; the others lie beyond `S`.
//! 3. First crossing: the result is those lumps. Second crossing: the result
//!    is `tool − (the lumps beyond)`.
//!
//! The result is then checked: every face of it comes from the tool or from
//! the curved face of `S` (a face of the box or a cap of the finite `S`
//! means the surface does not cover the profile), and no piece of the
//! tool's far cap is left (a ray that never meets the surface). A case that
//! cannot be done is an error, never a wrong solid.
//!
//! A ray that touches the surface (an equal-diameter tee: the outermost
//! rays of a bore graze the other bore) meets it at the touching point.
//!
//! [`stop`] checks the other half of a face limit: that the bounded face,
//! not only its surface, stops every ray (docs/design/up-to-limits.md).

mod stepped;
mod stop;
#[cfg(test)]
mod tests;
mod turn;

pub use stepped::{stepped, SteppedError};
pub use stop::{air_through, stop, Effect, Side, Stop, StopSpec};
pub use turn::{turn_stop, up_to_next, Ends, Turn, TurnLimit, TurnStop};

use crate::boolean::{intersect, subtract, BooleanError, BooleanResult, History, Operand};
use crate::brep::{CoEdge, Edge, Face, FaceId, Lump, Shell, Solid};
use crate::check::{check_solid, Defect};
use crate::curve::{Curve, Line};
use crate::geom::{Frame, Plane};
use crate::intersect::{curve_surface_in, signed_distance, Contact, IsectError};
use crate::primitive::{make_cone, make_cylinder, make_sphere, make_torus};
use crate::prism::prism;
use crate::profile::{Loop, Region};
use crate::surface::Surface;
use crate::tess::tessellate;
use crate::tol;
use glam::{DVec2, DVec3};
use std::fmt;

/// Which crossing of the surface ends the extrusion.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Crossing {
    /// The first time a ray meets the surface.
    First,
    /// The second time: through a convex surface from outside.
    Second,
}

/// Where a face of the trimmed tool comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrimFace {
    /// A face (or a piece of a face) of the input tool.
    Tool(FaceId),
    /// A piece of the limiting surface: the new end face.
    Limit,
}

/// The trimmed tool. Passes [`check_solid`].
#[derive(Clone, Debug, PartialEq)]
pub struct Trimmed {
    pub solid: Solid,
    /// Where every face of `solid` comes from (same indices).
    pub faces: Vec<TrimFace>,
}

/// Why an extrusion cannot be limited by the surface.
#[derive(Clone, Debug, PartialEq)]
pub enum UpToError {
    /// The direction or the profile points are not usable.
    BadInput(&'static str),
    /// A surface or a configuration this operation does not handle.
    Unsupported(&'static str),
    /// The extrusion runs along the surface (a cylinder parallel to it, a
    /// face met edge-on).
    Parallel,
    /// The profile lies on both sides of the surface, or the surface cuts
    /// the start plane inside the profile.
    Crosses,
    /// Some part of the profile never meets the surface.
    NotCovered,
    /// A turning profile meets the surface again before all of it has been
    /// stopped ([`turn_stop`], [`up_to_next`]).
    Again,
    /// The rays of the profile could not be intersected with the surface.
    Intersection(IsectError),
    /// The tool does not pass [`check_solid`].
    InvalidInput(Vec<Defect>),
    Boolean(BooleanError),
    /// The trimmed tool fails [`check_solid`]; it is not returned.
    InvalidResult(Vec<Defect>),
}

impl fmt::Display for UpToError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            UpToError::BadInput(what) => write!(f, "bad input: {what}"),
            UpToError::Unsupported(what) => write!(f, "not supported: {what}"),
            UpToError::Parallel => write!(f, "the extrusion runs along the limiting surface"),
            UpToError::Crosses => {
                write!(f, "the profile lies on both sides of the limiting surface")
            }
            UpToError::NotCovered => {
                write!(f, "the limiting surface does not cover the whole profile")
            }
            UpToError::Again => {
                write!(f, "a part of the profile meets the limit twice")
            }
            UpToError::Intersection(e) => write!(f, "intersecting the profile's rays: {e}"),
            UpToError::InvalidInput(d) => write!(f, "the tool is not valid ({} defects)", d.len()),
            UpToError::Boolean(e) => write!(f, "boolean: {e}"),
            UpToError::InvalidResult(d) => {
                write!(f, "the result is not a valid solid ({} defects)", d.len())
            }
        }
    }
}

impl std::error::Error for UpToError {}

impl From<BooleanError> for UpToError {
    fn from(e: BooleanError) -> Self {
        UpToError::Boolean(e)
    }
}

/// A curved surface limiting one side of an extrusion.
#[derive(Clone, Debug, PartialEq)]
pub struct SurfaceLimit {
    surface: Surface,
    /// On the start plane.
    origin: DVec3,
    /// Unit extrusion direction.
    dir: DVec3,
    /// The start plane's normal, on the side of `dir`: `dir` itself unless
    /// the extrusion leans.
    normal: DVec3,
    /// The profile starts inside the surface's solid.
    inside: bool,
    crossing: Crossing,
    far: f64,
}

/// A margin for tools that must pass beyond something of size `span`.
fn margin(span: f64) -> f64 {
    0.1 * span.abs() + 1.0
}

/// The size across the surface, for margins.
fn size(surface: &Surface) -> f64 {
    match surface {
        Surface::Cylinder(c) => 2.0 * c.radius,
        Surface::Sphere(s) => 2.0 * s.radius,
        Surface::Torus(t) => 2.0 * (t.major + t.minor),
        Surface::Cone(c) => 2.0 * c.radius,
        Surface::Plane(_) | Surface::Extrusion(_) | Surface::Sweep(_) | Surface::Bspline(_) => 0.0,
    }
}

/// How far from `p` along the unit `dir` the ray meets `surface` at the
/// given crossing.
fn ray_depth(
    surface: &Surface,
    p: DVec3,
    dir: DVec3,
    crossing: Crossing,
) -> Result<f64, UpToError> {
    let line = Curve::Line(Line { origin: p, dir });
    let hits =
        curve_surface_in(&line, 0.0, tol::MODEL_SIZE, surface).map_err(UpToError::Intersection)?;
    if hits.on_surface.is_some() {
        return Err(UpToError::Parallel);
    }
    // A ray that touches the surface meets it there: a tangent contact is a
    // double root, two crossings at the same point (an equal-diameter tee:
    // the outermost rays graze the bore).
    let mut ts: Vec<f64> = hits
        .hits
        .iter()
        .filter(|h| h.t > tol::LINEAR)
        .flat_map(|h| match h.contact {
            Contact::Tangent => vec![h.t, h.t],
            _ => vec![h.t],
        })
        .collect();
    ts.sort_by(f64::total_cmp);
    let index = match crossing {
        Crossing::First => 0,
        Crossing::Second => 1,
    };
    ts.get(index).copied().ok_or(UpToError::NotCovered)
}

impl SurfaceLimit {
    /// The limit of an extrusion from the plane through `origin` along the
    /// unit vector `dir` (the plane's normal, or its opposite), whose
    /// profile has the boundary points `outline` (on that plane), by
    /// `surface`.
    ///
    /// `at`, a point of the surface, says which crossing ends the
    /// extrusion (Up to Next / Last: the face found there); `None` takes the
    /// first crossing (Up to Surface).
    pub fn new(
        surface: &Surface,
        origin: DVec3,
        dir: DVec3,
        outline: &[DVec3],
        at: Option<DVec3>,
    ) -> Result<SurfaceLimit, UpToError> {
        SurfaceLimit::leaning(surface, origin, dir, dir, outline, at)
    }

    /// [`SurfaceLimit::new`] of an extrusion that leans: `normal` is the unit
    /// normal of the start plane, `dir` the unit direction the rays go in.
    /// Depths are ways along `dir`.
    pub fn leaning(
        surface: &Surface,
        origin: DVec3,
        normal: DVec3,
        dir: DVec3,
        outline: &[DVec3],
        at: Option<DVec3>,
    ) -> Result<SurfaceLimit, UpToError> {
        let normal = if normal.dot(dir) < 0.0 {
            -normal
        } else {
            normal
        };
        // Within a degree of the start plane there is no extrusion to end.
        if normal.is_finite() && normal.dot(dir) < 1f64.to_radians().sin() {
            return Err(UpToError::BadInput("direction in the start plane"));
        }
        match surface {
            Surface::Cylinder(_) | Surface::Cone(_) | Surface::Sphere(_) | Surface::Torus(_) => {}
            Surface::Plane(_) => return Err(UpToError::Unsupported("plane")),
            Surface::Extrusion(_) => return Err(UpToError::Unsupported("extruded spline")),
            Surface::Sweep(_) => return Err(UpToError::Unsupported("fillet or chamfer surface")),
            Surface::Bspline(_) => return Err(UpToError::Unsupported("free-form surface")),
        }
        surface
            .validate()
            .map_err(|_| UpToError::BadInput("surface"))?;
        if !origin.is_finite() || !dir.is_finite() || (dir.length() - 1.0).abs() > tol::PARAM {
            return Err(UpToError::BadInput("direction"));
        }
        if outline.is_empty() || outline.iter().any(|p| !p.is_finite()) {
            return Err(UpToError::BadInput("profile"));
        }
        if let Surface::Cylinder(c) = surface {
            if c.frame.z.cross(dir).length() <= tol::ANGULAR.sqrt() {
                return Err(UpToError::Parallel);
            }
        }
        // Inside or outside: every point of the profile on the same side.
        let sides: Vec<f64> = outline
            .iter()
            .map(|p| signed_distance(surface, *p))
            .collect();
        let inside = if sides.iter().all(|d| *d < -tol::LINEAR) {
            true
        } else if sides.iter().all(|d| *d > tol::LINEAR) {
            false
        } else {
            return Err(UpToError::Crosses);
        };
        let crossing = match at {
            None => Crossing::First,
            Some(p) => {
                let n = surface.normal(surface.project(p));
                let along = n.dot(dir);
                if along.abs() <= tol::ANGULAR.sqrt() {
                    return Err(UpToError::Parallel);
                }
                // Out of the solid of S when the normal goes along the ray.
                match (inside, along > 0.0) {
                    (true, true) | (false, false) => Crossing::First,
                    (false, true) => Crossing::Second,
                    _ => return Err(UpToError::Unsupported("a later crossing of the surface")),
                }
            }
        };
        let (mut tmin, mut tmax) = (f64::MAX, f64::MIN);
        for p in outline {
            let t = ray_depth(surface, *p, dir, crossing)?;
            tmin = tmin.min(t);
            tmax = tmax.max(t);
        }
        let (lo, hi) = outline
            .iter()
            .fold((outline[0], outline[0]), |(l, h), p| (l.min(*p), h.max(*p)));
        let far = tmax + margin(tmax - tmin + (hi - lo).length()) + size(surface);
        Ok(SurfaceLimit {
            surface: surface.clone(),
            origin,
            dir,
            normal,
            inside,
            crossing,
            far,
        })
    }

    /// How far beyond the start plane the tool must reach.
    pub fn far(&self) -> f64 {
        self.far
    }

    /// How far beyond the start plane the ray through `p`, a point of that
    /// plane, is stopped.
    pub fn depth_at(&self, p: DVec3) -> Result<f64, UpToError> {
        ray_depth(&self.surface, p, self.dir, self.crossing)
    }

    pub fn crossing(&self) -> Crossing {
        self.crossing
    }

    /// The profile starts inside the surface's solid.
    pub fn inside(&self) -> bool {
        self.inside
    }

    /// The way along `dir` from the start plane to `p`.
    fn depth(&self, p: DVec3) -> f64 {
        (p - self.origin).dot(self.normal) / self.dir.dot(self.normal)
    }

    /// The start plane with its normal on the side of `dir`.
    fn start(&self) -> Plane {
        let frame = Frame::new(self.origin, self.normal, any_perpendicular(self.normal))
            .expect("unit direction");
        Plane {
            origin: frame.origin,
            x: frame.x,
            y: frame.y,
        }
    }

    /// `tool` (from the start plane, reaching [`Self::far`] along the
    /// direction; it may reach behind the start plane too) cut where its
    /// rays cross the surface. Passes [`check_solid`].
    pub fn trim(&self, tool: &Solid) -> Result<Trimmed, UpToError> {
        check_solid(tool).map_err(UpToError::InvalidInput)?;
        let (lo, hi) = tessellate(tool)
            .bounds()
            .ok_or(UpToError::BadInput("empty tool"))?;
        let corners = box_corners(lo, hi);
        let span = (hi - lo).length();
        // The box in front of the start plane around the tool.
        let start = self.start();
        let uv: Vec<DVec2> = corners.iter().map(|p| start.project(*p)).collect();
        let (ulo, uhi) = uv
            .iter()
            .fold((uv[0], uv[0]), |(l, h), p| (l.min(*p), h.max(*p)));
        let pad = DVec2::splat(margin(span));
        let (ulo, uhi) = (ulo - pad, uhi + pad);
        let depth = corners.iter().map(|p| self.depth(*p)).fold(0.0, f64::max);
        if depth <= tol::LINEAR {
            return Err(UpToError::BadInput("the tool lies behind its start plane"));
        }
        let depth = depth + margin(span);
        let square = vec![ulo, DVec2::new(uhi.x, ulo.y), uhi, DVec2::new(ulo.x, uhi.y)];
        let region = Region {
            outer: Loop::polygon(square, vec![0, 1, 2, 3]),
            holes: Vec::new(),
        };
        let clip = prism(&start, &[region], 0.0, depth).0;
        // Everything the finite S must reach past: the box.
        let (blo, bhi) = tessellate(&clip)
            .bounds()
            .ok_or(UpToError::BadInput("empty box"))?;
        let s = finite_solid(&self.surface, &box_corners(blo, bhi))?;
        let beyond = if self.inside {
            subtract(&clip, &s)?
        } else {
            intersect(&s, &clip)?
        };
        let beyond = match beyond {
            BooleanResult::Solid { solid, .. } => solid,
            // The surface does not reach the space in front of the profile.
            BooleanResult::Empty => return Err(UpToError::NotCovered),
        };
        let limit_face = |f: FaceId| !matches!(beyond.faces[f].surface, Surface::Plane(_));
        let (e, e_history) = match subtract(tool, &beyond)? {
            BooleanResult::Solid { solid, history } => (solid, history),
            BooleanResult::Empty => return Err(UpToError::Crosses),
        };
        let e_origin = |f: FaceId| -> Origin {
            let src = e_history.faces[f].source;
            match src.operand {
                Operand::A => Origin::Tool(src.face),
                Operand::B if limit_face(src.face) => Origin::Limit,
                Operand::B => Origin::Aux(src.face),
            }
        };
        let (before, after): (Vec<usize>, Vec<usize>) =
            (0..e.lumps.len()).partition(|&l| self.reaches_start(&e, l));
        if before.is_empty() {
            return Err(UpToError::Crosses);
        }
        let (solid, origins) = match self.crossing {
            Crossing::First => {
                let (solid, map) = lumps_of(&e, &before);
                let origins: Vec<Origin> = map.iter().map(|&f| e_origin(f)).collect();
                (solid, origins)
            }
            Crossing::Second => {
                if after.is_empty() {
                    return Err(UpToError::NotCovered);
                }
                let (rest, map) = lumps_of(&e, &after);
                let (solid, history) = match subtract(tool, &rest)? {
                    BooleanResult::Solid { solid, history } => (solid, history),
                    BooleanResult::Empty => return Err(UpToError::Crosses),
                };
                let origins = origins_of(&history, |f| e_origin(map[f]));
                (solid, origins)
            }
        };
        self.checked(&beyond, solid, origins)
    }

    /// Lump `l` of `solid` reaches the start plane (or behind it): it holds
    /// the profile, not a piece beyond the surface.
    fn reaches_start(&self, solid: &Solid, l: usize) -> bool {
        solid.lumps[l]
            .shells
            .iter()
            .flat_map(|&s| &solid.shells[s].faces)
            .flat_map(|&f| solid.faces[f].loops.iter().flatten())
            .flat_map(|ce| {
                let e = &solid.edges[ce.edge];
                [e.start, e.end]
            })
            .any(|v| self.depth(solid.vertices[v]) <= 10.0 * tol::LINEAR)
    }

    /// The trimmed tool, if it does what was asked.
    fn checked(
        &self,
        beyond: &Solid,
        solid: Solid,
        origins: Vec<Origin>,
    ) -> Result<Trimmed, UpToError> {
        // The surface meets the start plane inside the profile: a piece of
        // the box's face on the start plane, or a limit face reaching it.
        let at_start = |i: usize| {
            solid.faces[i]
                .loops
                .iter()
                .flatten()
                .flat_map(|ce| {
                    let e = &solid.edges[ce.edge];
                    [e.start, e.end]
                })
                .any(|v| self.depth(solid.vertices[v]) <= 10.0 * tol::LINEAR)
        };
        let crosses = origins.iter().enumerate().any(|(i, o)| match o {
            Origin::Limit => at_start(i),
            Origin::Aux(f) => beyond.faces[*f]
                .plane()
                .is_some_and(|p| self.depth(p.origin).abs() <= tol::LINEAR),
            Origin::Tool(_) => false,
        });
        if crosses {
            return Err(UpToError::Crosses);
        }
        let mut faces = Vec::with_capacity(origins.len());
        let mut limits = 0;
        for (i, origin) in origins.iter().enumerate() {
            match origin {
                // A ray that never met the surface.
                Origin::Tool(_) if self.is_far_cap(&solid.faces[i]) => {
                    return Err(UpToError::NotCovered)
                }
                Origin::Tool(f) => faces.push(TrimFace::Tool(*f)),
                Origin::Limit => {
                    limits += 1;
                    faces.push(TrimFace::Limit);
                }
                // A cap of the finite surface or a side of the box: the
                // surface ends before the profile does.
                Origin::Aux(_) => return Err(UpToError::NotCovered),
            }
        }
        if limits == 0 {
            return Err(UpToError::NotCovered);
        }
        check_solid(&solid).map_err(UpToError::InvalidResult)?;
        Ok(Trimmed { solid, faces })
    }

    fn is_far_cap(&self, face: &Face) -> bool {
        face.plane().is_some_and(|p| {
            p.normal().dot(self.normal).abs() >= 1.0 - tol::ANGULAR.sqrt()
                && (self.depth(p.origin) - self.far).abs() <= tol::LINEAR * self.far.max(1.0)
        })
    }
}

/// Where a face of an intermediate solid comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Origin {
    Tool(FaceId),
    Limit,
    /// A face of the clipping box or a cap of the finite surface solid.
    Aux(FaceId),
}

/// The origin of every face of a `tool − rest` result, with `rest_origin`
/// telling where the faces of `rest` come from.
fn origins_of(history: &History, rest_origin: impl Fn(FaceId) -> Origin) -> Vec<Origin> {
    history
        .faces
        .iter()
        .map(|o| match o.source.operand {
            Operand::A => Origin::Tool(o.source.face),
            Operand::B => rest_origin(o.source.face),
        })
        .collect()
}

/// The solid of `surface`, finite, reaching past every point of
/// `corners` along its axis (cylinder, cone).
fn finite_solid(surface: &Surface, corners: &[DVec3]) -> Result<Solid, UpToError> {
    let along = |f: &Frame| {
        corners
            .iter()
            .map(|p| (*p - f.origin).dot(f.z))
            .fold((f64::MAX, f64::MIN), |(a, b), v| (a.min(v), b.max(v)))
    };
    let spread = {
        let (lo, hi) = corners
            .iter()
            .fold((corners[0], corners[0]), |(l, h), p| (l.min(*p), h.max(*p)));
        margin((hi - lo).length())
    };
    let made = match surface {
        Surface::Cylinder(c) => {
            let (v0, v1) = along(&c.frame);
            let (v0, v1) = (v0 - spread, v1 + spread);
            let frame = Frame {
                origin: c.frame.origin + c.frame.z * v0,
                ..c.frame
            };
            make_cylinder(&frame, c.radius, v1 - v0)
        }
        Surface::Cone(c) => {
            let (v0, v1) = along(&c.frame);
            let (v0, v1) = (v0 - spread, v1 + spread);
            let apex = c.apex_v();
            // The nappe: the side of the apex where the radius is positive.
            let (v0, v1) = if c.half_angle > 0.0 {
                (v0.max(apex), v1)
            } else {
                (v0, v1.min(apex))
            };
            if v1 - v0 <= tol::LINEAR {
                return Err(UpToError::NotCovered);
            }
            let r = |v: f64| {
                let r = c.radius_at(v);
                if r <= 2.0 * tol::LINEAR {
                    0.0
                } else {
                    r
                }
            };
            // Snap the apex end exactly onto the apex.
            let (v0, v1) = (
                if r(v0) == 0.0 { apex } else { v0 },
                if r(v1) == 0.0 { apex } else { v1 },
            );
            let frame = Frame {
                origin: c.frame.origin + c.frame.z * v0,
                ..c.frame
            };
            make_cone(&frame, r(v0), r(v1), v1 - v0)
        }
        Surface::Sphere(s) => make_sphere(&s.frame, s.radius),
        Surface::Torus(t) => make_torus(&t.frame, t.major, t.minor),
        Surface::Plane(_) | Surface::Extrusion(_) | Surface::Sweep(_) | Surface::Bspline(_) => {
            return Err(UpToError::Unsupported("surface"))
        }
    };
    made.map_err(|_| UpToError::BadInput("surface"))
}

/// A box with one face on `q` (normal pointing away from the box) that holds
/// every point of `points` on the near side of `q` and reaches past the
/// others' projections.
pub fn half_space(q: &Plane, points: &[DVec3]) -> Solid {
    let nq = q.normal();
    let uv: Vec<DVec2> = points.iter().map(|p| q.project(*p)).collect();
    let (lo, hi) = uv
        .iter()
        .fold((uv[0], uv[0]), |(l, h), p| (l.min(*p), h.max(*p)));
    let center = (lo + hi) / 2.0;
    let half = (hi - lo).max_element() / 2.0 + margin((hi - lo).length());
    let depth = points
        .iter()
        .map(|p| (q.origin - *p).dot(nq))
        .fold(0.0, f64::max);
    let depth = depth + margin(depth);
    let square = vec![
        center + DVec2::new(-half, -half),
        center + DVec2::new(half, -half),
        center + DVec2::new(half, half),
        center + DVec2::new(-half, half),
    ];
    let region = Region {
        outer: Loop::polygon(square, vec![0, 1, 2, 3]),
        holes: Vec::new(),
    };
    prism(q, &[region], -depth, 0.0).0
}

fn box_corners(lo: DVec3, hi: DVec3) -> Vec<DVec3> {
    (0..8)
        .map(|k| {
            DVec3::new(
                if k & 1 == 0 { lo.x } else { hi.x },
                if k & 2 == 0 { lo.y } else { hi.y },
                if k & 4 == 0 { lo.z } else { hi.z },
            )
        })
        .collect()
}

fn any_perpendicular(d: DVec3) -> DVec3 {
    if d.x.abs() < 0.9 {
        DVec3::X
    } else {
        DVec3::Y
    }
}

/// The lumps `keep` of `solid` as a solid of their own, with the input face
/// of every face (also used by the stiffener's fill).
pub(crate) fn lumps_of(solid: &Solid, keep: &[usize]) -> (Solid, Vec<FaceId>) {
    let mut out = Solid::default();
    let mut vertex = vec![usize::MAX; solid.vertices.len()];
    let mut edge = vec![usize::MAX; solid.edges.len()];
    let mut faces = Vec::new();
    for &l in keep {
        let mut shells = Vec::new();
        for &s in &solid.lumps[l].shells {
            let mut shell = Vec::new();
            for &f in &solid.shells[s].faces {
                let face = &solid.faces[f];
                let mut loops = Vec::new();
                for lp in &face.loops {
                    let mut new_loop = Vec::new();
                    for ce in lp {
                        if edge[ce.edge] == usize::MAX {
                            let e = &solid.edges[ce.edge];
                            for v in [e.start, e.end] {
                                if vertex[v] == usize::MAX {
                                    vertex[v] = out.add_vertex(solid.vertices[v]);
                                }
                            }
                            out.edges.push(Edge {
                                start: vertex[e.start],
                                end: vertex[e.end],
                                ..e.clone()
                            });
                            edge[ce.edge] = out.edges.len() - 1;
                        }
                        new_loop.push(CoEdge {
                            edge: edge[ce.edge],
                            reversed: ce.reversed,
                        });
                    }
                    loops.push(new_loop);
                }
                shell.push(out.add_face(face.surface.clone(), face.reversed, loops));
                faces.push(f);
            }
            out.shells.push(Shell { faces: shell });
            shells.push(out.shells.len() - 1);
        }
        out.lumps.push(Lump { shells });
    }
    (out, faces)
}
