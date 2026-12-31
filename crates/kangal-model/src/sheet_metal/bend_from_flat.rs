// SPDX-License-Identifier: AGPL-3.0-or-later
//! Bend From Flat in the core (docs/design/sheetmetal-flanges.md): its
//! replay on the sheet, one bend for each line of the sketch.

use super::bend_k::line_k;
use super::names::BendBy;
use super::{kernel_failure, sheet_of, Sheet, PER_EDGE};
use crate::body::Failure;
use crate::build::Build;
use crate::doc::{Document, FeatureId, SheetMetalParameters, SmBendFromFlat};
use glam::DVec3;
use kangal_kernel::sheet::{self as ks, BendSide, SheetPart};
use std::f64::consts::FRAC_PI_2;

/// Bend From Flat: each line of the sketch bends the wall it lies on.
pub(super) fn bend_lines(
    doc: &Document,
    built: &Build,
    params: &SheetMetalParameters,
    before: &Sheet,
    id: FeatureId,
    x: &SmBendFromFlat,
) -> Result<Sheet, Failure> {
    let sketch = x.sketch.ok_or("err_sm_bend_no_sketch")?;
    let sk = doc.sketch(sketch).ok_or("err_sm_bend_no_sketch")?;
    if let Some(r) = x.radius {
        if r < params.min_bend_radius - kangal_kernel::tol::LINEAR {
            return Err("err_sm_radius_below_min".into());
        }
    }
    let plane = crate::build::profile_plane(doc, built, sketch).map_err(|_| "err_upstream")?;
    let lines: Vec<([DVec3; 2], f64)> = sk
        .profile_elements()
        .iter()
        .map(|e| match e.curve {
            crate::sketch::SketchEntity::Line { a, b } => {
                let line = [plane.point(a, 0.0), plane.point(b, 0.0)];
                Ok((line, x.angle_of(e.id)))
            }
            _ => Err(Failure::from("err_sm_bend_not_line")),
        })
        .collect::<Result<_, _>>()?;
    if lines.is_empty() {
        return Err("err_sm_bend_not_line".into());
    }
    let right = |a: &f64| a.is_finite() && *a > 0.0 && *a < std::f64::consts::PI;
    if !lines.iter().all(|(_, a)| right(a)) {
        return Err("err_sm_angle".into());
    }
    if x.step.is_some() && lines.iter().any(|(_, a)| *a < FRAC_PI_2 - 1e-9) {
        return Err("err_sm_joggle_angle".into());
    }
    let mut note = None;
    let mut part = before.part.clone();
    let mut names = before.names.clone();
    let mut solid = None;
    for (n, (line, angle)) in lines.iter().enumerate() {
        let k = line_k(params, x, *angle)?;
        let wall = wall_under(&part, line).ok_or("err_sm_bend_no_wall_under")?;
        let w = &part.walls[wall];
        let spec = ks::BendLineSpec {
            wall,
            line: line.map(|p| w.plane.project(p)),
            angle: std::f64::consts::PI - angle,
            side: if x.reverse {
                BendSide::Negative
            } else {
                BendSide::Positive
            },
            radius: x.radius,
            k_factor: Some(k.kernel()),
            flip_fixed: x.flip_fixed,
            place: x.line.kernel(),
        };
        // A joggle makes two walls and two bends of every line.
        let made = match x.step {
            Some(height) => ks::joggle_from_flat(&part, &spec, height),
            None => ks::bend_from_flat(&part, &spec),
        }
        .map_err(kernel_failure)?;
        let each = made.part.bends.len() - part.bends.len();
        for j in 0..each {
            names.walls.push(names.walls[wall].clone());
            let number = (n * each + j) as u32;
            names.bends.push(BendBy::new(id, PER_EDGE * number));
        }
        note = note.or(k.note());
        part = made.part;
        solid = Some(made.solid);
    }
    let solid = solid.ok_or("err_sm_bend_not_line")?;
    let mut sheet = sheet_of(part, names, id, solid);
    sheet.note = note;
    Ok(sheet)
}

/// The wall a bend line lies on: parallel to it, the line's middle inside
/// its outline, the nearest one along the normal.
fn wall_under(part: &SheetPart, line: &[DVec3; 2]) -> Option<usize> {
    let mid = (line[0] + line[1]) / 2.0;
    let dir = line[1] - line[0];
    let t = part.params.thickness;
    part.walls
        .iter()
        .enumerate()
        .filter(|(_, w)| {
            dir.dot(w.plane.normal()).abs() < 1e-6 * dir.length()
                && kangal_kernel::profile::contains(&w.region.outer.outline(), w.plane.project(mid))
        })
        .map(|(i, w)| {
            let h = (mid - w.plane.origin).dot(w.plane.normal());
            let away = (h - part.offset - t / 2.0).abs();
            (away, i)
        })
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, i)| i)
}
