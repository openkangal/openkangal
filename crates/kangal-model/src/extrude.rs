// SPDX-License-Identifier: AGPL-3.0-or-later
//! The tool of a pad or pocket: the sketch's profile extruded between its two
//! limits (docs/design/features.md §2).
//!
//! A Dimension limit, and an up-to limit on a plane parallel to the sketch,
//! give an exact height: the tool is one prism. An up-to limit on an
//! inclined plane extrudes the prism beyond the plane and cuts it with a
//! half-space (a box with one face on the limit plane): `intersect`, exact.
//! Up to Next / Last find the limiting face of the body by intersecting a
//! long probe prism with the body and taking the nearest / farthest face of
//! the body inside it, then limit by that face's plane.
//!
//! A curved limit (a cylinder, cone, sphere or torus: a picked face, or the
//! face Up to Next / Last found) extrudes the prism beyond the surface and
//! trims it where every ray of the profile crosses the surface, exactly
//! (`kangal_kernel::up_to`, docs/design/up-to-surface.md). The new end faces
//! are the end cap of the region they close, like on an inclined plane.
//!
//! A limit that is a face of the body (Up to next, Up to last, Up to surface
//! on a face) must stop the whole profile: the face, not only its plane or
//! surface (docs/design/up-to-limits.md). Each side is checked with
//! `kangal_kernel::up_to::stop`; Up to next / last try the faces the probe
//! found in order and take the first that stops every ray.

use crate::body::{self, face_center, Body, Failure};
use crate::build::{self, Build, Holder, SKETCH_TOL};
use crate::doc::{Document, Extrusion, FeatureId, Limit, LimitType, ProfileSource, Reference};
use crate::naming::{FaceName, Role, SubName, SubRef};
use crate::operations::BodyOf;
use crate::profile_source::{self, Found};
use crate::sketch::{ElementId, Support};
use glam::DVec3;
use kangal_kernel::boolean::{self, BooleanResult, Operand, Operation};
use kangal_kernel::brep::{Solid, Surface};
use kangal_kernel::geom::Plane;
use kangal_kernel::prism::{self, FaceTag};
use kangal_kernel::profile::{self, Loop, Region};
use kangal_kernel::tol;
use kangal_kernel::transform::Transform;
use kangal_kernel::up_to::{self as up_to, SurfaceLimit, TrimFace, UpToError};
use std::sync::Arc;

mod ends;
mod grip;
mod open_profile;
mod outside;
mod taper;
mod thick;

pub use grip::grip_axis;

/// Whether the tool adds material (Pad) or removes it (Pocket).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Pad,
    Pocket,
}

impl Kind {
    /// The default direction: a pad along the sketch normal, a pocket
    /// against it. On a face the sketch normal points out of the material,
    /// so a pocket goes into it.
    fn sign(self, reversed: bool) -> f64 {
        let s = match self {
            Kind::Pad => 1.0,
            Kind::Pocket => -1.0,
        };
        if reversed {
            -s
        } else {
            s
        }
    }
}

/// The closed profile of a sketch, ready to extrude (or revolve).
#[derive(Clone)]
pub struct Profile {
    pub plane: Plane,
    /// The unit direction it is extruded along, on the side of the plane's
    /// normal; `None`: the normal.
    pub(crate) along: Option<DVec3>,
    pub(crate) regions: Vec<Region>,
    /// The sketch element behind each curve given to the kernel.
    pub elements: Vec<ElementId>,
    /// The role of the face each curve sweeps, for a Thick Profile (its
    /// second side is `OtherSide`); empty: every one is a `Side`.
    pub roles: Vec<Role>,
}

impl Profile {
    /// A profile whose curves all sweep `Side` faces.
    pub fn closed(plane: Plane, regions: Vec<Region>, elements: Vec<ElementId>) -> Profile {
        Profile {
            plane,
            along: None,
            regions,
            elements,
            roles: Vec::new(),
        }
    }

    /// The role of the face curve `index` sweeps.
    pub(crate) fn role(&self, index: usize) -> Role {
        self.roles.get(index).copied().unwrap_or(Role::Side)
    }

    /// The element that names the caps of the region a curve bounds: the
    /// smallest element id of the region's outer loop.
    fn cap_element(&self, element: ElementId) -> ElementId {
        for region in &self.regions {
            let rings = std::iter::once(&region.outer).chain(&region.holes);
            if rings
                .flat_map(|r| &r.src)
                .any(|&i| self.elements[i] == element)
            {
                return self.cap(&region.outer);
            }
        }
        element
    }

    fn cap(&self, outer: &Loop) -> ElementId {
        outer
            .src
            .iter()
            .map(|&i| self.elements[i])
            .min()
            .expect("loop has curves")
    }

    pub(crate) fn cap_of_tag(&self, outer: &[usize]) -> ElementId {
        outer
            .iter()
            .map(|&i| self.elements[i])
            .min()
            .expect("loop has curves")
    }

    /// Points of every boundary on the sketch plane, the straight edges
    /// sampled too: where the rays of a curved limit are tried.
    pub(crate) fn samples(&self) -> Vec<DVec3> {
        let mut out = Vec::new();
        for region in &self.regions {
            for ring in std::iter::once(&region.outer).chain(&region.holes) {
                let pts = ring.outline();
                for (i, a) in pts.iter().enumerate() {
                    let b = pts[(i + 1) % pts.len()];
                    for k in 0..4 {
                        let p = a.lerp(b, f64::from(k) / 4.0);
                        out.push(self.plane.point(p, 0.0));
                    }
                }
            }
        }
        out
    }

    /// The unit direction of the side `sign` (±1) of the extrusion.
    fn way(&self, sign: f64) -> DVec3 {
        self.along.unwrap_or_else(|| self.plane.normal()) * sign
    }

    /// What a way on the side `sign` is measured by: a point `p` is
    /// `(p - origin) · deep` along [`Profile::way`] from the sketch plane.
    fn deep(&self, sign: f64) -> DVec3 {
        let n = self.plane.normal();
        n * sign / self.along.map_or(1.0, |d| d.dot(n))
    }

