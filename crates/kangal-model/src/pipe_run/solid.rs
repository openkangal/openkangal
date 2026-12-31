// SPDX-License-Identifier: AGPL-3.0-or-later
//! The solid of a pipe run: a tube for every stretch between two items, its
//! elbows in it, and a ring for every flange. What stands between flanges is a
//! part of its own; its room stays open. Of a duct or tray the same is made
//! with a rectangle or a channel instead of a circle.
//!
//! The elements of a stretch are those of a tube and `2000 k`, those of a
//! flange `2000 j + 1000`.

use super::section;
use super::worked::{told, worked, Worked};
use super::{PipeRun, PipeSize};
use crate::body::{self, Body, Failure};
use crate::build::Build;
use crate::doc::{BarSection, Document, FeatureId, PathCorner, Rib};
use crate::naming::{FaceName, Role};
use crate::sketch::ElementId;
use glam::DVec3;
use kangal_kernel::boolean::Operation;
use kangal_kernel::rib::{sweep, through, with_corners, Control, Corner, SweepSpec, SweepTag};

/// Between the elements of two parts.
const APART: u32 = 1000;

/// The solid the feature adds to its body; what is wrong with the run goes
/// into `note`.
pub fn tool(
    doc: &Document,
    built: &Build,
    data: &PipeRun,
    feature: Option<FeatureId>,
    input: Option<&Body>,
    note: &mut Option<Failure>,
) -> Result<Body, Failure> {
    let worked = worked(doc, built, data, feature, input)?;
    let body = made(doc, built, data, &worked, feature)?;
    if note.is_none() {
        *note = worked.warning();
    }
    Ok(body)
}

/// The solid of a run that is worked out.
pub fn made(
    doc: &Document,
    built: &Build,
    data: &PipeRun,
    worked: &Worked,
    feature: Option<FeatureId>,
) -> Result<Body, Failure> {
    let (size, walked) = (&worked.size, &worked.walked);
    if size.is_flat() {
        return united(doc, size, flat(data, worked, feature)?);
    }
    let tube = |points: &[DVec3], outer: f64, inner: f64, first: u32| {
        let mut bar = Rib::bar(BarSection::Round { outer, inner });
        bar.more.points = points.iter().map(|p| p.to_array()).collect();
        if points.len() > 2 {
            bar.more.corner = Some(PathCorner::Round {
                radius: worked.run.radius,
            });
        }
        let mut body = crate::rib::tool(doc, built, &bar, true, feature, None, &|_| None)?;
        for face in &mut body.faces {
            face.element.0 += first;
        }
        Ok::<Body, Failure>(body)
    };
    let mut parts = Vec::new();
    let inner = size.outer - 2.0 * size.wall;
    for (k, points) in walked.stretches.iter().enumerate() {
        let outer = size.outer + 2.0 * data.cover;
        parts.push(tube(points, outer, inner, 2 * k as u32 * APART)?);
    }
    if size.flange_diameter > size.outer + 2.0 * data.cover && size.flange_thickness > 0.0 {
        for (k, disc) in walked.flanges.iter().enumerate() {
            let ends = [disc.face, disc.face + size.flange_thickness * disc.into];
            // Its bore lies in the wall of the pipe, not on a face of it.
            let bore = size.outer - size.wall;
            let first = (2 * k as u32 + 1) * APART;
            parts.push(tube(&ends, size.flange_diameter, bore, first)?);
        }
    }
    united(doc, size, parts)
}

/// The parts of a run as one solid.
fn united(doc: &Document, size: &PipeSize, parts: Vec<Body>) -> Result<Body, Failure> {
    let mut parts = parts.into_iter();
    let mut whole = parts.next().ok_or("err_pipe_points")?;
    for part in parts {
        let both = body::combine(doc, Operation::Unite, &whole, &part)?;
        whole = both.ok_or_else(|| told("err_bool_result", size.name.clone()))?;
    }
    Ok(whole)
}

/// The stretches of a duct or tray and the frames of its flanges, named like
/// those of a pipe.
fn flat(data: &PipeRun, worked: &Worked, feature: Option<FeatureId>) -> Result<Vec<Body>, Failure> {
    let (size, walked) = (&worked.size, &worked.walked);
    let me = feature.unwrap_or(FeatureId(0));
    let bar = |points: &[DVec3], up: DVec3, [grow, into]: [f64; 2], first: u32| {
        let failed = || Failure::from("err_pipe_shape");
        let (mut path, _) = through(points, false).map_err(|_| failed())?;
        if points.len() > 2 {
            let round = Corner::Round(worked.run.radius);
            path = with_corners(&path, round).map_err(|_| failed())?;
        }
        let (at, way) = path.segs[0].start();
        let (regions, ids) = section::outline(size, grow, into)?;
        let plane = section::plane(at, way, up);
        let spec = SweepSpec::new(Control::KeepAngle);
        let swept = sweep(&plane, &regions, &path, &spec).map_err(|_| failed())?;
        let name = |tag: &SweepTag| {
            let (role, element) = match tag {
                SweepTag::Side { curve, .. } => (Role::Side, ids[*curve].0),
                SweepTag::StartCap { .. } => (Role::StartCap, 1),
                SweepTag::EndCap { .. } => (Role::EndCap, 1),
            };
            FaceName::new(me, role, ElementId(first + element), 0)
        };
        let mut faces: Vec<FaceName> = swept.tags.iter().map(name).collect();
        body::number_pieces(&swept.solid, &mut faces);
        Ok::<Body, Failure>(Body::new(swept.solid, faces))
    };
    let mut parts = Vec::new();
    // Between its two ends each point of a stretch is a corner of the run.
    let mut leg = 0;
    for (k, points) in walked.stretches.iter().enumerate() {
        let up = worked.ups[leg];
        let first = 2 * k as u32 * APART;
        parts.push(bar(points, up, [data.cover, size.wall], first)?);
        leg += points.len() - 2;
    }
    let beyond = 0.5 * (size.flange_diameter - size.outer);
    if beyond > data.cover && size.flange_thickness > 0.0 {
        for (k, disc) in walked.flanges.iter().enumerate() {
            let ends = [disc.face, disc.face + size.flange_thickness * disc.into];
            let first = (2 * k as u32 + 1) * APART;
            let up = worked.ups[leg_of(&worked.points, disc.face)];
            parts.push(bar(&ends, up, [beyond, 0.5 * size.wall], first)?);
        }
    }
    Ok(parts)
}

/// The leg `p` lies on.
fn leg_of(points: &[DVec3], p: DVec3) -> usize {
    let off = |w: &[DVec3]| {
        let (line, to) = (w[1] - w[0], p - w[0]);
        let part = (to.dot(line) / line.length_squared()).clamp(0.0, 1.0);
        to.distance(part * line)
    };
    let legs = points.windows(2).map(off).enumerate();
    legs.min_by(|a, b| a.1.total_cmp(&b.1)).map_or(0, |l| l.0)
}
