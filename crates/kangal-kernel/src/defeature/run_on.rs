// SPDX-License-Identifier: AGPL-3.0-or-later
//! A replacing sheet that ends short of the faces it is to replace, run on
//! past its border (docs/design/remove-face.md, "A surface that is too small").
//!
//! How far follows from the largest distance, along the sheet, of the outline
//! of the faces from it. One face goes on by its own surface: a plane or a
//! round one is the same everywhere, a free-form one continues the
//! polynomials of its last spans, a short way only. Several faces, and a
//! free-form one that is to go farther, are extrapolated along their border.

use super::{replace_faces, DefeatureError, Healed, HealedFace};
use crate::body::surface_patch;
use crate::brep::{FaceId, Solid};
use crate::bspline::{BsplineSurface, FitTarget, KnotSpace};
use crate::gsd_ops::{
    extrapolate_sheet, face_box, gap_to, support_normal, Bending, Continuity, ExtOrigin,
    ExtrapolateSpec, Extremities, Limit, FIT,
};
use crate::surface::Surface;
use glam::{DVec2, DVec3};
use std::f64::consts::FRAC_PI_2;
use std::sync::Arc;

/// Places along an edge of the outline.
const PLACES: usize = 8;
/// A free-form face goes on by at most this share of its last span.
const SPAN: f64 = 0.3;

/// [`replace_faces`], with the sheet run on where it does not cover the faces;
/// and how far (mm, 0 when it does).
pub fn replace_faces_run_on(
    solid: &Solid,
    faces: &[FaceId],
    sheet: &Solid,
    reverse: bool,
) -> Result<(Healed, f64), DefeatureError> {
    let first = match replace_faces(solid, faces, sheet, reverse) {
        Err(e @ DefeatureError::NotCovered { .. }) => e,
        made => return made.map(|h| (h, 0.0)),
    };
    let Some(short) = short(solid, faces, sheet) else {
        return Err(first);
    };
    // The neighbours may lean outwards and need more than the outline does.
    let by = 1.2 * short + 1.0;
    for by in [by, 3.0 * by] {
        let Some((longer, from)) = longer(sheet, by) else {
            continue;
        };
        let Ok(mut made) = replace_faces(solid, faces, &longer, reverse) else {
            continue;
        };
        for o in &mut made.faces {
            if let HealedFace::Replacing { face } = o {
                *face = from.get(*face).copied().unwrap_or(0);
            }
        }
        return Ok((made, by));
    }
    Err(first)
}

/// How far, along the sheet, the outline of `faces` runs outside of it.
fn short(solid: &Solid, faces: &[FaceId], sheet: &Solid) -> Option<f64> {
    let edges = faces
        .iter()
        .flat_map(|&f| solid.faces[f].loops.iter().flatten());
    let mut most: f64 = 0.0;
    for ce in edges {
        let e = &solid.edges[ce.edge];
        for k in 0..PLACES {
            let p = e.eval(e.t0 + (e.t1 - e.t0) * k as f64 / PLACES as f64);
            let (n, ..) = support_normal(sheet, p)?;
            // To the sheet itself, less the part square to it.
            let gap = gap_to(sheet, p);
            let height = (p - near(sheet, p)?).dot(n);
            most = most.max((gap * gap - height * height).max(0.0).sqrt());
        }
    }
    most.is_finite().then_some(most)
}

/// The foot of `p` on the nearest of the sheet's surfaces, carried on.
fn near(sheet: &Solid, p: DVec3) -> Option<DVec3> {
    (sheet.faces.iter())
        .map(|f| f.surface.closest(p).1)
        .filter(|q| q.is_finite())
        .min_by(|a, b| a.distance(p).total_cmp(&b.distance(p)))
}

