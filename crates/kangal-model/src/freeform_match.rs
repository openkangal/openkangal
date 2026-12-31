// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a Match Surface makes (docs/design/freeform-core.md): one boundary of
//! a surface, or two, changed to meet those of others.
//!
//! Two opposite boundaries do not disturb each other: each match leaves the
//! rows of points of the other. Two that share a corner both move the points
//! there; they are matched in turn a few times, which settles where the two
//! targets fit each other at the corner. The reading is the worse of the two,
//! so where they do not fit it says so.

use crate::body::Failure;
use crate::build::Build;
use crate::doc::{FeatureId, Reference};
use crate::freeform::{
    boundary, shape_failure, sheet, side_curve, surface_continuity, target_boundary, Made,
    MatchSurface, Reading,
};
use crate::freeform_match_sides::{match_all, wants_sides};
use crate::wireframe::BodyOf;
use glam::DVec3;
use kangal_kernel::bspline::{match_surface_edge_on, BsplineSurface, Continuity, Deviation, Side};

/// How often two boundaries with a common corner are matched in turn.
const TURNS: usize = 4;

/// A boundary of the surface and what it is to meet.
struct Pair {
    side: Side,
    target: BsplineSurface,
    target_side: Side,
    /// The ends of the stretch of the target's side that is met.
    on: Option<[DVec3; 2]>,
}

impl Pair {
    fn new(
        built: &Build,
        body_of: BodyOf,
        surface: &BsplineSurface,
        side: Side,
        target: &Reference,
        project_ends: bool,
    ) -> Result<Pair, Failure> {
        let (target, target_side, stretch) = target_boundary(built, body_of, target)?;
        // Project ends: the edge's own corners, projected onto the target's
        // side, bound the stretch met; else a partial target edge does.
        let on = if project_ends {
            let c = side_curve(surface, side).ok_or("err_ff_failed")?;
            Some([c.start(), c.end()])
        } else {
            stretch
        };
        Ok(Pair {
            side,
            target,
            target_side,
            on,
        })
    }

    fn matched(
        &self,
        s: &BsplineSurface,
        order: usize,
        keep_opposite: bool,
    ) -> Result<BsplineSurface, Failure> {
        match_surface_edge_on(
            s,
            self.side,
            &self.target,
            self.target_side,
            self.on,
            order,
            keep_opposite,
        )
        .map_err(shape_failure)
    }

    /// A match on a stretch is read along the changed edge: the target's
    /// side runs on past it.
    fn read(&self, s: &BsplineSurface) -> Result<Continuity, Failure> {
        match self.on {
            None => surface_continuity(s, &self.target, self.target_side),
            Some(_) => surface_continuity(&self.target, s, self.side),
        }
    }
}

fn opposite(a: Side, b: Side) -> bool {
    matches!(
        (a, b),
        (Side::UMin, Side::UMax)
            | (Side::UMax, Side::UMin)
            | (Side::VMin, Side::VMax)
            | (Side::VMax, Side::VMin)
    )
}

/// The worse of two readings, each value for itself.
pub(crate) fn worse(a: Continuity, b: Continuity) -> Continuity {
    let pick = |x: Deviation, y: Deviation| if y.value > x.value { y } else { x };
    Continuity {
        gap: pick(a.gap, b.gap),
        angle: pick(a.angle, b.angle),
        curvature: pick(a.curvature, b.curvature),
        rate: match (a.rate, b.rate) {
            (Some(a), Some(b)) => Some(pick(a, b)),
            (a, b) => a.or(b),
        },
    }
}

pub fn match_surface(
    built: &Build,
    def: &MatchSurface,
    feature: FeatureId,
    body_of: BodyOf,
) -> Result<Made, Failure> {
    let edges = [&def.edge, &def.edge2].into_iter().flatten();
    let targets = [&def.target, &def.target2].into_iter().flatten();
    // Whole sides of whole surfaces, by one order: matched one after the other.
    let plain = !wants_sides(def)
        && edges.clone().all(|r| boundary(built, body_of, r).is_ok())
        && targets
            .clone()
            .all(|r| target_boundary(built, body_of, r).is_ok());
    if !plain {
        return match_all(built, def, feature, body_of);
    }
    let (s, side) = boundary(built, body_of, def.edge.as_ref().ok_or("err_ff_missing")?)?;
    let target = def.target.as_ref().ok_or("err_ff_missing")?;
    let mut pairs = vec![Pair::new(
        built,
        body_of,
        &s,
        side,
        target,
        def.project_ends,
    )?];
    match (&def.edge2, &def.target2) {
        (None, None) => {}
        (Some(edge), Some(target)) => {
            let (other, side2) = boundary(built, body_of, edge)?;
            if other != s || side2 == side {
                return Err("err_ff_match_second".into());
            }
            let pair = Pair::new(built, body_of, &s, side2, target, def.project_ends)?;
            pairs.push(pair);
        }
        _ => return Err("err_ff_match_half".into()),
    }
    let order = def.order.order();
    let result = match pairs.as_slice() {
        [a, b] if opposite(a.side, b.side) => {
            b.matched(&a.matched(&s, order, true)?, order, true)?
        }
        [a, b] => {
            let mut now = s;
            for _ in 0..TURNS {
                now = a.matched(&now, order, def.keep_opposite)?;
                now = b.matched(&now, order, def.keep_opposite)?;
            }
            now
        }
        _ => pairs[0].matched(&s, order, def.keep_opposite)?,
    };
    // The match is kept when it cannot be read; the note says why.
    let read = pairs
        .iter()
        .map(|p| p.read(&result))
        .reduce(|a, b| Ok(worse(a?, b?)))
        .unwrap_or_else(|| Err("err_ff_missing".into()));
    let (continuity, note) = match read {
        Ok(c) => (Some(c), None),
        // The match is made: an unreadable junction is a warning.
        Err(why) if why.key == "err_ff_no_normal" => (
            None,
            Some(Failure {
                key: "warn_ff_no_normal",
                detail: why.detail,
            }),
        ),
        Err(why) => (None, Some(why)),
    };
    Ok(Made {
        body: sheet(feature, result)?,
        note,
        reading: Reading {
            continuity,
            order: Some(def.order),
            ..Reading::default()
        },
    })
}
