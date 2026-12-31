// SPDX-License-Identifier: AGPL-3.0-or-later
//! Sphere and Cylinder of Surface Design (surfaces S1 leftovers,
//! docs/design/surfaces.md §2): analytic sheets of one face in a
//! geometrical set, defined by a Sphere Surface Definition (a
//! centre, a radius, parallel and meridian angle limits or the whole
//! sphere) and Cylinder Surface Definition (a point, a direction, a
//! radius, two lengths, Mirrored extent).
//!
//! The sphere's axis is the z axis of its axis system, the meridians
//! counted from that system's x axis: the absolute axis system (the
//! default) or an Axis System feature. Its one face is named
//! `Side` of element 1, the cylinder's too.

use crate::body::{Body, Detail, Failure};
use crate::build::Build;
use crate::doc::{Document, FeatureId, Reference};
use crate::naming::{FaceName, Role};
use crate::sketch::ElementId;
use crate::wireframe::BodyOf;
use glam::{DVec2, DVec3};
use kangal_kernel::geom::{Frame, Plane};
use kangal_kernel::profile::{find_paths, Curve2};
use kangal_kernel::surface::{Cylinder, Surface};
use serde::{Deserialize, Serialize};
use std::f64::consts::{FRAC_PI_2, TAU};

/// A Sphere: a sphere or a patch of one between two parallels and two
/// meridians.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct GsdSphere {
    /// The centre point.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub center: Option<Reference>,
    /// mm; parameter `Radius`.
    pub radius: f64,
    /// The whole sphere (the angle limits are not used).
    pub whole: bool,
    /// The parallel (latitude) limits, radians in `[-π/2, π/2]`, start
    /// below end; parameters `ParallelStartAngle`, `ParallelEndAngle`.
    pub parallel_start: f64,
    pub parallel_end: f64,
    /// The meridian (longitude) limits about the axis, radians from the x
    /// axis, at most a turn apart; parameters `MeridianStartAngle`,
    /// `MeridianEndAngle`.
    pub meridian_start: f64,
    pub meridian_end: f64,
    /// The axis system (absent: the absolute one): an Axis System feature, or
    /// any part of one standing for it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub axis_system: Option<Reference>,
}

impl Default for GsdSphere {
    /// The defaults: radius 20, parallels −45° to 45°, meridians
    /// −135° to 135° (unverified).
    fn default() -> GsdSphere {
        GsdSphere {
            center: None,
            radius: 20.0,
            whole: false,
            parallel_start: -45f64.to_radians(),
            parallel_end: 45f64.to_radians(),
            meridian_start: -135f64.to_radians(),
            meridian_end: 135f64.to_radians(),
            axis_system: None,
        }
    }
}

impl GsdSphere {
    pub fn references(&self) -> impl Iterator<Item = FeatureId> + '_ {
        self.center
            .iter()
            .chain(self.axis_system.iter())
            .flat_map(|r| r.features())
    }

    pub fn references_mut(&mut self) -> impl Iterator<Item = &mut Reference> {
        self.center.iter_mut().chain(self.axis_system.iter_mut())
    }
}

/// The axes `[x, y, z]` of the axis system `r` stands for: an Axis System
/// feature, or a part of one (or of the absolute system) standing for it.
pub fn axis_system_axes(
    doc: &Document,
    built: &Build,
    r: &Reference,
) -> Result<[DVec3; 3], Failure> {
    let system = match r {
        Reference::Plane(id) => Some(*id),
        Reference::Frame(f) => f.system,
        _ => return Err("err_gsd_axis_system".into()),
    };
    let Some(id) = system else {
        return Ok([DVec3::X, DVec3::Y, DVec3::Z]);
    };
    match crate::reference::feature_geometry(doc, built, id) {
        Ok(crate::reference::Resolved::Frame { x, y, z, .. }) => Ok([x, y, z]),
        _ => Err("err_gsd_axis_system".into()),
    }
}

/// A Cylinder: a tube about an axis through a point.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct GsdCylinder {
    /// The point on the axis.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub point: Option<Reference>,
    /// The axis direction (a line, an edge, a plane's normal, an axis).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub direction: Option<Reference>,
    /// mm; parameter `Radius`.
    pub radius: f64,
    /// Along the direction and against it, mm; parameters `Length1`,
    /// `Length2`.
    pub first: f64,
    pub second: f64,
    /// Mirrored extent: the second length is the first.
    pub mirrored: bool,
}

impl Default for GsdCylinder {
    /// The defaults: radius 20, Length 1 20, Length 2 0 (unverified).
    fn default() -> GsdCylinder {
        GsdCylinder {
            point: None,
            direction: None,
            radius: 20.0,
            first: 20.0,
            second: 0.0,
            mirrored: false,
        }
    }
}

impl GsdCylinder {
    pub fn second_length(&self) -> f64 {
        if self.mirrored {
            self.first
        } else {
            self.second
        }
    }