    /// Points of the outer boundaries on the sketch plane, moved by `h` along
    /// the extrusion.
    pub(crate) fn outline(&self, h: f64) -> Vec<DVec3> {
        self.regions
            .iter()
            .flat_map(|r| r.outer.outline())
            .map(|p| self.plane.point(p, 0.0) + self.way(h))
            .collect()
    }

    /// The profile swept from `h0` to `h1`, measured along the extrusion.
    pub(crate) fn prism(&self, h0: f64, h1: f64) -> (kangal_kernel::brep::Solid, Vec<FaceTag>) {
        match self.along {
            Some(dir) => self.prism_along(h0, h1, dir),
            None => prism::prism(&self.plane, &self.regions, h0, h1),
        }
    }

    /// The profile swept along `dir` (unit, on the normal's side of the plane)
    /// from height `h0` to `h1` measured along it.
    pub(crate) fn prism_along(
        &self,
        h0: f64,
        h1: f64,
        dir: DVec3,
    ) -> (kangal_kernel::brep::Solid, Vec<FaceTag>) {
        prism::prism_along(&self.plane, &self.regions, h0, h1, dir)
    }
}

pub fn profile(doc: &Document, built: &Build, sketch: FeatureId) -> Result<Profile, Failure> {
    closed_profile(&profile_source::of_sketch(doc, built, sketch)?)
}

/// The closed profile the curves of `found` bound.
pub(crate) fn closed_profile(found: &Found) -> Result<Profile, Failure> {
    let sk = &*found.sketch;
    if let Some(failure) = crate::sketch_analysis::crossing(sk) {
        return Err(failure);
    }
    // Construction geometry and the axis are not part of the profile.
    let profile_elements = sk.profile_elements();
    let curves: Vec<_> = profile_elements.iter().map(|e| e.curve.clone()).collect();
    let regions = profile::regions(&profile::find_loops(&curves, SKETCH_TOL));
    if regions.is_empty() {
        return Err("err_open_profile".into());
    }
    Ok(Profile::closed(
        found.plane,
        regions,
        profile_elements.iter().map(|e| e.id).collect(),
    ))
}

/// Where one side of the extrusion ends.
pub enum End {
    /// At this distance from the sketch plane, along the side's direction.
    At(f64),
    /// On `plane` (normal along the side's direction), which the prism passes
    /// at most `far` from the sketch plane.
    Plane { plane: Plane, far: f64 },
    /// On a curved surface: the tool reaches `limit.far()` and is trimmed
    /// there ([`trim`]). `face` is the limiting face, for messages.
    Surface {
        limit: Box<SurfaceLimit>,
        face: Option<FaceName>,
    },
    /// Up to next / last on several faces of the body (a stepped floor): the
    /// tool reaches `far` and loses `beyond`, the part of its long prism past
    /// the faces each ray meets ([`up_to::stepped`]).
    Faces { far: f64, beyond: Arc<Solid> },
}

impl End {
    pub fn reach(&self) -> f64 {
        match self {
            End::At(t) => *t,
            End::Plane { far, .. } => *far,
            End::Surface { limit, .. } => limit.far(),
            End::Faces { far, .. } => *far,
        }
    }
}

/// The element of a face a limit made, until it is named after the outline
/// it closes ([`name_caps`]).
pub(crate) const UNNAMED: ElementId = ElementId(u32::MAX);

/// What limits an up-to side: a plane, or a curved surface with the face it
/// comes from (for messages) and, for Up to Next / Last, the point of it the
/// extrusion must stop at.
#[derive(Clone)]
pub(crate) enum Target {
    Plane(Plane),
    Surface {
        surface: Surface,
        face: Option<FaceName>,
        at: Option<DVec3>,
    },
}

/// A limit to try: its target, the face of the body it is (for messages)
/// and, for a face of the body, how the face must stop the profile.
pub(crate) struct Candidate {
    pub(crate) target: Target,
    face: Option<FaceName>,
    check: Option<Check>,
    /// The other body of the part the face lies on; `None`: the body the
    /// feature is applied to.
    on: Option<Arc<Body>>,
}

/// How a face of the body must stop the profile (`up_to::stop`).
#[derive(Clone, Copy)]
struct Check {
    side: up_to::Side,
    /// Up to next: no ray meets the boundary before the face.
    first: bool,
    /// A picked curved face, `Some(true)` when its material is outside the
    /// surface (a bore): which side the rays meet it from follows from where
    /// they start, not from the face as a whole (a round column has faces
    /// both ways), so it replaces `side` once the end is known.
    bore: Option<bool>,
}

impl Check {
    /// The side of the material the rays end on at `end`.
    fn side_at(&self, end: &End) -> up_to::Side {
        match (self.bore, end) {
            (Some(bore), End::Surface { limit, .. }) if limit.inside() == bore => {
                up_to::Side::Enter
            }
            (Some(_), End::Surface { .. }) => up_to::Side::Leave,
            _ => self.side,
        }
    }
}

/// The most faces Up to next / last tries before giving up.
const MAX_CANDIDATES: usize = 8;

/// The message of a curved limit that cannot be done, naming the limiting
/// face when there is one.
pub(crate) fn up_to_failure(
    doc: &Document,
    e: &UpToError,
    tool: Option<&Body>,
    face: Option<&FaceName>,
) -> Failure {
    let key = match e {
        UpToError::Parallel => "err_limit_parallel",
        UpToError::Crosses => "err_limit_behind",
        UpToError::NotCovered | UpToError::Again => "err_limit_not_covered",
        UpToError::Unsupported(_) => "err_limit_surface_kind",
        UpToError::Boolean(b) => {
            if let Some(tool) = tool {
                let none = Body::new(Solid::default(), Vec::new());
                return body::failure(doc, b, tool, &none);
            }
            "err_bool_result"
        }
        UpToError::InvalidResult(_) => "err_bool_result",
        UpToError::BadInput(_) | UpToError::Intersection(_) | UpToError::InvalidInput(_) => {
            "err_bool_input"
        }
    };
    Failure {
        key,
        detail: face.map(|n| body::face_words(doc, n)),
    }
}

/// A margin for tools that must pass beyond something of size `span`.
fn margin(span: f64) -> f64 {
    0.1 * span.abs() + 1.0
}

