// SPDX-License-Identifier: AGPL-3.0-or-later
//! The wire of a Curve from a Table: the points read, scaled, turned and
//! placed, and the curve through them (docs/design/table-curve.md).

use super::{NumberTable, TableCurve};
use crate::body::{Body, Detail, Failure};
use crate::build::Build;
use crate::doc::{Document, FeatureId};
use crate::wireframe::{self as wf, BodyOf};
use glam::{DVec2, DVec3};
use kangal_kernel::geom::Plane;
use kangal_kernel::point_curve::{point_curve, Made, PointCurve, PointCurveError};

/// What the dialog says about the curve.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Reading {
    pub points: usize,
    /// Lines left out at the top.
    pub heads: usize,
    /// How far the farthest point lies off the curve, mm.
    pub deviation: f64,
    pub edges: usize,
    /// Rows of a surface; 0 of a curve.
    pub rows: usize,
}

fn at(key: &'static str, place: String) -> Failure {
    Failure {
        key,
        detail: (!place.is_empty()).then(|| Detail::raw(place)),
    }
}

/// The axes of the part.
const PART: Plane = Plane {
    origin: DVec3::ZERO,
    x: DVec3::X,
    y: DVec3::Y,
};

impl TableCurve {
    /// `p` of the table where the curve has it, on `plane`.
    fn placed(&self, plane: &Plane, p: DVec3) -> DVec3 {
        let side = if self.mirrored { -1.0 } else { 1.0 };
        let flat = DVec2::from_angle(self.angle).rotate(DVec2::new(p.x, p.y * side) * self.scale);
        let [x, y, z] = self.at;
        plane.origin
            + plane.x * (x + flat.x)
            + plane.y * (y + flat.y)
            + plane.normal() * (z + p.z * self.scale)
    }
}

/// The table of `def` and its points on `plane` (`None`: the axes of the part).
fn placed(def: &TableCurve, plane: Option<&Plane>) -> Result<(NumberTable, Vec<DVec3>), Failure> {
    let table = def.points().map_err(|e| {
        let (key, place) = e.key();
        at(key, place)
    })?;
    if !(def.scale.is_finite() && def.scale > 0.0) {
        return Err("err_tc_scale".into());
    }
    let plane = plane.unwrap_or(&PART);
    let points = (table.points.iter())
        .map(|p| def.placed(plane, *p))
        .collect();
    Ok((table, points))
}

/// The curve through the points of `def` on `plane` (`None`: the axes of the
/// part) with `ends` as its directions, and the table it was read from.
pub fn curve_of(
    def: &TableCurve,
    plane: Option<&Plane>,
    ends: [Option<DVec3>; 2],
) -> Result<(Made, NumberTable), Failure> {
    let (table, points) = placed(def, plane)?;
    if def.corners.contains(&0) {
        return Err(at("err_tc_corner", "0".into()));
    }
    let how = PointCurve {
        way: def.kernel_way(),
        closed: def.closed,
        corners: def.corners.iter().map(|c| c - 1).collect(),
        corner_angle: def.corner_angle,
        ends,
    };
    let made = point_curve(&points, &how).map_err(|e| match e {
        PointCurveError::TooFew { needed, .. } => at("err_tc_few", needed.to_string()),
        PointCurveError::NotFinite => "err_tc_large".into(),
        PointCurveError::NoSuchCorner(k) => at("err_tc_corner", (k + 1).to_string()),
        PointCurveError::Tolerance => "err_tc_tolerance".into(),
        PointCurveError::Failed { from, to } => {
            at("err_tc_failed", format!("{} - {}", from + 1, to + 1))
        }
    })?;
    Ok((made, table))
}

/// The wire of `def`, named for `feature`.
pub fn table_curve(
    doc: &Document,
    built: &Build,
    def: &TableCurve,
    feature: FeatureId,
    body_of: BodyOf,
) -> Result<(Body, Reading), Failure> {
    let plane = (def.plane.as_ref())
        .map(|r| wf::plane(doc, built, body_of, r))
        .transpose()?;
    if let Some(sheet) = &def.sheet {
        let (table, points) = placed(def, plane.as_ref())?;
        return super::sheet::table_sheet(def, sheet, &table, &points, feature);
    }
    let direction = |r: &Option<crate::doc::Reference>| {
        (r.as_ref().filter(|_| def.has_ends()))
            .map(|r| crate::gsd_surface::direction(doc, built, body_of, feature, r))
            .transpose()
    };
    let ends = [direction(&def.start)?, direction(&def.end)?];
    let (made, table) = curve_of(def, plane.as_ref(), ends)?;
    let reading = Reading {
        points: table.points.len(),
        heads: table.heads,
        deviation: made.deviation,
        edges: made.pieces.len(),
        rows: 0,
    };
    Ok((wf::wire_body(feature, &made.pieces)?, reading))
}
