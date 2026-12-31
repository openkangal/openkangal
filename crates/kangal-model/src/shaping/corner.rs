// SPDX-License-Identifier: AGPL-3.0-or-later
//! Corner: an arc that rounds the corner of curves in one plane, or on a
//! surface (docs/design/surface-options.md §7, §18).

use super::*;
use crate::parallel::Support;
use kangal_kernel::gsd_wire::{corner as kc, corner_on, corner_seen, corner_soft, GsdWireError};
use serde::{Deserialize, Serialize};

/// An arc of `radius` that touches the curves `first` and `second`; with
/// `second` absent, one at every sharp corner of `first`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Corner {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub first: Option<Reference>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub second: Option<Reference>,
    /// The surface both curves lie on, where they lie in no plane.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub support: Option<Reference>,
    /// Parameter `Radius`.
    pub radius: f64,
    /// Which of the arcs that touch both curves, the one nearest where they
    /// meet first; counted round when there are fewer.
    #[serde(default)]
    pub solution: u32,
    /// The curves cut at the arc and joined to it.
    #[serde(default = "yes")]
    pub trim_first: bool,
    #[serde(default = "yes")]
    pub trim_second: bool,
    /// One curve alone: corners with a radius of their own, counted from 0
    /// along the curve; 0 leaves a corner sharp.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub own: Vec<wf::CornerRadius>,
    /// The direction two curves that share no plane are looked at: the corner
    /// is an arc of the radius in that view and goes over in height.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub seen: Option<Reference>,
    /// The bend grows evenly from the curves and back; `radius` is the least
    /// it has. Between straight curves.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub soft: bool,
}

impl Corner {
    /// The radius at corner `k` of one curve.
    pub fn radius_at(&self, k: usize) -> f64 {
        let own = self.own.iter().find(|c| c.point == k);
        own.map_or(self.radius, |c| c.radius)
    }

    pub fn set_radius_at(&mut self, k: usize, radius: f64) {
        self.own.retain(|c| c.point != k);
        if radius != self.radius {
            self.own.push(wf::CornerRadius { point: k, radius });
            self.own.sort_by_key(|c| c.point);
        }
    }
}

/// How many corners the curve `r` has.
pub fn corner_count(doc: &Document, built: &Build, r: &Reference, body_of: BodyOf) -> usize {
    curves(doc, built, body_of, r).map_or(0, |pieces| kc::count(&pieces))
}

fn yes() -> bool {
    true
}

impl Default for Corner {
    fn default() -> Corner {
        Corner {
            first: None,
            second: None,
            support: None,
            radius: 5.0,
            solution: 0,
            trim_first: true,
            trim_second: true,
            own: Vec::new(),
            seen: None,
            soft: false,
        }
    }
}

fn refused(e: GsdWireError) -> Failure {
    match e {
        GsdWireError::BadValue("off_support") => "err_gsd_parallel_off_support".into(),
        GsdWireError::BadValue("legs") => "err_corner_soft_legs".into(),
        GsdWireError::BadValue("turn") => "err_corner_soft_turn".into(),
        GsdWireError::BadValue("direction") | GsdWireError::Parallel => "err_corner_seen".into(),
        GsdWireError::BadValue(_) => "err_gsd_radius".into(),
        GsdWireError::NotPlanar => "err_corner_plane".into(),
        GsdWireError::NotChained => "err_corner_chain".into(),
        GsdWireError::NoResult => "err_corner_none".into(),
        GsdWireError::ConcaveCorner { joint } => with("err_corner_fit", format!("{}", joint + 1)),
        e => with("err_gsd_failed", e.to_string()),
    }
}

pub fn corner(
    doc: &Document,
    built: &Build,
    def: &Corner,
    feature: FeatureId,
    body_of: BodyOf,
) -> Result<Body, Failure> {
    corner_told(doc, built, def, feature, body_of).map(|made| made.0)
}

/// [`corner`], and the least radius of an arc that goes over in height.
pub fn corner_told(
    doc: &Document,
    built: &Build,
    def: &Corner,
    feature: FeatureId,
    body_of: BodyOf,
) -> Result<(Body, Option<f64>), Failure> {
    let first = def.first.as_ref().ok_or("err_gsd_missing")?;
    let first = curves(doc, built, body_of, first)?;
    // On a plane the corner is an arc, whether or not it was named.
    let on = match &def.support {
        Some(r) => match Support::of(doc, built, body_of, r)? {
            Support::Plane(_) => None,
            Support::Faces(on) => Some(on),
        },
        None => None,
    };
    if def.soft && on.is_some() {
        return Err("err_corner_soft_legs".into());
    }
    let Some(second) = &def.second else {
        let radius = |k| def.radius_at(k);
        let run = match &on {
            Some(on) => corner_on::rounded_on(&first, &radius, on),
            None if def.soft => corner_soft::softened(&first, &radius),
            None => kc::rounded_by(&first, &radius),
        };
        let run = run.map_err(|e| match e {
            GsdWireError::NoResult => "err_corner_smooth".into(),
            e => refused(e),
        })?;
        return Ok((wf::wire_body(feature, &run)?, None));
    };
    let second = curves(doc, built, body_of, second)?;
    let flat = match &on {
        Some(on) => corner_on::corners_on(&first, &second, def.radius, on),
        None if def.soft => corner_soft::soft_corner(&first, &second, def.radius).map(|c| vec![c]),
        None => kc::corners(&first, &second, def.radius),
    };
    let which = |count: usize| def.solution as usize % count;
    let (one, least) = match (flat, &def.seen) {
        (Err(GsdWireError::NotPlanar), Some(r)) => {
            let along = crate::gsd_surface::direction(doc, built, body_of, feature, r)?;
            let mut found =
                corner_seen::corners_seen(&first, &second, def.radius, along).map_err(refused)?;
            let one = found.swap_remove(which(found.len()));
            (one.corner, Some(one.least))
        }
        (flat, _) => {
            let mut found = flat.map_err(refused)?;
            (found.swap_remove(which(found.len())), None)
        }
    };
    let mut run = Vec::new();
    if def.trim_first {
        run.extend(one.first);
    }
    run.push(one.arc);
    if def.trim_second {
        run.extend(one.second);
    }
    Ok((wf::wire_body(feature, &run)?, least))
}