/// What an up-to target is, from the plane features and the faces of the
/// body `feature` is applied to or of another body. A face limiting Up to surface
/// must stop the whole profile (`dir` is the side's direction); Up to plane
/// takes a planar face's whole plane.
pub(crate) fn target(
    doc: &Document,
    built: &Build,
    feature: FeatureId,
    body: Option<&Body>,
    target: &Support,
    surface: bool,
    dir: DVec3,
) -> Result<Candidate, Failure> {
    let plane = |target| Candidate {
        target,
        face: None,
        check: None,
        on: None,
    };
    let locate = |name: &FaceName| match build::locate(
        doc,
        built,
        body,
        Some(feature),
        &SubName::Face(*name),
    )? {
        (holder, SubRef::Face(f)) => Ok((holder, f)),
        _ => Err("err_ref_missing"),
    };
    match target {
        // An origin or reference plane (features.md §16).
        Support::Plane(id) => Ok(plane(Target::Plane(crate::reference::plane_feature(
            doc, built, *id,
        )?))),
        Support::Frame { system, part } => Ok(plane(Target::Plane(crate::reference::frame_plane(
            doc,
            built,
            crate::reference::FrameRef::of(*system, *part),
        )?))),
        // A plane tangent to a face: that plane.
        Support::TangentAt { face: name, at } => {
            let (body, index) = locate(name)?;
            Ok(plane(Target::Plane(crate::build::tangent_plane(
                &body.solid,
                index,
                *at,
            )?)))
        }
        Support::Face(name) => {
            let (body, index) = locate(name)?;
            let face = &body.solid.faces[index];
            // Where the rays meet the face: into the material when its
            // outward normal looks back at the sketch.
            let along = face_normal(&body.solid, index).dot(dir);
            let bore = face.plane().is_none().then_some(face.reversed);
            let check =
                (surface && (bore.is_some() || along.abs() > tol::ANGULAR)).then_some(Check {
                    side: if along < 0.0 {
                        up_to::Side::Enter
                    } else {
                        up_to::Side::Leave
                    },
                    first: false,
                    bore,
                });
            let target = match face.plane() {
                Some(p) => Target::Plane(p),
                None => Target::Surface {
                    surface: face.surface.clone(),
                    face: Some(*name),
                    at: None,
                },
            };
            Ok(Candidate {
                target,
                face: Some(*name),
                check,
                on: match body {
                    Holder::Input(_) => None,
                    Holder::Other(b) => Some(b),
                },
            })
        }
    }
}

/// The outward normal of face `i` at its centre.
fn face_normal(solid: &Solid, i: usize) -> DVec3 {
    let face = &solid.faces[i];
    match face.plane() {
        Some(p) => p.normal(),
        None => face.normal(face.surface.project(face_center(solid, i))),
    }
}

/// The profile extruded on the side along `sign · normal` from the sketch
/// plane to beyond the body, with its length.
fn long_prism(profile: &Profile, sign: f64, body: &Body) -> Result<(Solid, f64), Failure> {
    let length = full_length(profile, sign, body)?;
    Ok((prism_to(profile, sign, length), length))
}

/// The profile extruded `length` on the side along `sign · normal`.
fn prism_to(profile: &Profile, sign: f64, length: f64) -> Solid {
    let (h0, h1) = if sign > 0.0 {
        (0.0, length)
    } else {
        (-length, 0.0)
    };
    profile.prism(h0, h1).0
}

/// How long [`long_prism`] is: from the sketch plane to beyond the body.
fn full_length(profile: &Profile, sign: f64, body: &Body) -> Result<f64, Failure> {
    let deep = profile.deep(sign);
    let (lo, hi) = body::room(&body.solid).ok_or("err_limit_unreachable")?;
    let origin = profile.plane.origin;
    let corners = (0..8).map(|k| {
        DVec3::new(
            if k & 1 == 0 { lo.x } else { hi.x },
            if k & 2 == 0 { lo.y } else { hi.y },
            if k & 4 == 0 { lo.z } else { hi.z },
        )
    });
    let reach = corners
        .map(|c| (c - origin).dot(deep))
        .fold(f64::MIN, f64::max);
    if reach <= tol::LINEAR {
        return Err("err_limit_unreachable".into());
    }
    Ok(reach + margin((hi - lo).length()))
}

/// The lengths of the probes Up to next and Up to last try, shortest first, the
/// last one through the whole body (`None`). A probe through the whole body
/// meets faces far from the one wanted, and an intersection the kernel cannot
/// decide there failed a hole whose limit face was near (a hole in a flange
/// failed on a fillet at the far root of the branch). Each probe is twice as
/// long as the one before, from twice the profile's size. Up to next lays them
/// from the sketch plane, Up to last back from the far end of the body
/// ([`probe`]): the nearest face is in the shortest probe from the sketch that
/// meets material, the last one in the shortest probe from the far end that
/// does.
fn probe_lengths(profile: &Profile, sign: f64, body: &Body) -> Vec<Option<f64>> {
    let mut lengths = Vec::new();
    let full = full_length(profile, sign, body).unwrap_or(0.0);
    let points = profile.outline(0.0);
    let (lo, hi) = points.iter().fold(
        (DVec3::splat(f64::MAX), DVec3::splat(f64::MIN)),
        |(lo, hi), p| (lo.min(*p), hi.max(*p)),
    );
    let mut length = 2.0 * (hi - lo).length();
    while length.is_finite() && length > tol::LINEAR && length < 0.75 * full {
        lengths.push(Some(length));
        length *= 2.0;
    }
    lengths.push(None);
    lengths
}

/// The probe of [`probe_lengths`]: `length` from the sketch plane (Up to
/// next) or back from beyond the body (Up to last); `None` the whole way.
fn probe(
    profile: &Profile,
    sign: f64,
    body: &Body,
    next: bool,
    length: Option<f64>,
) -> Result<Solid, Failure> {
    let (long, full) = long_prism(profile, sign, body)?;
    Ok(match length {
        None => long,
        Some(length) if next => prism_to(profile, sign, length),
        Some(length) => {
            let (from, to) = (full - length, full);
            if sign > 0.0 {
                profile.prism(from, to).0
            } else {
                profile.prism(-to, -from).0
            }
        }
    })
}

