// SPDX-License-Identifier: AGPL-3.0-or-later
//! The Thread/Tap feature (docs/design/thread_tap.md).
//!
//! A thread is not modelled as helical geometry: it is a
//! specification on a cylindrical face of the body. The solid does not
//! change. [`resolve`] finds the face and the limit in the body as it is at
//! the feature's place, checks the values against them and gives a
//! [`ThreadGeometry`]: where the thread is (axis, start, direction, depth),
//! whether it is a thread (an outer cylinder) or a tap (a hole), the
//! support's diameter and height, and the cosmetic lines the 3D view
//! draws. The faces are referred to by name, so a thread follows its face
//! when the features before it change.

use crate::body::{Body, Detail, Failure};
use crate::build::Build;
use crate::doc::{Document, FeatureId, Reference, ThreadBottom, ThreadStandard, ThreadTap};
use crate::naming::{FaceName, SubName, SubRef};
use crate::thread;
use crate::transformation::{self, Geometry};
use glam::DVec3;
use kangal_kernel::brep::{Solid, Surface};
use std::f64::consts::TAU;

mod more;

pub use more::{goes_with, resolve_all};

/// Segments of one turn of the cosmetic helix.
const TURN_SEGMENTS: usize = 24;
/// The most segments the helix gets: a long, fine thread is drawn with
/// fewer segments per turn (never under 6).
const MAX_HELIX_SEGMENTS: usize = 1536;
/// Segments of the circles at both ends of the thread.
const CIRCLE_SEGMENTS: usize = 48;

/// Where a Thread/Tap is, as the update resolved it.
#[derive(Clone, Debug, PartialEq)]
pub struct ThreadGeometry {
    /// The face that carries it.
    pub face: Option<FaceName>,
    /// A tap (the lateral face is a hole), not a thread on a shaft.
    pub tap: bool,
    /// The point of the axis on the limit face, where the thread starts.
    pub origin: DVec3,
    /// The unit direction the thread runs in from `origin`, into the
    /// support.
    pub direction: DVec3,
    /// The diameter of the lateral face (mm).
    pub support_diameter: f64,
    /// The length of the lateral face along its axis (mm).
    pub support_height: f64,
    /// The distance along the axis from the limit to the lateral face: 0 when
    /// the limit face bounds it, more when a limit plane lies beyond a
    /// chamfered or relieved end. The helix starts there.
    pub lead_in: f64,
    /// The depth the thread has: the Thread Depth, the support height or
    /// the distance to the bottom plane, after the bottom type (mm).
    pub depth: f64,
    /// The Thread Diameter (mm).
    pub diameter: f64,
    pub pitch: f64,
    pub left_handed: bool,
    /// The designation of the table row the values are (`M10`), if the
    /// thread names a standard.
    pub size: Option<&'static str>,
    /// The cosmetic display: a helix of the pitch on the lateral face over
    /// the depth, the thread diameter's circle on the limit face and the
    /// support's circle at the bottom. Model segments.
    pub lines: Vec<[DVec3; 2]>,
}

impl ThreadGeometry {
    /// The point of the axis where the thread ends.
    pub fn end(&self) -> DVec3 {
        self.origin + self.direction * self.depth
    }

    /// The thread moved by `t`, as a pattern's copy carries it; a mirror
    /// turns its hand.
    pub fn transformed(&self, t: &kangal_kernel::transform::Transform) -> ThreadGeometry {
        ThreadGeometry {
            origin: t.point(self.origin),
            direction: t.direction(self.direction),
            left_handed: self.left_handed != t.is_mirror(),
            lines: self
                .lines
                .iter()
                .map(|[a, b]| [t.point(*a), t.point(*b)])
                .collect(),
            ..self.clone()
        }
    }
}

/// The cylinder a reference to the lateral face stands for in `body`: the
/// face's index, its axis frame and radius, and whether it is a hole.
struct Lateral {
    axis_origin: DVec3,
    axis: DVec3,
    radius: f64,
    x: DVec3,
    hole: bool,
    /// The extent of the face along `axis`, from `axis_origin`.
    low: f64,
    high: f64,
}

fn lateral(body: &Body, reference: &Reference) -> Result<Lateral, Failure> {
    let Reference::Sub(name @ SubName::Face(_)) = reference else {
        return Err(Failure::from("err_thread_tap_not_cylinder"));
    };
    let SubRef::Face(index) = body.resolve(name)? else {
        return Err(Failure::from("err_thread_tap_not_cylinder"));
    };
    let solid = &body.solid;
    let face = &solid.faces[index];
    let Surface::Cylinder(c) = face.surface else {
        return Err(Failure::from("err_thread_tap_not_cylinder"));
    };
    let (low, high) = extent(solid, index, c.frame.origin, c.frame.z);
    Ok(Lateral {
        axis_origin: c.frame.origin,
        axis: c.frame.z,
        radius: c.radius,
        x: c.frame.x,
        // The outward normal points to the axis: material around a hole.
        hole: face.reversed,
        low,
        high,
    })
}

