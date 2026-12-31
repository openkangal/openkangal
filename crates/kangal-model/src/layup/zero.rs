// SPDX-License-Identifier: AGPL-3.0-or-later
//! The direction of 0 degrees of a layup: one direction, along curves, round an
//! axis or away from it, and turned by a table.

use super::{Layup, ZeroBy};
use crate::body::Failure;
use crate::build::Build;
use crate::doc::{Document, FeatureId, Reference};
use crate::surface_sweep::BodyOf;
use glam::DVec3;
use kangal_kernel::wireframe::Piece;
use kangal_layup::rosette::{Rosette, Turns};

/// `curves`: those a reference stands for.
pub(super) fn rosette(
    (doc, built, body_of): (&Document, &Build, BodyOf),
    def: &Layup,
    feature: FeatureId,
    curves: impl Fn(&Reference) -> Result<Vec<Piece>, Failure>,
) -> Result<Rosette, Failure> {
    let r = def.direction.as_ref().ok_or("err_layup_no_direction")?;
    let base = match def.zero {
        ZeroBy::Direction if def.follow => Rosette::Along(curves(r)?),
        ZeroBy::Direction => {
            let along = crate::gsd_surface::direction(doc, built, body_of, feature, r)?;
            Rosette::Direction(along)
        }
        ZeroBy::Round | ZeroBy::Radial => {
            let body = match r {
                Reference::Sub(_) => r.features().last().and_then(|&f| body_of(f)),
                _ => None,
            };
            let me = doc.feature(feature).map(|f| f.id);
            let found = crate::transformation::resolve(doc, built, body.as_deref(), me, r)?;
            let axis = found
                .axis()
                .and_then(|(p, d)| Some((p, d.try_normalize()?)));
            match (def.zero, axis, found.point()) {
                (ZeroBy::Round, Some((through, axis)), _) => Rosette::Round { through, axis },
                (_, Some((from, axis)), _) => Rosette::Radial {
                    from,
                    axis: Some(axis),
                },
                (ZeroBy::Radial, None, Some(from)) => Rosette::Radial { from, axis: None },
                _ => return Err("err_layup_axis".into()),
            }
        }
    };
    if def.turns.is_empty() {
        return Ok(base);
    }
    let sound = |t: &super::TurnRow| t.angle.is_finite() && t.at.iter().all(|v| v.is_finite());
    if !def.turns.iter().all(sound) {
        return Err("err_layup_turns".into());
    }
    let rows = def.turns.iter();
    Ok(Rosette::Turned {
        base: Box::new(base),
        table: Turns(rows.map(|t| (DVec3::from(t.at), t.angle)).collect()),
    })
}