/// The faces of the body that may limit Up to Next / Up to Last on the side
/// going along `dir` (`sign` is the side of the sketch plane, ±1), nearest
/// (Up to next) or farthest (Up to last) first.
fn limit_faces(
    doc: &Document,
    profile: &Profile,
    kind: Kind,
    sign: f64,
    next: bool,
    body: Option<&Body>,
    length: Option<f64>,
) -> Result<Vec<Candidate>, Failure> {
    let body = body.ok_or("err_limit_no_body")?;
    let (dir, deep) = (profile.way(sign), profile.deep(sign));
    let origin = profile.plane.origin;
    let probe = probe(profile, sign, body, next, length)?;
    let (solid, history) = match boolean::intersect(&probe, &body.solid) {
        Ok(BooleanResult::Solid { solid, history }) => (solid, history),
        Ok(BooleanResult::Empty) => return Err("err_limit_unreachable".into()),
        Err(e) => {
            let probe = Body::new(probe, Vec::new());
            return Err(body::failure(doc, &e, &probe, body));
        }
    };
    // A pad up to next stops where it meets material: a face looking back
    // at the sketch. Everything else stops where the material ends.
    let entering = kind == Kind::Pad && next;
    let mut found: Vec<(f64, usize)> = Vec::new();
    for (i, origin_of) in history.faces.iter().enumerate() {
        if origin_of.source.operand != Operand::B {
            continue;
        }
        let center = face_center(&solid, i);
        let along = face_normal(&solid, i).dot(dir);
        let wanted = if entering {
            along < -tol::ANGULAR
        } else {
            along > tol::ANGULAR
        };
        let depth = (center - origin).dot(deep);
        if wanted && depth > 10.0 * tol::LINEAR {
            found.push((depth, i));
        }
    }
    found.sort_by(|a, b| {
        if next {
            a.0.total_cmp(&b.0)
        } else {
            b.0.total_cmp(&a.0)
        }
    });
    // One try per face of the body (the probe may cut a face in pieces).
    let mut seen = Vec::new();
    found.retain(|&(_, i)| {
        let source = history.faces[i].source.face;
        let new = !seen.contains(&source);
        seen.push(source);
        new
    });
    if found.is_empty() {
        return Err("err_limit_unreachable".into());
    }
    let check = Check {
        side: if entering {
            up_to::Side::Enter
        } else {
            up_to::Side::Leave
        },
        first: next,
        bore: None,
    };
    Ok(found
        .into_iter()
        .take(MAX_CANDIDATES)
        .map(|(_, i)| {
            let face = &solid.faces[i];
            let name = body.faces[history.faces[i].source.face];
            let target = match face.plane() {
                Some(p) => Target::Plane(p),
                // A curved face: stop at the crossing of its surface the
                // face is on.
                None => Target::Surface {
                    surface: face.surface.clone(),
                    face: Some(name),
                    at: Some(face.surface.closest(face_center(&solid, i)).1),
                },
            };
            Candidate {
                target,
                face: Some(name),
                check: Some(check),
                on: None,
            }
        })
        .collect())
}

/// Where the side of the extrusion along `sign · normal` ends. Holes use it
/// too, with a circle as the profile.
#[allow(clippy::too_many_arguments)]
pub(crate) fn side_end(
    doc: &Document,
    built: &Build,
    profile: &Profile,
    kind: Kind,
    limit: &Limit,
    sign: f64,
    feature: FeatureId,
    body: Option<&Body>,
) -> Result<End, Failure> {
    let dir = profile.way(sign);
    let found = match limit.kind {
        LimitType::Dimension => {
            if !limit.length.is_finite() {
                return Err("err_length".into());
            }
            return Ok(End::At(limit.length));
        }
        LimitType::UpToNext | LimitType::UpToLast => {
            if !limit.offset.is_finite() {
                return Err("err_length".into());
            }
            let next = limit.kind == LimitType::UpToNext;
            let lengths = match body {
                Some(body) => probe_lengths(profile, sign, body),
                None => vec![None],
            };
            // The refusal of the longest probe that found faces, else
            // why the last probe found none.
            let mut refused: Option<Failure> = None;
            let mut last = None;
            for length in lengths {
                match limit_faces(doc, profile, kind, sign, next, body, length) {
                    Ok(found) => match first_stop(doc, profile, kind, limit, sign, body, found) {
                        Ok(end) => return Ok(end),
                        Err(failure) => refused = Some(failure),
                    },
                    Err(failure) => last = Some(failure),
                }
            }
            return Err(refused
                .or(last)
                .unwrap_or_else(|| "err_limit_unreachable".into()));
        }
        LimitType::UpToPlane | LimitType::UpToSurface => {
            let t = limit.target.ok_or("err_limit_missing")?;
            let surface = limit.kind == LimitType::UpToSurface;
            vec![target(doc, built, feature, body, &t, surface, dir)?]
        }
        // Turned into a length before ([`ends::to_point`]).
        LimitType::UpToPoint => return Err("err_limit_point_missing".into()),
    };
    if !limit.offset.is_finite() {
        return Err("err_length".into());
    }
    first_stop(doc, profile, kind, limit, sign, body, found)
}

