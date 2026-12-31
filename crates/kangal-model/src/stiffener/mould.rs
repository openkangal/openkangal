// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a rib of a moulded part has beside its thickness (docs/design/
//! stiffener.md §8): sides that lean, rounds where it stands on the part and
//! at its top.

use super::{chains, middle, OpenProfile};
use crate::body::{Body, Failure};
use crate::build::Build;
use crate::doc::{Document, FeatureId, HeldAt, RibMould, Stiffener, StiffenerMode};
use crate::dress_up;
use crate::naming::Role;
use glam::DVec3;
use kangal_kernel::brep::{EdgeId, FaceId};
use kangal_kernel::draft::{self as kd, DraftFace, DraftSpec};
use kangal_kernel::geom::Plane;
use kangal_kernel::solid_distance::SolidDistance;
use kangal_kernel::tol;
use std::f64::consts::FRAC_PI_4;

/// A face of the body this much towards the top is one the rib stands on
/// (cosine).
const FLOOR: f64 = 0.3;

impl RibMould {
    /// Are all values such as a rib can have?
    pub fn check(&self, mode: StiffenerMode) -> Result<(), Failure> {
        let size = |r: f64| r.is_finite() && r >= 0.0;
        if !size(self.lean) || self.lean >= FRAC_PI_4 {
            return Err("err_stiffener_lean".into());
        }
        if !size(self.foot) || !size(self.top) {
            return Err("err_stiffener_round".into());
        }
        if self.lean > 0.0 && mode == StiffenerMode::FromSide {
            return Err("err_stiffener_lean_side".into());
        }
        Ok(())
    }

    pub fn is_round(&self) -> bool {
        self.foot > tol::LINEAR || self.top > tol::LINEAR
    }
}

/// `tool`, a wall that goes down along `down` from `plane`, with the sides it
/// was swept with turned about their lines `held` below the plane, so that it
/// gets thinner towards the plane.
pub(super) fn leaning(
    tool: Body,
    plane: &Plane,
    down: DVec3,
    held: f64,
    lean: f64,
) -> Result<Body, Failure> {
    let sides = (0..tool.faces.len())
        .filter(|f| matches!(tool.faces[*f].role, Role::Side | Role::OtherSide))
        .collect();
    let neutral = Plane {
        origin: plane.origin + down * held,
        ..*plane
    };
    let spec = DraftSpec::new(sides, lean, neutral).with_pull(-down);
    let made = kd::draft(&tool.solid, &spec).map_err(|_| "err_stiffener_lean_fit")?;
    let faces = made.faces.iter().map(|f| match f {
        DraftFace::Input { face, .. } => tool.faces[*face],
        DraftFace::Parting => unreachable!("no parting plane was given"),
    });
    let faces = faces.collect();
    Ok(Body::new(made.solid, faces))
}

/// What a rib from the top is like, sides taken as they are at the middle.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Reading {
    /// From the top to the highest place it stands on.
    pub height: f64,
    pub top: f64,
    pub foot: f64,
    /// The part under that place.
    pub floor: f64,
    /// The largest ball in the part under the rib; `None`: the rib is so thick
    /// that the ball leaves the rounds.
    pub heap: Option<f64>,
}

/// The highest place below the middles of a rib: how far down, and how
/// thick the part is there.
pub(super) fn highest(skin: &SolidDistance, from: &[DVec3], down: DVec3) -> Option<(f64, f64)> {
    let mut best: Option<(f64, DVec3)> = None;
    for p in from {
        let Ok(Some((far, _))) = skin.first_crossing(*p, down) else {
            continue;
        };
        if best.is_none_or(|b| far < b.0) {
            best = Some((far, *p + down * far));
        }
    }
    let (far, at) = best?;
    let under = skin.first_crossing(at, down).ok().flatten();
    Some((far, under.map_or(0.0, |u| u.0)))
}

/// The diameter of the largest ball between the far side of a wall `s` thick
/// and the rounds `r` at the foot of a rib `t` thick, its sides taken
/// upright. It touches the far side and both rounds:
/// `rho = ((t/2 + r)^2 + (s + r)^2 - r^2) / (2 (s + 2 r))`.
pub fn heap(s: f64, t: f64, r: f64) -> Option<f64> {
    if s <= tol::LINEAR {
        return None;
    }
    let rho = ((0.5 * t + r).powi(2) + (s + r).powi(2) - r * r) / (2.0 * (s + 2.0 * r));
    (rho <= s + r).then_some(2.0 * rho)
}

