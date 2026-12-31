// SPDX-License-Identifier: AGPL-3.0-or-later
//! Axis systems, their parts and those of the part origin
//! (docs/design/features.md §18).

use super::{feature_geometry, PartGeometry, Resolved, Resolver};
use crate::build::Build;
use crate::doc::{Document, Reference};
use glam::DVec3;
use kangal_kernel::geom::Plane;
pub use kangal_sketch::refs::{FramePart, FrameRef};
use serde::{Deserialize, Serialize};

/// An axis system's definition, by elements or by numbers.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum AxisSystemDef {
    /// An origin point and up to three axis directions, each optional and
    /// reversible. Missing axes are completed to a right-handed orthonormal
    /// system (features.md §18); without any the axes are the part's.
    Standard {
        /// A point; `None`: the part origin.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        origin: Option<Reference>,
        /// Each a direction: a line, a straight edge, a plane's normal, an
        /// axis of a face or of an axis system.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        x: Option<Reference>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        y: Option<Reference>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        z: Option<Reference>,
        /// Reverse of X, Y and Z, in that order.
        #[serde(default)]
        reversed: [bool; 3],
    },
    /// By numbers: the origin `at` from a point along the part's axes, and
    /// the part's axes turned about Z, then about the X so made, then about
    /// the Z so made ([`super::turned_axes`]).
    Euler {
        /// A point; `None`: the part origin.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        origin: Option<Reference>,
        /// mm.
        at: [f64; 3],
        /// Radians.
        angles: [f64; 3],
    },
}

impl AxisSystemDef {
    pub fn references(&self) -> Vec<&Reference> {
        match self {
            AxisSystemDef::Standard {
                origin, x, y, z, ..
            } => origin.iter().chain(x).chain(y).chain(z).collect(),
            AxisSystemDef::Euler { origin, .. } => origin.iter().collect(),
        }
    }

    pub fn references_mut(&mut self) -> Vec<&mut Reference> {
        match self {
            AxisSystemDef::Standard {
                origin, x, y, z, ..
            } => origin
                .iter_mut()
                .chain(x.iter_mut())
                .chain(y.iter_mut())
                .chain(z.iter_mut())
                .collect(),
            AxisSystemDef::Euler { origin, .. } => origin.iter_mut().collect(),
        }
    }
}

/// The part `part` of the frame at `origin` with axes `axes`.
pub fn frame_part(origin: DVec3, axes: [DVec3; 3], part: FramePart) -> PartGeometry {
    let [x, y, z] = axes;
    let plane = |a: DVec3, b: DVec3| PartGeometry::Plane(Plane { origin, x: a, y: b });
    match part {
        FramePart::Origin => PartGeometry::Point(origin),
        FramePart::X => PartGeometry::Axis(origin, x),
        FramePart::Y => PartGeometry::Axis(origin, y),
        FramePart::Z => PartGeometry::Axis(origin, z),
        FramePart::Xy => plane(x, y),
        FramePart::Yz => plane(y, z),
        FramePart::Zx => plane(z, x),
    }
}

/// What `frame` stands for in space: a part of the part origin, or of an
/// axis system feature the update resolved.
pub fn frame_geometry(
    doc: &Document,
    built: &Build,
    frame: FrameRef,
) -> Result<PartGeometry, &'static str> {
    let (origin, axes) = match frame.system {
        None => (DVec3::ZERO, [DVec3::X, DVec3::Y, DVec3::Z]),
        Some(id) => match feature_geometry(doc, built, id)? {
            Resolved::Frame { origin, x, y, z } => (origin, [x, y, z]),
            _ => return Err("err_ref_missing"),
        },
    };
    Ok(frame_part(origin, axes, frame.part))
}

/// The plane of a frame part, or the reason it is none.
pub fn frame_plane(doc: &Document, built: &Build, frame: FrameRef) -> Result<Plane, &'static str> {
    match frame_geometry(doc, built, frame)? {
        PartGeometry::Plane(p) => Ok(p),
        _ => Err("err_ref_no_plane"),
    }
}