/// The end at the first of the faces `found` that stops the side along
/// `sign · normal` as `limit` asks, else why none does.
fn first_stop(
    doc: &Document,
    profile: &Profile,
    kind: Kind,
    limit: &Limit,
    sign: f64,
    body: Option<&Body>,
    found: Vec<Candidate>,
) -> Result<End, Failure> {
    let deep = profile.deep(sign);
    // Up to next / last found the faces in front of the profile: a face
    // whose surface crosses the profile does not stop all of it.
    let found_faces = matches!(limit.kind, LimitType::UpToNext | LimitType::UpToLast);
    let mut refused: Option<Failure> = None;
    // The faces of the body in front of the profile that each stop only
    // part of it (Up to next / last).
    let mut partial_faces: Vec<FaceName> = Vec::new();
    for candidate in found {
        let face = candidate.face;
        // The face must stop the profile where it is; the offset moves
        // the end afterwards.
        let checked = match (candidate.check, candidate.on.as_deref().or(body)) {
            (Some(check), Some(body)) => end_of(doc, profile, 0.0, sign, candidate.target.clone())
                .and_then(|end| {
                    let spec = up_to::StopSpec {
                        origin: profile.plane.origin,
                        dir: deep,
                        side: check.side_at(&end),
                        effect: match kind {
                            Kind::Pad => up_to::Effect::Add,
                            Kind::Pocket => up_to::Effect::Remove,
                        },
                        first: check.first,
                    };
                    stops(doc, profile, &end, body, &spec, face.as_ref())
                }),
            _ => Ok(()),
        };
        let tried =
            checked.and_then(|()| end_of(doc, profile, limit.offset, sign, candidate.target));
        match tried {
            Ok(end) => return Ok(end),
            Err(mut failure) => {
                // A found face behind part of the profile, or one whose surface
                // part of the profile never meets (an inner round of a shell
                // beside the floor), stops only part of it.
                if found_faces
                    && matches!(failure.key, "err_limit_behind" | "err_limit_not_covered")
                {
                    failure = partial(doc, face.as_ref());
                }
                if found_faces && failure.key == "err_limit_partial" {
                    partial_faces.extend(face.filter(|f| !partial_faces.contains(f)));
                }
                refused.get_or_insert(failure);
            }
        }
    }
    if partial_faces.len() >= 2 {
        if let Some(body) = body {
            if let Some(end) = stepped(profile, kind, sign, body, limit) {
                return Ok(end);
            }
            if let Some(failure) = several(doc, profile, kind, sign, body, &partial_faces) {
                return Err(failure);
            }
        }
    }
    Err(refused.unwrap_or_else(|| "err_limit_unreachable".into()))
}

/// Up to next on several faces: the end that stops each ray of the profile at
/// the face it meets first, when they close the profile off together without
/// winding round the solid. `None` when they do not (then [`several`] says
/// why), for Up to last (the faces a ray leaves through last; not built), and
/// for a pocket starting in the air.
///
/// An offset keeps each end that far from (or beyond) the face its ray meets:
/// the rays meet the body moved by it along the extrusion instead
/// ([`ends::moved_body`]).
fn stepped(profile: &Profile, kind: Kind, sign: f64, body: &Body, limit: &Limit) -> Option<End> {
    if limit.kind != LimitType::UpToNext {
        return None;
    }
    let (long, far) = long_prism(profile, sign, body).ok()?;
    let far = far + limit.offset.abs();
    let long = match limit.offset {
        0.0 => long,
        _ => prism_to(profile, sign, far),
    };
    let (dir, deep) = (profile.way(sign), profile.deep(sign));
    let effect = match kind {
        Kind::Pad => up_to::Effect::Add,
        Kind::Pocket => up_to::Effect::Remove,
    };
    let origin = profile.plane.origin;
    let to = |solid: &Solid| up_to::stepped(&long, solid, origin, dir, deep, far, effect).ok();
    let beyond = if limit.offset == 0.0 {
        to(&body.solid)?
    } else {
        let short = kind == Kind::Pad && limit.offset < 0.0;
        ends::moved_body(&long, &body.solid, dir * limit.offset, short, &to)?
    };
    Some(End::Faces {
        far,
        beyond: Arc::new(beyond),
    })
}

/// The message of Up to next / last when no single face stops the whole profile
/// but `faces` each stop part of it (a web padded up to a tilted boss meets its
/// cylinder and its end face). A limit made of several faces is not built yet,
/// so it stays refused, naming them. `None` when a pad's rays partly meet no
/// material at all: then the nearest face's own message (part of the profile
/// passes beside it) is the right one.
fn several(
    doc: &Document,
    profile: &Profile,
    kind: Kind,
    sign: f64,
    body: &Body,
    faces: &[FaceName],
) -> Option<Failure> {
    if kind == Kind::Pad {
        // Rays that meet no material are wrong for a pad whatever the
        // faces; a pocket's change nothing.
        let (long, length) = long_prism(profile, sign, body).ok()?;
        let deep = profile.deep(sign);
        let open = up_to::air_through(&long, &body.solid, profile.plane.origin, deep, length);
        if open.unwrap_or(true) {
            return None;
        }
    }
    Some(Failure {
        key: "err_limit_several",
        detail: Some(body::Detail::join(
            faces.iter().map(|f| body::face_words(doc, f)),
            "; ",
        )),
    })
}

/// The message of a face that covers only part of the profile.
fn partial(doc: &Document, face: Option<&FaceName>) -> Failure {
    Failure {
        key: "err_limit_partial",
        detail: face.map(|n| body::face_words(doc, n)),
    }
}

/// Does the side ending at `end` stop on the body's face `face` with every
/// ray, as `spec` asks? Builds the side alone (the profile from the sketch
/// plane to the end) and asks the kernel.
fn stops(
    doc: &Document,
    profile: &Profile,
    end: &End,
    body: &Body,
    spec: &up_to::StopSpec,
    face: Option<&FaceName>,
) -> Result<(), Failure> {
    let sign = profile.plane.normal().dot(spec.dir).signum();
    let bool_failure = |e| up_to_failure(doc, &UpToError::Boolean(e), None, face);
    let h = sign * end.reach();
    // A curved limit may touch the sketch plane (a blade sketched on a
    // plane tangent to the hub, padded back onto it): the side alone would
    // pinch to nothing there. Starting it behind the plane keeps it a
    // solid; the end faces and the material the rays cross are the same.
    let back = match end {
        End::Surface { .. } => -h,
        _ => 0.0,
    };
    let (solid, tags) = profile.prism(h.min(back), h.max(back));
    let (tool, ends): (Solid, Vec<usize>) = match end {
        End::At(_) => {
            let ends = (0..tags.len())
                .filter(|&i| match tags[i] {
                    FaceTag::EndCap { .. } => sign > 0.0,
                    FaceTag::StartCap { .. } => sign < 0.0,
                    FaceTag::Side { .. } => false,
                })
                .collect();
            (solid, ends)
        }
        End::Plane { plane, .. } => {
            let mut points = profile.outline(0.0);
            points.extend(profile.outline(h));
            let half = up_to::half_space(plane, &points);
            match boolean::intersect(&solid, &half).map_err(bool_failure)? {
                BooleanResult::Solid { solid, history } => {
                    let ends = (0..history.faces.len())
                        .filter(|&i| history.faces[i].source.operand == Operand::B)
                        .collect();
                    (solid, ends)
                }
                BooleanResult::Empty => return Err("err_limit_behind".into()),
            }
        }
        // Built from the faces themselves: each ray stops at its face.
        End::Faces { .. } => return Ok(()),
        End::Surface { limit, .. } => {
            let trimmed = limit
                .trim(&solid)
                .map_err(|e| up_to_failure(doc, &e, None, face))?;
            let ends = (0..trimmed.faces.len())
                .filter(|&i| trimmed.faces[i] == TrimFace::Limit)
                .collect();
            (trimmed.solid, ends)
        }
    };
    let found = up_to::stop(&tool, &ends, &body.solid, spec).map_err(bool_failure)?;
    match found {
        up_to::Stop::Whole => Ok(()),
        up_to::Stop::Partial | up_to::Stop::Earlier => Err(partial(doc, face)),
    }
}

