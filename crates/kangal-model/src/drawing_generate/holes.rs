// SPDX-License-Identifier: AGPL-3.0-or-later
//! The holes a part offers its drawing: what their features say, where they
//! and their copies are, and whether they go through (docs/design/
//! shop-notes.md).

use super::{faces, tolerance, DesignKind};
use crate::build::Build;
use crate::doc::{Document, FeatureId, FeatureKind, Hole, HoleType, LimitType, Thread};
use crate::hole;
use crate::naming::Role;
use crate::thread;
use glam::DVec3;
use kangal_drafting::drawing_hole::{HoleHead, HoleSource, HoleSpec, HoleThread};
use kangal_kernel::surface::Surface;

/// A length shorter than this (mm) is none.
const TINY: f64 = 1e-6;

/// A number as the name of a thread has it.
fn number(v: f64) -> String {
    let s = format!("{v:.3}");
    s.trim_end_matches('0').trim_end_matches('.').to_owned()
}

/// `M8`, `M10x1`, `1/4-20 UNC`: the row of its table, else as a metric thread.
fn name_of(t: &Thread) -> String {
    if let Some(row) = thread::row_of(t) {
        return thread::table(t.standard)[row].name.to_owned();
    }
    let coarse = thread::METRIC_COARSE
        .iter()
        .find(|s| (s.diameter - t.diameter).abs() < 1e-9 && (s.pitch - t.pitch).abs() < 1e-9);
    match coarse {
        Some(size) => size.name.to_owned(),
        None => format!("M{}x{}", number(t.diameter), number(t.pitch)),
    }
}

/// How far the walls of hole `id` go from `top` along the unit `dir`, and
/// whether the hole has a bottom in the built part.
fn reach(built: &Build, id: FeatureId, top: DVec3, dir: DVec3) -> (f64, bool) {
    let mut far = 0.0_f64;
    let mut bottom = false;
    for shape in &built.shapes {
        let mut walls = Vec::new();
        for (i, name) in shape.faces.iter().enumerate() {
            if name.feature != id || name.instance.is_some() {
                continue;
            }
            match name.role {
                Role::EndCap => bottom = true,
                Role::Side if name.element == hole::WALL => {
                    // Of a hole at several points only the walls at this one.
                    let here = match &shape.solid.faces[i].surface {
                        Surface::Cylinder(c) => {
                            (c.frame.origin - top).cross(dir).length() < 1e-6 * (1.0 + top.length())
                        }
                        _ => true,
                    };
                    if here {
                        walls.push(i);
                    }
                }
                _ => {}
            }
        }
        let found = kangal_kernel::extents::faces_along(&shape.solid, &walls, &[dir]);
        if let Some((spans, _)) = found.filter(|_| !walls.is_empty()) {
            far = far.max(spans[0][1] - top.dot(dir));
        }
    }
    (far, bottom)
}

/// The tap a Thread/Tap feature put in the hole about the axis `top`, `dir`.
fn tapped(built: &Build, top: DVec3, dir: DVec3) -> Option<(Thread, f64)> {
    let on_axis = |g: &crate::thread_tap::ThreadGeometry| {
        g.tap
            && g.direction.cross(dir).length() < 1e-6
            && (g.origin - top).cross(dir).length() < 1e-6 * (1.0 + top.length())
    };
    let (_, g) = built.threads.iter().find(|(_, g)| on_axis(g))?;
    let mut t = Thread {
        threaded: true,
        diameter: g.diameter,
        depth: g.depth,
        pitch: g.pitch,
        left_handed: g.left_handed,
        ..Thread::default()
    };
    // The row it was picked from, by its name.
    if let Some(name) = g.size {
        let of = |s: &crate::doc::ThreadStandard| thread::names(*s).contains(&name);
        t.standard = crate::doc::ThreadStandard::ALL
            .into_iter()
            .find(of)
            .unwrap_or_default();
    }
    let from = (g.origin - top).dot(dir).max(0.0);
    Some((t, from + g.depth))
}

fn head_of(h: &Hole) -> Option<HoleHead> {
    let (diameter, depth) = (h.head_diameter, h.head_depth);
    let angle = h.head_angle.to_degrees();
    Some(match h.kind {
        HoleType::Counterbored => HoleHead::Bore { diameter, depth },
        HoleType::Countersunk => HoleHead::Sink { diameter, angle },
        HoleType::Counterdrilled => HoleHead::Drill {
            diameter,
            depth,
            angle,
        },
        HoleType::Simple | HoleType::Tapered => return None,
    })
}