/// The extent of face `index` along the axis `(origin, axis)`: the lowest
/// and highest heights of its boundary.
fn extent(solid: &Solid, index: usize, origin: DVec3, axis: DVec3) -> (f64, f64) {
    let found = kangal_kernel::extents::faces_along(solid, &[index], &[axis]);
    let [low, high] = found.map_or([0.0; 2], |(spans, _)| spans[0]);
    let from = origin.dot(axis);
    (low - from, high - from)
}

/// A plane a reference stands for (a planar face with its outward normal,
/// or a plane), or `key` when it is something else.
fn plane_of(
    doc: &Document,
    built: &Build,
    body: &Body,
    feature: Option<FeatureId>,
    reference: &Reference,
    key: &'static str,
) -> Result<kangal_kernel::geom::Plane, Failure> {
    match transformation::resolve(doc, built, Some(body), feature, reference)? {
        Geometry::Plane(p) => Ok(p),
        _ => Err(Failure::from(key)),
    }
}

/// The thread of `data` on the body `input` (the body before the feature),
/// checked: where it is, or why it cannot be (a one-line reason). `feature`
/// is the Thread/Tap itself (`None` while it is being created): references
/// to features after it are refused.
pub fn resolve(
    doc: &Document,
    built: &Build,
    data: &ThreadTap,
    feature: Option<FeatureId>,
    input: Option<&Body>,
) -> Result<ThreadGeometry, Failure> {
    let body = input.ok_or("err_thread_tap_no_body")?;
    let lateral_ref = data.lateral.as_ref().ok_or("err_thread_tap_no_lateral")?;
    let limit_ref = data.limit.as_ref().ok_or("err_thread_tap_no_limit")?;
    let bottom_ref = match data.bottom {
        ThreadBottom::UpToPlane => Some(
            data.bottom_limit
                .as_ref()
                .ok_or("err_thread_tap_no_bottom_limit")?,
        ),
        _ => None,
    };
    if let Some(me) = feature {
        let refs = [Some(lateral_ref), Some(limit_ref), bottom_ref];
        if refs
            .iter()
            .flatten()
            .flat_map(|r| r.features())
            .any(|f| doc.is_downstream(f, me))
        {
            return Err(Failure::from("err_ref_later"));
        }
    }
    let cyl = lateral(body, lateral_ref)?;
    let height = cyl.high - cyl.low;
    let tol = 1e-6 * (1.0 + height + cyl.radius);

    // The limit: square to the axis, at one end of the face or beyond it.
    let limit = plane_of(
        doc,
        built,
        body,
        feature,
        limit_ref,
        "err_thread_tap_limit_plane",
    )?;
    let n = limit.normal();
    if n.dot(cyl.axis).abs() < 1.0 - 1e-9 {
        return Err(Failure::from("err_thread_tap_limit_square"));
    }
    let at = (limit.origin - cyl.axis_origin).dot(cyl.axis);
    // A limit beyond an end, as with the end face of a chamfered shaft:
    // the thread starts on the limit plane. The space between the limit and the
    // face must be free of material at the support's radius (a chamfer, a
    // countersink, nothing), else the limit is not at that end at all (a plane
    // across the body below a stud).
    let (at_low, at_high, lead_in) = if (at - cyl.low).abs() <= tol {
        (true, false, 0.0)
    } else if (at - cyl.high).abs() <= tol {
        (false, true, 0.0)
    } else if at < cyl.low && end_is_free(&body.solid, &cyl, (at + cyl.low) / 2.0) {
        (true, false, cyl.low - at)
    } else if at > cyl.high && end_is_free(&body.solid, &cyl, (at + cyl.high) / 2.0) {
        (false, true, at - cyl.high)
    } else {
        return Err(Failure::from("err_thread_tap_limit_bound"));
    };
    // Into the material behind the limit face; Reverse Direction turns it.
    let direction = if data.reversed { n } else { -n };
    let along = direction.dot(cyl.axis);
    let inward = (at_low && along > 0.0) || (at_high && along < 0.0);
    if !inward {
        return Err(Failure::from("err_thread_tap_direction"));
    }
    let origin = cyl.axis_origin + cyl.axis * at;
    // From the limit to the far end of the face.
    let reach = lead_in + height;

    if data.pitch.is_nan() || data.pitch <= 0.0 {
        return Err(Failure::from("err_thread_tap_pitch"));
    }
    let depth = match data.bottom {
        ThreadBottom::Dimension => {
            if data.depth.is_nan() || data.depth <= 0.0 {
                return Err(Failure::from("err_thread_tap_depth"));
            }
            if data.depth > reach + tol {
                return Err(Failure {
                    key: "err_thread_tap_too_deep",
                    detail: Some(Detail::raw(format!(
                        "{} mm",
                        crate::command::number_text(reach, crate::command::FIELD_DECIMALS)
                    ))),
                });
            }
            if data.depth <= lead_in + tol {
                return Err(Failure::from("err_thread_tap_short_of_face"));
            }
            data.depth
        }
        ThreadBottom::SupportDepth => reach,
        ThreadBottom::UpToPlane => {
            let bottom = plane_of(
                doc,
                built,
                body,
                feature,
                bottom_ref.expect("checked above"),
                "err_thread_tap_bottom_plane",
            )?;
            if bottom.normal().dot(cyl.axis).abs() < 1.0 - 1e-9 {
                return Err(Failure::from("err_thread_tap_bottom_square"));
            }
            let d = (bottom.origin - origin).dot(direction);
            if d <= lead_in + tol || d > reach + tol {
                return Err(Failure::from("err_thread_tap_bottom_outside"));
            }
            d.min(reach)
        }
    };

    let support = 2.0 * cyl.radius;
    let tap = cyl.hole;
    if tap {
        if data.diameter <= support + tol {
            return Err(Failure::from("err_thread_tap_tap_diameter"));
        }
    } else if data.diameter.is_nan() || data.diameter <= 0.0 || data.diameter >= support - tol {
        return Err(Failure::from("err_thread_tap_thread_diameter"));
    }
    let mut size = None;
    if data.standard != ThreadStandard::Custom {
        let row = thread::row_matching(data.standard, data.diameter, data.pitch, tap)
            .map(|i| thread::table(data.standard)[i]);
        match row {
            Some(row) if row.fits(support, tap) => size = Some(row.name),
            Some(row) => {
                return Err(Failure {
                    key: "err_thread_tap_size_fit",
                    detail: Some(Detail::raw(row.name)),
                })
            }
            None => return Err(Failure::from("err_thread_tap_size_fit")),
        }
    }

    let mut geometry = ThreadGeometry {
        face: match lateral_ref {
            Reference::Sub(SubName::Face(face)) => Some(*face),
            _ => None,
        },
        tap,
        origin,
        direction,
        support_diameter: support,
        support_height: height,
        lead_in,
        depth,
        diameter: data.diameter,
        pitch: data.pitch,
        left_handed: data.left_handed,
        size,
        lines: Vec::new(),
    };
    geometry.lines = lines(&geometry, cyl.x);
    Ok(geometry)
}

