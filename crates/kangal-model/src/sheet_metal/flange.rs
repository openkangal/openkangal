// SPDX-License-Identifier: AGPL-3.0-or-later
//! Flange, Hem and Tear Drop in the core
//! (docs/design/sheetmetal-flanges.md): their replay on the sheet.

use super::{flange_k, kernel_failure, on_edges, until, Sheet, SmHemForm};
use crate::body::Failure;
use crate::build::Build;
use crate::doc::{
    Document, FeatureId, SheetMetalParameters, SmFlange, SmFlangeShape, SmHeightType,
};
use kangal_kernel::sheet::{self as ks, BendSide, WallOnEdgeSpec};

/// The turn of a flange, hem or tear drop, and how its length is measured.
pub(super) fn flange_turn(x: &SmFlange, radius: f64) -> Result<(f64, SmHeightType), Failure> {
    Ok(match x.shape {
        SmFlangeShape::Flange => {
            let angle = x
                .angle
                .filter(|a| *a > 0.0 && *a < std::f64::consts::PI)
                .ok_or("err_sm_angle")?;
            (std::f64::consts::PI - angle, x.length_type)
        }
        SmFlangeShape::Hem => match x.hem {
            SmHemForm::Rolled => (x.roll(), SmHeightType::Straight),
            _ => (std::f64::consts::PI, SmHeightType::Straight),
        },
        SmFlangeShape::TearDrop => (
            ks::tear_drop_turn(radius, x.length).map_err(kernel_failure)?,
            SmHeightType::Straight,
        ),
    })
}

/// A Flange, Hem or Tear Drop on each of its edges: the wall it stands on
/// keeps its length.
pub(super) fn flange(
    doc: &Document,
    built: &Build,
    params: &SheetMetalParameters,
    before: &Sheet,
    id: FeatureId,
    x: &SmFlange,
) -> Result<Sheet, Failure> {
    if x.edges.is_empty() {
        return Err("err_sm_wall_on_edge_no_edges".into());
    }
    let hem = x.shape == SmFlangeShape::Hem && x.hem != SmHemForm::Radius;
    if let (Some(r), false) = (x.radius, hem) {
        if r < params.min_bend_radius - kangal_kernel::tol::LINEAR {
            return Err("err_sm_radius_below_min".into());
        }
    }
    if hem && x.hem != SmHemForm::Closed && !x.gap.is_some_and(|g| g.is_finite() && g > 1e-6) {
        return Err("err_sm_hem_gap".into());
    }
    let radius = x.bend_radius(params);
    let (turn, length_type) = flange_turn(x, radius)?;
    if hem && x.hem == SmHemForm::Rolled {
        let turns = turn > std::f64::consts::PI && turn < 2.0 * std::f64::consts::PI;
        if !turns || !ks::roll_clears(radius, params.thickness, turn, x.length) {
            return Err("err_sm_hem_roll".into());
        }
    }
    let up_to = match (&x.up_to, x.shape) {
        (Some(u), SmFlangeShape::Flange) => Some(until(doc, built, before, id, u)?),
        _ => None,
    };
    let ends = x.ends.unwrap_or_default();
    let side = if x.reverse {
        BendSide::Negative
    } else {
        BendSide::Positive
    };
    let k = flange_k(params, x)?;
    let mut sheet = on_edges(before, id, &x.edges, |part, edge| {
        let limits = x.limits.unwrap_or_default();
        Ok(WallOnEdgeSpec::new(edge, x.length, turn, side)
            .with_k_factor(k.kernel())
            .with_height_type(length_type.kernel())
            .keeping_support()
            .with_radius(radius)
            .with_ends([ends.start, ends.end])
            .up_to(up_to)
            .with_limits(limits.kernel(params, part.edge_length(edge))?))
    })?;
    sheet.note = k.note();
    Ok(sheet)
}
