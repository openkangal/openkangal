// SPDX-License-Identifier: AGPL-3.0-or-later
//! Rolled Wall and Transition in the core (docs/design/sheetmetal-rolled.md):
//! what their sketches say, and the first sheet of a body made of it.

use super::{bend_k, kernel_failure, sheet_of, Names, Origin, Sheet, SmRollSize, SmRolled};
use super::{BendBy, SmTransition};
use crate::body::Failure;
use crate::build::Build;
use crate::doc::{Document, FeatureId, SheetMetalParameters};
use crate::sketch::SketchEntity;
use glam::DVec2;
use kangal_kernel::geom::Plane;
use kangal_kernel::profile::{arc_sweep, Loop, LoopKind, Region, Seg};
use kangal_kernel::sheet::{self as ks, ConeSpec, RollSize, TransitionSpec, TubeSpec};
use std::f64::consts::TAU;

/// The flat pieces of a quarter of a smooth transition: in the flat sheet, and
/// in the drawn solid.
const SMOOTH: [usize; 2] = [64, 16];

/// The circle or arc a round sheet stands on.
struct Round {
    plane: Plane,
    centre: DVec2,
    radius: f64,
    /// Where it begins and how far it goes to the left; `None`: all round.
    arc: Option<(f64, f64)>,
}

fn round(doc: &Document, built: &Build, sketch: FeatureId) -> Result<Round, Failure> {
    let sk = doc.sketch(sketch).ok_or("err_sm_rolled_no_sketch")?;
    let plane = crate::build::profile_plane(doc, built, sketch).map_err(|_| "err_upstream")?;
    let all = sk.profile_elements();
    let mut curves = (all.iter()).filter(|e| !matches!(e.curve, SketchEntity::Point { .. }));
    let (Some(one), None) = (curves.next(), curves.next()) else {
        return Err("err_sm_rolled_curve".into());
    };
    let (centre, radius, arc) = match &one.curve {
        SketchEntity::Circle { center, radius } => (*center, *radius, None),
        SketchEntity::Arc { center, start, end } => {
            let sweep = arc_sweep(*center, *start, *end);
            let from = (*start - *center).to_angle();
            (*center, center.distance(*start), Some((from, sweep)))
        }
        _ => return Err("err_sm_rolled_curve".into()),
    };
    Ok(Round {
        plane,
        centre,
        radius,
        arc,
    })
}

/// Names for a sheet of `walls` walls that `id` made alone.
fn own_names(id: FeatureId, walls: usize) -> Names {
    let base = |k: usize| super::PER_EDGE * k as u32;
    Names {
        walls: (0..walls)
            .map(|k| Origin::OnEdge {
                feature: id,
                base: base(k),
            })
            .collect(),
        bends: (1..walls).map(|k| BendBy::new(id, base(k))).collect(),
        ..Names::default()
    }
}

/// A Rolled Wall, the first sheet of its body.
pub(super) fn rolled(
    doc: &Document,
    built: &Build,
    params: &SheetMetalParameters,
    id: FeatureId,
    x: &SmRolled,
) -> Result<Sheet, Failure> {
    let on = round(doc, built, x.sketch.ok_or("err_sm_rolled_no_sketch")?)?;
    let t = params.thickness;
    let (size, in_by) = match x.size {
        SmRollSize::Inner => (RollSize::Inner, 0.0),
        SmRollSize::Middle => (RollSize::Middle, 0.5 * t),
        SmRollSize::Outer => (RollSize::Outer, t),
    };
    let (start, sweep) = on.arc.unwrap_or((x.seam, TAU));
    let slit = if on.arc.is_some() { 0.0 } else { x.slit };
    let long = x.length;
    let other = x.other.filter(|_| x.straight == [0.0; 2] && x.back == 0.0);
    if x.other.is_some() && other.is_none() {
        return Err("err_sm_rolled_cone_straight".into());
    }
    if !(long.is_finite() && long + x.back > 1e-6) {
        return Err("err_sm_wall_length".into());
    }
    let tight = on.radius.min(other.map_or(f64::MAX, |d| 0.5 * d)) - in_by;
    let k = bend_k(params, None, tight.max(1e-3), sweep)?;
    let made = match other {
        Some(d) => ks::cone(
            &on.plane,
            &ConeSpec {
                centre: on.centre,
                radii: [on.radius, 0.5 * d],
                height: if x.reverse { -long } else { long },
                size,
                level: x.level,
                start,
                sweep,
                slit,
                k: k.kernel(),
            },
            &params.sheet(),
        ),
        None => {
            let [from, to] = match x.reverse {
                true => [-long, x.back],
                false => [-x.back, long],
            };
            ks::tube(
                &on.plane,
                &TubeSpec {
                    centre: on.centre,
                    radius: on.radius,
                    size,
                    start,
                    sweep,
                    slit,
                    straight: x.straight,
                    from,
                    to,
                    k: k.kernel(),
                },
                &params.sheet(),
            )
        }
    };
    let made = made.map_err(kernel_failure)?;
    let names = own_names(id, made.part.walls.len());
    let mut sheet = sheet_of(made.part, names, id, made.solid);
    sheet.note = k.note();
    Ok(sheet)
}