/// The holes of part `doc` built as `built`; none of a product or a drawing.
pub fn holes_of(doc: &Document, built: &Build) -> Vec<HoleSource> {
    if doc.is_drawing() || doc.is_product() {
        return Vec::new();
    }
    let mut out = Vec::new();
    for f in &doc.state.features {
        let FeatureKind::Hole(h) = &f.kind else {
            continue;
        };
        if f.deactivated || built.failed(f.id) {
            continue;
        }
        let Ok((plane, c)) = hole::placement(doc, built, h) else {
            continue;
        };
        let top = plane.point(c, 0.0);
        let normal = plane.normal().normalize_or_zero();
        let radius = h.diameter / 2.0;
        let round = DesignKind::Round {
            center: top,
            normal,
            radius,
            diameter: true,
        };
        // A hole along a direction of its own stands aslant on its plane.
        let own = match h.direction {
            None => Some(hole::direction(&plane, h).normalize_or_zero()),
            Some(_) => faces::axis_near(built, f.id, top),
        };
        let Some(dir) = own.filter(|d| *d != DVec3::ZERO) else {
            continue;
        };
        let (far, bottom) = reach(built, f.id, top, dir);
        let through = !bottom && far > TINY;
        let thread = match h.thread.threaded {
            true => Some((h.thread, h.thread.depth)),
            false => tapped(built, top, dir),
        };
        let thread = thread.map(|(t, depth)| HoleThread {
            name: name_of(&t),
            left: t.left_handed,
            // All the way through a hole that goes through is no depth.
            depth: (!through || depth < far - TINY).then_some(depth),
        });
        let drilled = h.limit.kind == LimitType::Dimension;
        let depth = drilled
            .then_some(h.limit.length.abs())
            .or((far > TINY).then_some(far));
        let mut places = vec![[top, dir]];
        for kind in faces::rounds(built, &[f.id], &round) {
            if let DesignKind::Round { center, normal, .. } = kind {
                places.push(top_of(built, f.id, center, normal, [top, dir]));
            }
        }
        out.push(HoleSource {
            spec: HoleSpec {
                feature: f.name.clone(),
                diameter: h.diameter,
                tolerance: tolerance::of_hole(h),
                depth: depth.filter(|_| !through),
                through,
                thread,
                head: head_of(h),
                count: places.len(),
            },
            places,
            reach: far.max(depth.unwrap_or(0.0)),
        });
    }
    out
}

/// Where a copy of hole `id` begins whose wall is about the axis through
/// `center` along `normal`, and the way it goes: as far from the ends of its
/// wall as the hole itself, `own`, is from those of its own.
fn top_of(
    built: &Build,
    id: FeatureId,
    center: DVec3,
    normal: DVec3,
    [top, dir]: [DVec3; 2],
) -> [DVec3; 2] {
    let axis = normal.normalize_or_zero();
    // A copy goes the same way where its axis says no other.
    let way = if axis.dot(dir) < 0.0 { -axis } else { axis };
    let own = faces::wall_along(built, id, top, dir);
    let copy = faces::wall_along(built, id, center, way);
    match (own, copy) {
        (Some((lo, _)), Some((from, _))) => [center + way * (from - lo), way],
        _ => [center + way * (top - center).dot(way), way],
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::doc::ThreadStandard;

    #[test]
    fn a_thread_is_named_as_its_table_has_it() {
        let t = |diameter, pitch, standard| Thread {
            threaded: true,
            diameter,
            pitch,
            standard,
            ..Thread::default()
        };
        assert_eq!(name_of(&t(8.0, 1.25, ThreadStandard::MetricCoarse)), "M8");
        assert_eq!(name_of(&t(10.0, 1.0, ThreadStandard::MetricFine)), "M10x1");
        // Typed: the usual pitch is not said.
        assert_eq!(name_of(&t(8.0, 1.25, ThreadStandard::Custom)), "M8");
        assert_eq!(name_of(&t(11.0, 0.75, ThreadStandard::Custom)), "M11x0.75");
    }
}