/// Where the side along `sign · normal` ends on `target`, moved by
/// `offset` along the side.
fn end_of(
    doc: &Document,
    profile: &Profile,
    offset: f64,
    sign: f64,
    target: Target,
) -> Result<End, Failure> {
    let n = profile.plane.normal();
    let dir = profile.way(sign);
    let plane = match target {
        Target::Plane(p) => p,
        Target::Surface { surface, face, at } => {
            // The offset moves the surface along the extrusion, like a
            // plane's.
            let shift = Transform::translation(dir * offset);
            let surface = surface.transformed(&shift);
            let at = at.map(|p| shift.point(p));
            let limit = SurfaceLimit::leaning(
                &surface,
                profile.plane.origin,
                n,
                dir,
                &profile.samples(),
                at,
            )
            .map_err(|e| up_to_failure(doc, &e, None, face.as_ref()))?;
            return Ok(End::Surface {
                limit: Box::new(limit),
                face,
            });
        }
    };
    // The limit plane with its normal along the extrusion, moved by the offset.
    let mut q = if plane.normal().dot(dir) < 0.0 {
        Plane {
            origin: plane.origin,
            x: plane.y,
            y: plane.x,
        }
    } else {
        plane
    };
    q.origin += dir * offset;
    let nq = q.normal();
    let along = nq.dot(dir);
    // A leaning extrusion within a degree of the plane would run on for ever.
    let least = match profile.along {
        Some(_) => 1f64.to_radians().sin(),
        None => tol::ANGULAR,
    };
    if along <= least {
        return Err("err_limit_parallel".into());
    }
    if nq.cross(n).length() <= tol::ANGULAR {
        // Parallel to the sketch: an exact height.
        let t = (q.origin - profile.plane.origin).dot(nq) / along;
        if t <= tol::LINEAR {
            return Err("err_limit_behind".into());
        }
        return Ok(End::At(t));
    }
    let ts: Vec<f64> = profile
        .outline(0.0)
        .iter()
        .map(|p| (q.origin - *p).dot(nq) / along)
        .collect();
    let (tmin, tmax) = ts
        .iter()
        .fold((f64::MAX, f64::MIN), |(a, b), t| (a.min(*t), b.max(*t)));
    if tmin <= tol::LINEAR {
        return Err("err_limit_behind".into());
    }
    Ok(End::Plane {
        plane: q,
        far: tmax + margin(tmax - tmin),
    })
}

/// Cuts `tool` at the limit plane `q`: keeps the part on the sketch side.
/// The new face on `q` is the cap `role` of the region it closes.
fn cut(
    doc: &Document,
    profile: &Profile,
    tool: Body,
    q: &Plane,
    feature: FeatureId,
    role: Role,
    reach: (f64, f64),
) -> Result<Body, Failure> {
    let mut points = profile.outline(reach.0);
    points.extend(profile.outline(reach.1));
    let solid = up_to::half_space(q, &points);
    // A placeholder element: the cap's element is found from its neighbours.
    let placeholder = UNNAMED;
    let names = vec![
        FaceName {
            feature,
            role,
            element: placeholder,
            piece: 0,
            instance: None,
            seen: None,
        };
        solid.faces.len()
    ];
    let limit = Body::new(solid, names);
    let mut out = match body::combine(doc, Operation::Intersect, &tool, &limit)? {
        Some(out) => out,
        None => return Err("err_limit_behind".into()),
    };
    for i in 0..out.faces.len() {
        if out.faces[i].element != placeholder {
            continue;
        }
        let side = out.solid.faces[i]
            .loops
            .iter()
            .flatten()
            .flat_map(|ce| out.solid.edge_faces(ce.edge))
            .map(|f| out.faces[f])
            .find(|n| n.feature == feature && is_side(n.role));
        let Some(side) = side else {
            // A face of the half-space other than its limit face reached
            // the tool: the box was too small. Never expected.
            return Err("err_limit_unreachable".into());
        };
        out.faces[i].element = profile.cap_element(side.element);
    }
    body::number_pieces(&out.solid, &mut out.faces);
    Ok(out)
}

/// The tool of the pad or pocket `ext` of `feature`, applied to `body` (the
/// body's solid before the feature, if any), with the name of every face.
/// `geometry` gives the results of other features (a surface's planar face
/// as the profile).
#[allow(clippy::too_many_arguments)]
pub fn tool(
    doc: &Document,
    built: &Build,
    ext: &Extrusion,
    kind: Kind,
    feature: FeatureId,
    body: Option<&Body>,
    geometry: BodyOf,
) -> Result<Body, Failure> {
    let one = |source: &Option<ProfileSource>| {
        let found = profile_source::find(doc, built, ext.sketch, source, body, geometry)?;
        tool_in(doc, built, found, ext, kind, feature, body, None)
    };
    ends::with_more_faces(doc, ext, feature, one)
}