/// Is the space beyond an end of the lateral face, at height `h` along its
/// axis, free of material just outside the support's radius? Sampled at
/// four angles; an undecided point counts as material.
fn end_is_free(solid: &Solid, cyl: &Lateral, h: f64) -> bool {
    let y = cyl.axis.cross(cyl.x);
    let r = cyl.radius * (1.0 + 1e-3) + 1e-3;
    let centre = cyl.axis_origin + cyl.axis * h;
    [cyl.x, y, -cyl.x, -y]
        .iter()
        .all(|d| kangal_kernel::boolean::point_in_solid(solid, centre + *d * r) == Some(false))
}

/// The cosmetic lines of a thread: a helix of the pitch (right- or
/// left-handed about `direction`) on the support over the depth, the
/// thread diameter's circle on the limit face, the support's circle at the
/// bottom. `x` is a direction square to the axis where the helix starts.
fn lines(t: &ThreadGeometry, x: DVec3) -> Vec<[DVec3; 2]> {
    let z = t.direction;
    let x = (x - z * x.dot(z))
        .try_normalize()
        .unwrap_or_else(|| z.any_orthonormal_vector());
    let y = z.cross(x);
    let hand = if t.left_handed { -1.0 } else { 1.0 };
    let r = t.support_diameter / 2.0;
    let at = |radius: f64, angle: f64, h: f64| {
        t.origin + (x * angle.cos() + y * angle.sin()) * radius + z * h
    };
    let turns = (t.depth - t.lead_in) / t.pitch;
    let mut n = ((turns * TURN_SEGMENTS as f64).ceil() as usize).max(1);
    if n > MAX_HELIX_SEGMENTS {
        n = MAX_HELIX_SEGMENTS.max((turns * 6.0).ceil() as usize);
    }
    let mut out = Vec::with_capacity(n + 2 * CIRCLE_SEGMENTS);
    // On the face only: from the lead-in to the depth.
    let helix = |k: usize| {
        let h = t.lead_in + (t.depth - t.lead_in) * k as f64 / n as f64;
        at(r, hand * TAU * h / t.pitch, h)
    };
    for k in 0..n {
        out.push([helix(k), helix(k + 1)]);
    }
    let circle = |radius: f64, h: f64, out: &mut Vec<[DVec3; 2]>| {
        for k in 0..CIRCLE_SEGMENTS {
            let a = TAU * k as f64 / CIRCLE_SEGMENTS as f64;
            let b = TAU * (k + 1) as f64 / CIRCLE_SEGMENTS as f64;
            out.push([at(radius, a, h), at(radius, b, h)]);
        }
    };
    circle(t.diameter / 2.0, 0.0, &mut out);
    circle(r, t.depth, &mut out);
    out
}

/// Whether the lateral face `reference` is a hole (a tap) in `body`, and
/// its diameter and height: what the dialog shows before the thread is
/// complete. `None` when it is not a cylindrical face of the body.
pub fn support(body: &Body, reference: &Reference) -> Option<(bool, f64, f64)> {
    let cyl = lateral(body, reference).ok()?;
    Some((cyl.hole, 2.0 * cyl.radius, cyl.high - cyl.low))
}