/// The numbers of a rib from the top, to be read while its values are typed.
pub fn reading(doc: &Document, built: &Build, data: &Stiffener, body: &Body) -> Option<Reading> {
    if data.mode != StiffenerMode::FromTop {
        return None;
    }
    let profile = OpenProfile::of(doc, built, data).ok()?;
    let plane = profile.plane;
    let (curves, ids) = profile.lines().ok()?;
    let chains = chains(&curves, &ids).ok()?;
    let (first, second) = data.sides();
    let from = middle(&plane, &chains, 0.5 * (first - second));
    let skin = SolidDistance::new(&body.solid).ok()?;
    let down = super::down(&plane, body, data);
    let (height, floor) = highest(&skin, &from, down)?;
    let grows = 2.0 * height * data.mould.lean.tan();
    let whole = first + second;
    let (top, foot) = match data.mould.held {
        HeldAt::Top => (whole, whole + grows),
        HeldAt::Foot => (whole - grows, whole),
    };
    Some(Reading {
        height,
        top,
        foot,
        floor,
        heap: heap(floor, foot, data.mould.foot),
    })
}

/// `body` with the rib of `feature` on it, its edges rounded.
pub fn rounded(
    doc: &Document,
    built: &Build,
    data: &Stiffener,
    feature: FeatureId,
    body: Body,
) -> Result<Body, Failure> {
    let mould = &data.mould;
    let own = |body: &Body, f: FaceId| {
        let more = body.merged.iter().filter(|(g, _)| *g == f).map(|m| m.1);
        std::iter::once(body.faces[f])
            .chain(more)
            .find(|n| n.feature == feature)
            .map(|n| n.role)
    };
    let is_top = |r: Role| match data.mode {
        StiffenerMode::FromTop => r == Role::StartCap,
        StiffenerMode::FromSide => r == Role::Side,
    };
    let is_side = |r: Role| match data.mode {
        StiffenerMode::FromTop => matches!(r, Role::Side | Role::OtherSide | Role::EndCap),
        StiffenerMode::FromSide => matches!(r, Role::StartCap | Role::EndCap),
    };
    let up = crate::build::profile_plane(doc, built, data.sketch)
        .map(|plane| -super::down(&plane, &body, data))
        .map_err(|_| "err_upstream")?;
    let chosen = |body: &Body, wanted: &dyn Fn(EdgeId, [FaceId; 2]) -> bool| {
        let pair = |e: &EdgeId| <[FaceId; 2]>::try_from(body.solid.edge_faces(*e)).ok();
        (0..body.solid.edges.len())
            .filter(|e| !body.solid.edges[*e].seam)
            .filter(|e| pair(e).is_some_and(|p| wanted(*e, p)))
            .collect::<Vec<EdgeId>>()
    };
    let mut out = body;
    if mould.foot > tol::LINEAR {
        // Of the plane walls: everywhere the sides meet the part.
        let everywhere = mould.around || data.mode == StiffenerMode::FromSide;
        let edges = chosen(&out, &|e, [f, g]| {
            let stands = |side: FaceId, on: FaceId| {
                own(&out, side).is_some_and(is_side)
                    && own(&out, on).is_none()
                    && (everywhere || dress_up::normal_at(&out.solid, e, on).dot(up) > FLOOR)
            };
            // A rib running into another one of the same sketch.
            let meet = everywhere && [f, g].iter().all(|x| own(&out, *x).is_some_and(is_side));
            (stands(f, g) || stands(g, f) || meet) && dress_up::is_hollow(&out.solid, e)
        });
        if edges.is_empty() {
            return Err("err_stiffener_no_foot".into());
        }
        out = dress_up::round_edges(doc, &out, &edges, mould.foot, feature, 0)?;
    }
    if mould.top > tol::LINEAR {
        let edges = chosen(&out, &|_, [f, g]| {
            let (a, b) = (own(&out, f), own(&out, g));
            let at_top =
                |a: Option<Role>, b: Option<Role>| a.is_some_and(is_top) && b.is_some_and(is_side);
            at_top(a, b) || at_top(b, a)
        });
        if edges.is_empty() {
            return Err("err_stiffener_no_top".into());
        }
        out = dress_up::round_edges(doc, &out, &edges, mould.top, feature, 1)?;
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `rho` by hand: 2.403333 on a floor of 2 under a rib of 1.2 with rounds
    /// of 0.5.
    #[test]
    fn a_thick_rib_heaps_material_under_it() {
        let share = |s: f64, t: f64, r: f64| 100.0 * heap(s, t, r).unwrap() / s;
        assert!((heap(2.0, 1.2, 0.5).unwrap() - 2.403333).abs() < 1e-6);
        for (s, t, r, want) in [
            (2.0, 1.2, 0.25, 114.5),
            (2.0, 2.0, 0.5, 137.5),
            (3.0, 1.5, 0.5, 113.0),
        ] {
            assert!((share(s, t, r) - want).abs() < 0.06, "{s} {t} {r}");
        }
        assert_eq!(heap(1.0, 20.0, 0.5), None);
    }
}