/// The tool of a pad or pocket with its sketch moved by the rigid motion
/// `motion` and its limits resolved there against `body` (a pattern's
/// Keep specifications, features.md §13).
pub fn tool_moved(
    doc: &Document,
    built: &Build,
    ext: &Extrusion,
    kind: Kind,
    feature: FeatureId,
    body: Option<&Body>,
    motion: &Transform,
) -> Result<Body, Failure> {
    let geometry = |f: FeatureId| built.body(built.home(f));
    let one = |source: &Option<ProfileSource>| {
        let mut found = profile_source::find(doc, built, ext.sketch, source, body, &geometry)?;
        found.plane = found.plane.transformed(motion);
        tool_in(doc, built, found, ext, kind, feature, body, Some(motion))
    };
    ends::with_more_faces(doc, ext, feature, one)
}

#[allow(clippy::too_many_arguments)]
fn tool_in(
    doc: &Document,
    built: &Build,
    mut found: Found,
    ext: &Extrusion,
    kind: Kind,
    feature: FeatureId,
    body: Option<&Body>,
    motion: Option<&Transform>,
) -> Result<Body, Failure> {
    ends::begin(
        doc,
        built,
        &mut found.plane,
        ext,
        kind,
        feature,
        body,
        motion,
    )?;
    if ext.ends.outside && kind == Kind::Pocket {
        if ext.thin.is_some() || ext.is_multi() || ext.draft.is_some() {
            return Err("err_outside_plain".into());
        }
        let profile = outside::profile(doc, built, &found, ext, feature, body, motion)?;
        return tool_of(doc, built, &profile, ext, kind, feature, body, motion);
    }
    if let Some(thin) = &ext.thin {
        let (profile, ends) = thick::profile(&found, thin)?;
        let tool = tool_of(doc, built, &profile, ext, kind, feature, body, motion)?;
        let tool = taper::apply(doc, &profile, ext, kind, tool)?;
        return thick::merged(doc, &profile, &ends, thin, ext, kind, feature, body, tool);
    }
    let profile = match closed_profile(&found) {
        Err(f) if f.key == "err_open_profile" => {
            open_profile::open_profile(&found, ext, kind, body, f)?
        }
        other => other?,
    };
    if ext.is_multi() {
        return multi_tool(doc, built, profile, ext, kind, feature, body, motion);
    }
    let tool = tool_of(doc, built, &profile, ext, kind, feature, body, motion)?;
    taper::apply(doc, &profile, ext, kind, tool)
}

/// The regions of the profile of `ext`, each by the element that names its
/// caps, in the kernel's order: the domains of a Multi-Pad. `body` and
/// `geometry` as for [`tool`].
#[doc(hidden)]
pub fn domains_of(
    doc: &Document,
    built: &Build,
    ext: &Extrusion,
    body: Option<&Body>,
    geometry: BodyOf,
) -> Result<Vec<ElementId>, Failure> {
    let found = profile_source::find(doc, built, ext.sketch, &ext.profile, body, geometry)?;
    let profile = closed_profile(&found)?;
    // Areas one element bounds together have one name and one length.
    let mut names: Vec<ElementId> = Vec::new();
    for r in &profile.regions {
        let cap = profile.cap(&r.outer);
        if !names.contains(&cap) {
            names.push(cap);
        }
    }
    Ok(names)
}

/// A Multi-Pad / Multi-Pocket tool (docs/design/multi-pad.md): each region
/// extruded by its own lengths, the prisms united. Dimension limits along the
/// sketch normal only.
#[allow(clippy::too_many_arguments)]
fn multi_tool(
    doc: &Document,
    built: &Build,
    profile: Profile,
    ext: &Extrusion,
    kind: Kind,
    feature: FeatureId,
    body: Option<&Body>,
    motion: Option<&Transform>,
) -> Result<Body, Failure> {
    if ext.direction.is_some()
        || ext.mirrored
        || ext.first.kind != LimitType::Dimension
        || ext.second.kind != LimitType::Dimension
    {
        return Err("err_multi_dimension_only".into());
    }
    let mut tool: Option<Body> = None;
    for region in &profile.regions {
        let cap = profile.cap(&region.outer);
        let mut one = ext.clone();
        one.domains = Vec::new();
        if let Some(d) = ext.domains.iter().find(|d| d.region == cap) {
            one.first = Limit::dimension(d.first);
            one.second = Limit::dimension(d.second);
        }
        let sub = Profile::closed(
            profile.plane,
            vec![region.clone()],
            profile.elements.clone(),
        );
        let prism = tool_of(doc, built, &sub, &one, kind, feature, body, motion)?;
        tool = Some(match tool {
            None => prism,
            Some(t) => body::combine(doc, Operation::Unite, &t, &prism)?.unwrap_or(t),
        });
    }
    tool.ok_or_else(|| "err_open_profile".into())
}