/// The axes of an axis system from its given directions (each already
/// reversed as asked): a right-handed orthonormal system, completed as
/// described in features.md §18, or the i18n key of why there is none.
pub fn complete_axes(given: [Option<DVec3>; 3]) -> Result<[DVec3; 3], &'static str> {
    const PARALLEL: f64 = 1e-9;
    let mut dirs = [None; 3];
    for (i, g) in given.iter().enumerate() {
        if let Some(d) = g {
            dirs[i] = Some(d.try_normalize().ok_or("err_axis_degenerate")?);
        }
    }
    let part = [DVec3::X, DVec3::Y, DVec3::Z];
    // The first given axis is kept; the next one (in X, Y, Z order after it)
    // is made perpendicular to it in their common plane; the third follows
    // right-handed.
    let Some(i) = dirs.iter().position(Option::is_some) else {
        return Ok(part);
    };
    let a = dirs[i].unwrap_or(part[i]);
    let (j, k) = ((i + 1) % 3, (i + 2) % 3);
    // The second axis: given (j, else k), else the part's axis least
    // parallel to `a`.
    let (second, b_raw) = match (dirs[j], dirs[k]) {
        (Some(b), _) => (j, b),
        (None, Some(c)) => (k, c),
        (None, None) => {
            let b = if a.dot(part[j]).abs() < 0.9 {
                part[j]
            } else {
                part[k]
            };
            (if a.dot(part[j]).abs() < 0.9 { j } else { k }, b)
        }
    };
    let b = b_raw - a * a.dot(b_raw);
    if b.length() <= PARALLEL {
        return Err("err_axis_parallel");
    }
    let b = b.normalize();
    let mut axes = [DVec3::ZERO; 3];
    axes[i] = a;
    axes[second] = b;
    // Right-handed: x = y × z, y = z × x, z = x × y.
    let third = 3 - i - second;
    axes[third] = axes[(third + 1) % 3].cross(axes[(third + 2) % 3]);
    // A given third axis must agree: along the completed one.
    if let (Some(c), true) = (dirs[third], dirs[j].is_some() && dirs[k].is_some()) {
        let along = c.dot(axes[third]);
        if along < 0.0 {
            return Err("err_axis_left_handed");
        }
        if c.cross(axes[third]).length() > 1e-6 {
            return Err("err_axis_not_orthogonal");
        }
    }
    Ok(axes)
}

impl Resolver<'_> {
    pub fn axis_system(&self, def: &AxisSystemDef) -> Result<Resolved, &'static str> {
        let from = |origin: &Option<Reference>| match origin {
            Some(r) => self.point(r),
            None => Ok(DVec3::ZERO),
        };
        let (origin, x, y, z, reversed) = match def {
            AxisSystemDef::Standard {
                origin,
                x,
                y,
                z,
                reversed,
            } => (origin, x, y, z, reversed),
            AxisSystemDef::Euler { origin, at, angles } => {
                let origin = from(origin)? + DVec3::from_array(*at);
                let [x, y, z] = super::turned_axes(*angles);
                if !origin.is_finite() || !(x + y + z).is_finite() {
                    return Err("err_bad_value");
                }
                return Ok(Resolved::Frame { origin, x, y, z });
            }
        };
        let origin = from(origin)?;
        let mut given = [None; 3];
        for (i, r) in [x, y, z].into_iter().enumerate() {
            if let Some(r) = r {
                let d = self.direction(r)?;
                given[i] = Some(if reversed[i] { -d } else { d });
            }
        }
        // A reversed axis that is not given reverses the completed one; a
        // left-handed system is refused.
        let mut axes = complete_axes(given)?;
        let flips = (0..3)
            .filter(|&i| given[i].is_none() && reversed[i])
            .count();
        if flips > 0 {
            for i in 0..3 {
                if given[i].is_none() && reversed[i] {
                    axes[i] = -axes[i];
                }
            }
            if axes[0].cross(axes[1]).dot(axes[2]) < 0.0 {
                return Err("err_axis_left_handed");
            }
        }
        if !origin.is_finite() {
            return Err("err_bad_value");
        }
        let [x, y, z] = axes;
        Ok(Resolved::Frame { origin, x, y, z })
    }
}