/// The outline of an end of a transition in the coordinates of `onto`, and how
/// far above it the end lies.
fn end(
    doc: &Document,
    built: &Build,
    sketch: FeatureId,
    onto: Option<&Plane>,
) -> Result<(Plane, Loop, f64), Failure> {
    let profile = crate::extrude::profile(doc, built, sketch)?;
    let outline = match profile.regions.as_slice() {
        [Region { outer, holes }] if holes.is_empty() => outer.clone(),
        _ => return Err("err_sm_transition_outline".into()),
    };
    let own = profile.plane;
    let Some(onto) = onto else {
        return Ok((own, outline, 0.0));
    };
    if own.normal().cross(onto.normal()).length() > 1e-9 {
        return Err("err_sm_transition_parallel".into());
    }
    let height = (own.origin - onto.origin).dot(onto.normal());
    let turned = own.normal().dot(onto.normal()) < 0.0;
    let map = |p: DVec2| onto.project(own.point(p, 0.0));
    let kind = match outline.kind {
        LoopKind::Circle { center, radius } => LoopKind::Circle {
            center: map(center),
            radius,
        },
        LoopKind::Chain => LoopKind::Chain,
    };
    let seg = |s: &Seg| match s {
        Seg::Line => Ok(Seg::Line),
        Seg::Arc {
            center,
            radius,
            ccw,
        } => Ok(Seg::Arc {
            center: map(*center),
            radius: *radius,
            ccw: *ccw != turned,
        }),
        Seg::Spline { .. } => Err(Failure::from("err_sm_transition_outline")),
    };
    let laid = Loop {
        points: outline.points.iter().map(|p| map(*p)).collect(),
        kind,
        src: outline.src.clone(),
        segs: outline.segs.iter().map(seg).collect::<Result<_, _>>()?,
    };
    Ok((own, laid, height))
}

/// A Transition, the first sheet of its body.
pub(super) fn transition(
    doc: &Document,
    built: &Build,
    params: &SheetMetalParameters,
    id: FeatureId,
    x: &SmTransition,
) -> Result<Sheet, Failure> {
    let [Some(first), Some(second)] = x.ends else {
        return Err("err_sm_transition_no_sketch".into());
    };
    let (plane, low, _) = end(doc, built, first, None)?;
    let (_, high, height) = end(doc, built, second, Some(&plane))?;
    let radius = x.radius.unwrap_or(params.bend_radius);
    if radius < params.min_bend_radius - kangal_kernel::tol::LINEAR {
        return Err("err_sm_radius_below_min".into());
    }
    let mut note = None;
    let folded = match x.folds {
        None => None,
        Some(_) => {
            // The folds turn by different small angles; one factor serves all.
            let k = bend_k(params, None, radius, 0.25)?;
            note = k.note();
            Some((radius, k.kernel()))
        }
    };
    let steps = x.folds.map_or(SMOOTH, |n| [n as usize; 2]);
    let spec = TransitionSpec {
        ends: [low, high],
        height,
        steps,
        seam: x.seam,
        folded,
    };
    let made = ks::transition(&plane, &spec, &params.sheet()).map_err(kernel_failure)?;
    let names = own_names(id, 1);
    let mut sheet = sheet_of(made.part, names, id, made.solid);
    sheet.note = note;
    Ok(sheet)
}