/// The tool of a pad or pocket of the (closed or opened) `profile`.
#[allow(clippy::too_many_arguments)]
pub(crate) fn tool_of(
    doc: &Document,
    built: &Build,
    profile: &Profile,
    ext: &Extrusion,
    kind: Kind,
    feature: FeatureId,
    body: Option<&Body>,
    motion: Option<&Transform>,
) -> Result<Body, Failure> {
    let mut profile = profile.clone();
    let s = kind.sign(ext.reversed);
    if let Some(r) = &ext.direction {
        let n = profile.plane.normal();
        profile.along = Some(oblique(doc, built, n, r, feature, body, motion)?);
    }
    let end = |limit: Limit, point: &Option<Reference>, sign: f64| {
        let limit = ends::to_point(doc, built, &profile, limit, point, sign, feature, body)?;
        side_end(doc, built, &profile, kind, &limit, sign, feature, body)
    };
    let first = end(ext.first_limit(), &ext.ends.point, s)?;
    let second = end(ext.second_limit(), &ext.ends.point2, -s)?;
    let (a, b) = (first.reach(), second.reach());
    // NaN fails too.
    if (a + b).partial_cmp(&tol::LINEAR) != Some(std::cmp::Ordering::Greater) {
        return Err("err_length".into());
    }
    // Ways along the extrusion to the first and second ends.
    let (h_first, h_second) = (s * a, -s * b);
    let (h0, h1) = (h_first.min(h_second), h_first.max(h_second));
    let first_is_h1 = h_first > h_second;
    let (solid, tags) = profile.prism(h0, h1);
    let element = |index: usize| profile.elements[index];
    let mut faces: Vec<FaceName> = tags
        .iter()
        .map(|tag| {
            let (role, element) = match tag {
                FaceTag::Side { curve } => (profile.role(*curve), element(*curve)),
                FaceTag::StartCap { outer } if first_is_h1 => {
                    (Role::StartCap, profile.cap_of_tag(outer))
                }
                FaceTag::StartCap { outer } => (Role::EndCap, profile.cap_of_tag(outer)),
                FaceTag::EndCap { outer } if first_is_h1 => {
                    (Role::EndCap, profile.cap_of_tag(outer))
                }
                FaceTag::EndCap { outer } => (Role::StartCap, profile.cap_of_tag(outer)),
            };
            FaceName {
                feature,
                role,
                element,
                piece: 0,
                instance: None,
                seen: None,
            }
        })
        .collect();
    // An oblique circle sweeps two half faces: pieces 1 and 2 of its side.
    // The open ends of a thick profile share their element's name, and so do
    // the pieces of an element other outlines cross.
    crate::body::number_pieces(&solid, &mut faces);
    let mut tool = Body::new(solid, faces);
    for (end, role) in [(first, Role::EndCap), (second, Role::StartCap)] {
        match end {
            End::Plane { plane, .. } => {
                tool = cut(doc, &profile, tool, &plane, feature, role, (h0, h1))?;
            }
            End::Surface { limit, face } => {
                let placeholder = FaceName {
                    feature,
                    role,
                    element: UNNAMED,
                    piece: 0,
                    instance: None,
                    seen: None,
                };
                tool = trim(doc, &limit, face.as_ref(), &tool, placeholder)?;
                name_caps(&profile, &mut tool, feature);
            }
            End::Faces { beyond, .. } => {
                tool = cut_beyond(doc, &profile, &tool, &beyond, feature, role)?;
            }
            End::At(_) => {}
        }
    }
    Ok(tool)
}

/// The pad or pocket itself when it is in the part (an update); one being
/// made in its dialog comes after everything.
fn itself(doc: &Document, feature: FeatureId) -> Option<FeatureId> {
    use crate::doc::FeatureKind;
    let kind = doc.feature(feature).map(|f| &f.kind);
    matches!(kind, Some(FeatureKind::Pad(_) | FeatureKind::Pocket(_))).then_some(feature)
}

/// The unit direction a pad or pocket with a reference direction
/// sweeps its profile along, turned to the sketch normal's side; its
/// lengths are measured along it (reference case
/// `k3_pad_oblique_direction`). `n`: the unit normal of the sketch plane; a
/// direction in that plane makes no solid.
fn oblique(
    doc: &Document,
    built: &Build,
    n: DVec3,
    r: &crate::doc::Reference,
    feature: FeatureId,
    body: Option<&Body>,
    motion: Option<&Transform>,
) -> Result<DVec3, Failure> {
    let d = crate::transformation::resolve(doc, built, body, itself(doc, feature), r)?
        .direction()
        .ok_or("err_ref_not_direction")?;
    let d = match motion {
        Some(t) => t.vector(d),
        None => d,
    };
    let d = d.normalize_or_zero();
    // Within about a twentieth of a degree of the sketch plane: no prism.
    if d.dot(n).abs() < 1e-3 {
        return Err("err_direction_in_plane".into());
    }
    Ok(if d.dot(n) < 0.0 { -d } else { d })
}

/// `tool` trimmed by the curved `limit`; its new end faces are named
/// `limit_name`, the others keep their names.
pub fn trim(
    doc: &Document,
    limit: &SurfaceLimit,
    face: Option<&FaceName>,
    tool: &Body,
    limit_name: FaceName,
) -> Result<Body, Failure> {
    let trimmed = limit
        .trim(&tool.solid)
        .map_err(|e| up_to_failure(doc, &e, Some(tool), face))?;
    let mut faces: Vec<FaceName> = trimmed
        .faces
        .iter()
        .map(|f| match f {
            TrimFace::Tool(i) => tool.faces[*i],
            TrimFace::Limit => limit_name,
        })
        .collect();
    body::number_pieces(&trimmed.solid, &mut faces);
    Ok(Body::new(trimmed.solid, faces))
}

/// `tool` without the part `beyond` a limit of several faces; the
/// new end faces, on the faces of the body, are named as the end `role`
/// of the region they close.
fn cut_beyond(
    doc: &Document,
    profile: &Profile,
    tool: &Body,
    beyond: &Solid,
    feature: FeatureId,
    role: Role,
) -> Result<Body, Failure> {
    let placeholder = FaceName {
        feature,
        role,
        element: UNNAMED,
        piece: 0,
        instance: None,
        seen: None,
    };
    let other = Body::new(beyond.clone(), vec![placeholder; beyond.faces.len()]);
    let made =
        boolean::subtract(&tool.solid, beyond).map_err(|e| body::failure(doc, &e, tool, &other))?;
    let BooleanResult::Solid { solid, history } = made else {
        return Err("err_limit_behind".into());
    };
    let mut out = body::from_history(solid, &history, tool, &other);
    name_caps(profile, &mut out, feature);
    Ok(out)
}

/// Is it a face swept by the profile?
fn is_side(role: Role) -> bool {
    matches!(role, Role::Side | Role::OtherSide)
}

/// Names the end faces a curved limit made (element `u32::MAX`) after the
/// region they close: the cap element of a side face next to them.
pub(crate) fn name_caps(profile: &Profile, out: &mut Body, feature: FeatureId) {
    let placeholder = UNNAMED;
    for i in 0..out.faces.len() {
        if out.faces[i].element != placeholder || out.faces[i].feature != feature {
            continue;
        }
        let side = out.solid.faces[i]
            .loops
            .iter()
            .flatten()
            .flat_map(|ce| out.solid.edge_faces(ce.edge))
            .map(|f| out.faces[f])
            .find(|n| n.feature == feature && is_side(n.role));
        out.faces[i].element = match side {
            Some(side) => profile.cap_element(side.element),
            // Bounded by the limit alone: the first region's.
            None => profile.cap(&profile.regions[0].outer),
        };
    }
    body::number_pieces(&out.solid, &mut out.faces);
}
