// SPDX-License-Identifier: AGPL-3.0-or-later
//! Match Surface with all its sides solved together
//! (docs/design/match-and-fill.md): an order per side, edges inside or across a
//! trimmed face as targets, a depth and a tension, both surfaces half the way.

use crate::body::{Body, Detail, Failure};
use crate::build::Build;
use crate::doc::{FeatureId, Reference};
use crate::freeform::{
    boundary, face_surface, shape_failure, side_curve, target_boundary, FfOrder, Made,
    MatchSurface, Reading, ANGLE_TOLERANCE,
};
use crate::freeform_match::worse;
use crate::naming::{FaceName, Role, SubRef};
use crate::sketch::ElementId;
use crate::wireframe::BodyOf;
use glam::{DVec2, DVec3};
use kangal_kernel::brep::Solid;
use kangal_kernel::bspline::{
    half_way, match_sides, BoundaryRim, BsplineCurve, BsplineSurface, Continuity, Deviation,
    FaceRim, Give, MatchedSides, Side, SideGoal,
};
use kangal_kernel::surface::Surface;
use kangal_kernel::used_part::{used_part, UsedPartError};
use serde::{Deserialize, Serialize};
use std::sync::Arc;

/// A further side of a Match Surface.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct MatchSide {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub edge: Option<Reference>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target: Option<Reference>,
    /// `None`: the order of the first side.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub order: Option<FfOrder>,
}

/// How near the used part of a trimmed face is followed, mm.
const PART: f64 = kangal_kernel::sew::MERGE_DISTANCE;

/// What a side is to meet.
pub(crate) enum Aim {
    /// The side of a surface, or the stretch between two places of it.
    Border(BsplineSurface, Side, Option<[DVec3; 2]>),
    /// A face along the curve of one of its edges.
    Along(Arc<Surface>, BsplineCurve),
    /// A face where the side's own border falls on it.
    Onto(Arc<Surface>),
}

/// The body `r` is a part of and which part.
fn part_of(body_of: BodyOf, r: &Reference) -> Result<(Arc<Body>, SubRef), Failure> {
    let Reference::Sub(name) = r else {
        return Err("err_ff_pick_edge".into());
    };
    let owner = *r.features().last().ok_or("err_ref_missing")?;
    let body = body_of(owner).ok_or("err_upstream")?;
    let sub = body.resolve(name)?;
    Ok((body, sub))
}

/// The faces of `solid` edge `e` bounds.
fn faces_at(solid: &Solid, e: usize) -> impl Iterator<Item = usize> + '_ {
    let uses = move |f: &usize| solid.faces[*f].loops.iter().flatten().any(|c| c.edge == e);
    (0..solid.faces.len()).filter(uses)
}

pub(crate) fn aim(built: &Build, body_of: BodyOf, r: &Reference) -> Result<Aim, Failure> {
    let (body, sub) = part_of(body_of, r)?;
    let e = match sub {
        SubRef::Face(f) => return Ok(Aim::Onto(Arc::new(body.solid.faces[f].surface.clone()))),
        SubRef::Edge(e) => e,
        _ => return Err("err_ff_pick_edge".into()),
    };
    if let Ok((s, side, on)) = target_boundary(built, body_of, r) {
        return Ok(Aim::Border(s, side, on));
    }
    let f = faces_at(&body.solid, e).next().ok_or("err_ff_not_iso")?;
    let edge = &body.solid.edges[e];
    let piece = (edge.curve.clone(), [edge.t0, edge.t1]);
    let curve = kangal_kernel::gsd_surface::to_bspline(&piece)
        .map_err(|_| Failure::from("err_ff_degenerate"))?;
    let face = Arc::new(body.solid.faces[f].surface.clone());
    Ok(Aim::Along(face, curve))
}

/// The surface edge `r` is a whole side of: that of an untrimmed face, or one
/// fitted over the used part of a trimmed face, with how far it lies from it.
pub(crate) fn own_side(
    built: &Build,
    body_of: BodyOf,
    r: &Reference,
) -> Result<(BsplineSurface, Side, Option<f64>), Failure> {
    let refused = match boundary(built, body_of, r) {
        Ok((s, side)) => return Ok((s, side, None)),
        Err(why) => why,
    };
    let (body, SubRef::Edge(e)) = part_of(body_of, r)? else {
        return Err(refused);
    };
    for f in faces_at(&body.solid, e) {
        // A face with sides of its own surface keeps what was said of it.
        let whole = face_surface(&body.solid, f)
            .is_ok_and(|s| crate::freeform::untrimmed(&body.solid, f, &s));
        if whole {
            continue;
        }
        let part = used_part(&body.solid, f, PART).map_err(part_failure)?;
        let all = [Side::VMin, Side::UMax, Side::VMax, Side::UMin];
        let at = part.sides.iter().position(|s| s.as_slice() == [e]);
        // An edge that is only a piece of a side of the outline.
        let side = all[at.ok_or("err_ff_part_of_side")?];
        return Ok((part.surface, side, Some(part.deviation)));
    }
    Err(refused)
}

