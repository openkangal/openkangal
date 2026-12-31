// SPDX-License-Identifier: AGPL-3.0-or-later
//! A Fill that joins ducts: its boundary holds their rims, its supports the
//! ducts (docs/design/ducts-and-edits.md §2).

use super::fill::FillContinuity;
use super::{failure, named, support_sheet, GsdFill};
use crate::body::{Body, Detail, Failure};
use crate::build::Build;
use crate::doc::{Document, FeatureId};
use crate::wireframe::{self as wf, BodyOf};
use kangal_kernel::gsd_ops::{gap_to, Continuity};
use kangal_kernel::gsd_surface::{self as ks, JointError, JointRim, SideReading};

/// How near a rim must run to its duct, mm.
const ON_DUCT: f64 = kangal_kernel::sew::MERGE_DISTANCE;

pub(super) fn fill_joint(
    doc: &Document,
    built: &Build,
    def: &GsdFill,
    feature: FeatureId,
    body_of: BodyOf,
) -> Result<(Body, SideReading), Failure> {
    let mut geo = wf::Geo::default();
    for r in &def.boundary {
        wf::gather(doc, built, body_of, r, &mut geo)?;
    }
    if geo.curves.is_empty() || !geo.points.is_empty() || geo.has_surfaces() {
        return Err("err_gsd_fill_curve".into());
    }
    let ducts = (def.supports.iter())
        .map(|r| support_sheet(doc, built, body_of, r))
        .collect::<Result<Vec<_>, _>>()?;
    let mut rims = Vec::new();
    for run in kangal_kernel::gsd_wire::corner::chains(&geo.curves) {
        let rim = ks::chain(&run).map_err(failure)?;
        let on = |c: &kangal_kernel::bspline::BsplineCurve, d| {
            let [a, b] = c.domain();
            (0..8).all(|k| gap_to(d, c.eval(a + (b - a) * f64::from(k) / 8.0)) <= ON_DUCT)
        };
        let duct = (ducts.iter()).find(|d| rim.curves.iter().all(|c| on(c, d)));
        let duct = duct.ok_or("err_gsd_fill_joint_duct")?.clone();
        rims.push(JointRim { rim, duct });
    }
    let continuity = match def.continuity {
        FillContinuity::Curvature => Continuity::Curvature,
        FillContinuity::Point | FillContinuity::Tangent => Continuity::Tangent,
    };
    let made = ks::joint(&rims, continuity, def.tension).map_err(|e| match e {
        JointError::Few => "err_gsd_fill_joint_few".into(),
        JointError::Open { .. } => "err_gsd_fill_joint_open".into(),
        JointError::Line => "err_gsd_fill_joint_line".into(),
        JointError::Fill(e) => failure(e),
        e @ (JointError::Blend { .. } | JointError::Sew) => Failure {
            key: "err_gsd_fill_joint_room",
            detail: Some(Detail::raw(e.to_string())),
        },
    })?;
    let reading = SideReading {
        angle: made.angle,
        ..SideReading::default()
    };
    Ok((named(feature, made.sheet), reading))
}