    pub fn references(&self) -> impl Iterator<Item = FeatureId> + '_ {
        self.point
            .iter()
            .chain(self.direction.iter())
            .flat_map(|r| r.features())
    }

    pub fn references_mut(&mut self) -> impl Iterator<Item = &mut Reference> {
        self.point.iter_mut().chain(self.direction.iter_mut())
    }
}

/// The one face's name.
fn named(feature: FeatureId, solid: kangal_kernel::brep::Solid) -> Body {
    let names = vec![
        FaceName {
            feature,
            role: Role::Side,
            element: ElementId(1),
            piece: 0,
            instance: None,
            seen: None,
        };
        solid.faces.len()
    ];
    Body::new(solid, names)
}

fn kernel_failed(what: impl std::fmt::Display) -> Failure {
    Failure {
        key: "err_gsd_failed",
        detail: Some(Detail::raw(what.to_string())),
    }
}

/// The sheet a Sphere makes, named for `feature`.
pub fn sphere(
    doc: &Document,
    built: &Build,
    def: &GsdSphere,
    feature: FeatureId,
    body_of: BodyOf,
) -> Result<Body, Failure> {
    let center = def.center.as_ref().ok_or("err_gsd_missing")?;
    let c = crate::wireframe::point(doc, built, body_of, center)?;
    let [ax, ay, az] = match &def.axis_system {
        None => [DVec3::X, DVec3::Y, DVec3::Z],
        Some(r) => axis_system_axes(doc, built, r)?,
    };
    let r = def.radius;
    if !r.is_finite() || r <= kangal_kernel::tol::LINEAR {
        return Err("err_gsd_radius".into());
    }
    let (p0, p1, m0, m1) = if def.whole {
        (-FRAC_PI_2, FRAC_PI_2, 0.0, TAU)
    } else {
        (
            def.parallel_start,
            def.parallel_end,
            def.meridian_start,
            def.meridian_end,
        )
    };
    let limit = FRAC_PI_2 + 1e-12;
    if ![p0, p1, m0, m1].iter().all(|a| a.is_finite())
        || p0 < -limit
        || p1 > limit
        || p1 - p0 <= 1e-9
    {
        return Err("err_gsd_sphere_parallels".into());
    }
    let turn = m1 - m0;
    if turn <= 1e-9 || turn > TAU + 1e-9 {
        return Err("err_gsd_sphere_meridians".into());
    }
    // The meridian half-plane at m0: x radial, y the axis (the system's z).
    let radial = ax * m0.cos() + ay * m0.sin();
    let plane = Plane {
        origin: c,
        x: radial,
        y: az,
    };
    let at = |p: f64| DVec2::new(r * p.cos(), r * p.sin());
    let arc = Curve2::Arc {
        center: DVec2::ZERO,
        start: at(p0.max(-FRAC_PI_2)),
        end: at(p1.min(FRAC_PI_2)),
    };
    let paths = find_paths(&[arc], kangal_kernel::tol::LINEAR).map_err(kernel_failed)?;
    let angle = if (turn - TAU).abs() <= 1e-9 {
        TAU
    } else {
        turn
    };
    let (solid, _) =
        kangal_kernel::revolve::revolve_sheet(&plane, &paths, DVec2::ZERO, DVec2::Y, angle)
            .map_err(kernel_failed)?;
    Ok(named(feature, solid))
}

/// The sheet a Cylinder makes, named for `feature`.
pub fn cylinder(
    doc: &Document,
    built: &Build,
    def: &GsdCylinder,
    feature: FeatureId,
    editing: Option<FeatureId>,
    body_of: BodyOf,
) -> Result<Body, Failure> {
    let (Some(point), Some(direction)) = (&def.point, &def.direction) else {
        return Err("err_gsd_missing".into());
    };
    let origin = crate::wireframe::point(doc, built, body_of, point)?;
    let body = match direction {
        Reference::Sub(_) => direction.features().last().and_then(|&f| body_of(f)),
        _ => None,
    };
    let dir = crate::transformation::resolve(doc, built, body.as_deref(), editing, direction)?
        .direction()
        .ok_or("err_ref_not_direction")?
        .normalize_or_zero();
    if dir == DVec3::ZERO {
        return Err("err_ref_not_direction".into());
    }
    let r = def.radius;
    if !r.is_finite() || r <= kangal_kernel::tol::LINEAR {
        return Err("err_gsd_radius".into());
    }
    let (first, second) = (def.first, def.second_length());
    if !first.is_finite() || !second.is_finite() || first + second <= kangal_kernel::tol::LINEAR {
        return Err("err_gsd_cylinder_length".into());
    }
    let hint = if dir.x.abs() < 0.9 {
        DVec3::X
    } else {
        DVec3::Y
    };
    let frame = Frame::new(origin, dir, hint).ok_or("err_gsd_failed")?;
    let surface = Surface::Cylinder(Cylinder { frame, radius: r });
    let solid = kangal_kernel::body::surface_patch(&surface, [0.0, TAU], [-second, first])
        .map_err(kernel_failed)?;
    Ok(named(feature, solid))
}