pub(crate) fn part_failure(e: UsedPartError) -> Failure {
    Failure {
        key: match e {
            UsedPartError::NotFitted { .. } => "err_ff_failed",
            _ => "err_ff_used_part",
        },
        detail: Some(Detail::raw(e.to_string())),
    }
}

/// A side with what it meets and how.
struct Asked {
    side: Side,
    aim: Aim,
    order: usize,
    border: BsplineCurve,
}

/// Is `def` more than a plain match of one side or two by one order?
pub(crate) fn wants_sides(def: &MatchSurface) -> bool {
    !def.more.is_empty()
        || def.order2.is_some_and(|o| o != def.order)
        || def.depth.is_some()
        || def.tension != 1.0
        || def.both
}

/// The middle of the side of `s`, from which the surface goes the way returned.
fn into(s: &BsplineSurface, side: Side) -> DVec3 {
    let [[a, b], [c, d]] = s.domain();
    let (u, v) = (0.5 * (a + b), 0.5 * (c + d));
    match side {
        Side::UMin => s.d1(DVec2::new(a, v))[0],
        Side::UMax => -s.d1(DVec2::new(b, v))[0],
        Side::VMin => s.d1(DVec2::new(u, c))[1],
        Side::VMax => -s.d1(DVec2::new(u, d))[1],
    }
}

/// `sides`: every edge with its target, the first one's first.
pub(crate) fn match_all(
    built: &Build,
    def: &MatchSurface,
    feature: FeatureId,
    body_of: BodyOf,
) -> Result<Made, Failure> {
    let first = MatchSide {
        edge: def.edge.clone(),
        target: def.target.clone(),
        order: None,
    };
    let second = MatchSide {
        edge: def.edge2.clone(),
        target: def.target2.clone(),
        order: def.order2,
    };
    let mut own: Option<(BsplineSurface, Option<f64>)> = None;
    let mut asked: Vec<Asked> = Vec::new();
    for (k, x) in [&first, &second].into_iter().chain(&def.more).enumerate() {
        let (edge, target) = match (&x.edge, &x.target) {
            (Some(e), Some(t)) => (e, t),
            (None, None) if k > 0 => continue,
            (None, None) => return Err("err_ff_missing".into()),
            _ => return Err("err_ff_match_half".into()),
        };
        let (s, side, off) = own_side(built, body_of, edge)?;
        let repeated = asked.iter().any(|a| a.side == side);
        if repeated || own.as_ref().is_some_and(|o| o.0 != s) {
            return Err("err_ff_match_second".into());
        }
        let border = side_curve(&s, side).ok_or("err_ff_failed")?;
        let mut aim = aim(built, body_of, target)?;
        if def.project_ends {
            if let Aim::Border(_, _, on) = &mut aim {
                *on = Some([border.start(), border.end()]);
            }
        }
        let order = x.order.unwrap_or(def.order).order();
        if order > 2 {
            return Err("err_ff_match_rate".into());
        }
        asked.push(Asked {
            side,
            aim,
            order,
            border,
        });
        own.get_or_insert((s, off));
    }
    let (s, part) = own.ok_or("err_ff_missing")?;
    if !(def.tension.is_finite() && (0.3..=3.0).contains(&def.tension)) {
        return Err("err_ff_match_tension".into());
    }
    let give = Give {
        depth: def.depth.map(|d| d.max(1) as usize),
        keep_opposite: def.keep_opposite,
    };
    let (made, left) = if def.both {
        let [one] = asked.as_slice() else {
            return Err("err_ff_match_both".into());
        };
        let Aim::Border(other, side, None) = &one.aim else {
            return Err("err_ff_match_both".into());
        };
        let [a, b] =
            half_way((&s, one.side), (other, *side), one.order, give).map_err(shape_failure)?;
        let left = [&a, &b].map(|m| seen(m, 0, one.order));
        (vec![a.surface, b.surface], left.to_vec())
    } else {
        let made = met(&s, &asked, def.tension, give)?;
        let left = (0..asked.len()).map(|k| seen(&made, k, asked[k].order));
        let left = left.collect();
        (vec![made.surface], left)
    };
    let continuity = left.iter().copied().reduce(worse);
    let reading = Reading {
        continuity,
        order: Some(def.order),
        ..Reading::default()
    };
    // Where sides ask for different planes at their corner, say so.
    let torn = (left.iter().enumerate()).find(|(k, c)| {
        let at = c.angle.at;
        !def.both
            && asked[*k].order > 0
            && c.angle.value > ANGLE_TOLERANCE
            && (at < 0.05 || at > 0.95)
    });
    let told = |key, text: String| Failure {
        key,
        detail: Some(Detail::raw(text)),
    };
    let note = match (torn, part) {
        (Some((k, c)), _) => {
            let (deg, at) = (c.angle.value.to_degrees(), 100.0 * c.angle.at);
            let text = format!("side {}: {deg:.3} deg at {at:.0} %", k + 1);
            Some(told("warn_ff_match_corner", text))
        }
        (None, Some(off)) => Some(told("warn_ff_match_part", format!("{off:.4} mm"))),
        _ => None,
    };
    Ok(Made {
        body: sheets(feature, made)?,
        note,
        reading,
    })
}