/// The sheet run on by `by` all round, and the face of it each face goes on
/// from.
fn longer(sheet: &Solid, by: f64) -> Option<(Solid, Vec<FaceId>)> {
    if let [face] = &sheet.faces[..] {
        if face.loops.len() == 1 {
            if let Some(mut one) = patch(sheet, by) {
                if face.reversed {
                    one.invert_faces();
                }
                return Some((one, vec![0]));
            }
        }
    }
    let border = sheet.free_edges();
    let ways = [
        (Continuity::Curvature, Bending::Own),
        (Continuity::Curvature, Bending::Fading),
        (Continuity::Tangent, Bending::Even),
    ];
    let made = ways.into_iter().find_map(|(continuity, bending)| {
        let spec = ExtrapolateSpec {
            limit: Limit::Length(by),
            continuity,
            bending,
            extremities: Extremities::Tangent,
            assemble: true,
        };
        extrapolate_sheet(sheet, &border, &spec).ok()
    })?;
    let from = made.origins.iter().map(|o| match *o {
        ExtOrigin::Input(f) => f,
        ExtOrigin::Extension(k) => sheet.edge_faces(border[k])[0],
    });
    let from = from.collect();
    Some((made.body, from))
}

/// The surface of the sheet's one face as a patch `by` wider all round.
fn patch(sheet: &Solid, by: f64) -> Option<Solid> {
    let surface = &sheet.faces[0].surface;
    let box_ = face_box(sheet, 0)?;
    // By how much a parameter has to grow at the least speed on the box.
    let more = |b: [[f64; 2]; 2], dir: usize| {
        let mut least = f64::INFINITY;
        for i in 0..=4 {
            for j in 0..=4 {
                let at = |r: [f64; 2], k: i32| r[0] + (r[1] - r[0]) * f64::from(k) / 4.0;
                let d = surface.d1(DVec2::new(at(b[0], i), at(b[1], j)))[dir];
                least = least.min(d.length());
            }
        }
        (least > 1e-9).then_some(by / least)
    };
    if let Surface::Bspline(b) = surface {
        // All of it, trimmed or not, and its last spans carried on.
        let whole = b.domain();
        let mut spaces = Vec::new();
        for (dir, count) in b.count().into_iter().enumerate() {
            let space =
                KnotSpace::of_knots(b.degree()[dir], b.knots(dir), count, b.periodic()[dir]);
            if b.periodic()[dir] {
                spaces.push(space);
                continue;
            }
            let grown = more(whole, dir)?;
            let breaks = b.breaks(dir);
            let n = breaks.len();
            let last = (breaks[1] - breaks[0]).min(breaks[n - 1] - breaks[n - 2]);
            if grown > b.extension(dir).min(SPAN * last) {
                return None;
            }
            spaces.push(space.extended(grown, grown));
        }
        let [su, sv]: [KnotSpace; 2] = spaces.try_into().ok()?;
        let (u, v) = (su.domain(), sv.domain());
        let point = |uv: DVec2| b.eval(uv);
        let target = FitTarget {
            point: &point,
            weight: None,
        };
        let made = BsplineSurface::approximate(&target, su, sv, FIT).ok()?;
        return surface_patch(&Surface::Bspline(Arc::new(made.surface)), u, v).ok();
    }
    let domain = surface.domain();
    let grown = |dir: usize, period: Option<f64>| -> Option<[f64; 2]> {
        let [a, z] = box_[dir];
        let d = more(box_, dir)?;
        Some(match period {
            Some(w) if z - a + 2.0 * d >= w => [a, a + w],
            _ => [a - d, z + d],
        })
    };
    let u = grown(0, domain.u_period)?;
    let mut v = grown(1, domain.v_period)?;
    match surface {
        Surface::Plane(_) | Surface::Cylinder(_) | Surface::Torus(_) => {}
        Surface::Sphere(_) => v = [v[0].max(-FRAC_PI_2), v[1].min(FRAC_PI_2)],
        // Past its apex a cone would turn inside out.
        Surface::Cone(c) => {
            let apex = -c.radius / c.half_angle.tan();
            if (v[0] - apex) * (v[1] - apex) <= 0.0 {
                return None;
            }
        }
        _ => return None,
    }
    surface_patch(surface, u, v).ok()
}