/// The reading of side `k`, without what was not asked for.
fn seen(made: &MatchedSides, k: usize, order: usize) -> Continuity {
    let mut c = made.left[k];
    if order < 2 {
        c.curvature = Deviation::default();
    }
    if order < 1 {
        c.angle = Deviation::default();
    }
    c
}

fn met(
    s: &BsplineSurface,
    asked: &[Asked],
    tension: f64,
    give: Give,
) -> Result<MatchedSides, Failure> {
    // The rims borrow the curves, the goals the rims.
    let share = |c: &BsplineCurve, back: bool, t: f64| {
        let [a, b] = c.domain();
        c.eval(a + (b - a) * if back { 1.0 - t } else { t })
    };
    let curves: Vec<Box<dyn Fn(f64) -> DVec3 + '_>> = (asked.iter())
        .map(|a| -> Box<dyn Fn(f64) -> DVec3 + '_> {
            let own = &a.border;
            match &a.aim {
                Aim::Along(_, c) => {
                    let (p, q) = (own.start(), own.end());
                    let back = p.distance(c.end()) + q.distance(c.start())
                        < p.distance(c.start()) + q.distance(c.end());
                    Box::new(move |t| share(c, back, t))
                }
                _ => Box::new(move |t| share(own, false, t)),
            }
        })
        .collect();
    type Meets<'a> = Box<dyn Fn(f64) -> Option<[DVec3; 3]> + 'a>;
    let mut rims: Vec<(Meets, Vec<f64>, usize)> = Vec::with_capacity(asked.len());
    for (a, curve) in asked.iter().zip(&curves) {
        rims.push(match &a.aim {
            Aim::Border(target, side, on) => {
                let ends = [a.border.start(), a.border.end()];
                let rim = BoundaryRim::new(target, *side, *on, ends).map_err(shape_failure)?;
                let (breaks, degree) = (rim.breaks(), rim.degree());
                (Box::new(move |t| rim.at(t)), breaks, degree)
            }
            Aim::Along(face, _) | Aim::Onto(face) => {
                let rim = FaceRim::new(face, curve.as_ref(), into(s, a.side));
                let rim = rim.ok_or("err_ff_no_normal")?;
                (Box::new(move |t| rim.at(t)), Vec::new(), 3)
            }
        });
    }
    let goals: Vec<SideGoal> = (asked.iter().zip(&rims))
        .map(|(a, (rim, breaks, degree))| SideGoal {
            side: a.side,
            order: a.order,
            tension,
            rim: rim.as_ref(),
            breaks: breaks.clone(),
            degree: *degree,
        })
        .collect();
    match_sides(s, &goals, give).map_err(shape_failure)
}

/// One sheet of the surfaces, joined where they meet; their faces are `Side` 1
/// and 2.
fn sheets(feature: FeatureId, all: Vec<BsplineSurface>) -> Result<Body, Failure> {
    use kangal_kernel::sew::{join, JoinOptions};
    let failed = |why: String| Failure {
        key: "err_ff_failed",
        detail: Some(Detail::raw(why)),
    };
    let parts = (all.into_iter())
        .map(|s| kangal_kernel::gsd_surface::grid_sheet(&[vec![s]], false, false))
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| failed(e.to_string()))?;
    let solid = match parts.as_slice() {
        [one] => one.clone(),
        many => {
            let refs: Vec<&Solid> = many.iter().collect();
            let made = join(&refs, &JoinOptions::default());
            made.map_err(|e| failed(e.to_string()))?.body
        }
    };
    let names = (0..solid.faces.len())
        .map(|i| FaceName::new(feature, Role::Side, ElementId(i as u32 + 1), 0))
        .collect();
    Ok(Body::new(solid, names))
}
