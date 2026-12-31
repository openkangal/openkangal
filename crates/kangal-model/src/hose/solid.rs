// SPDX-License-Identifier: AGPL-3.0-or-later
//! The solid of a hose in the place that is shown.

use super::worked::{worked, Worked};
use super::Hose;
use crate::body::{self, Body, Failure};
use crate::build::Build;
use crate::cable_bundle::along_line;
use crate::doc::{BarSection, Document, FeatureId};
use crate::naming::{FaceName, Role};
use crate::rib::section;
use crate::sketch::ElementId;
use kangal_kernel::rib::{sweep, CenterCurve, Control, SweepSpec, SweepTag};

/// The radius of a bend over that of the hose: tighter it would run into
/// itself.
const FOLDED: f64 = 1.02;

/// The solid the feature adds to its body; what is wrong with the hose goes
/// into `note`.
pub fn tool(
    doc: &Document,
    built: &Build,
    data: &Hose,
    feature: Option<FeatureId>,
    input: Option<&Body>,
    note: &mut Option<Failure>,
) -> Result<Body, Failure> {
    let worked = worked(doc, built, data, feature, input)?;
    let body = made(data, &worked, feature)?;
    if note.is_none() {
        *note = worked.warning();
    }
    Ok(body)
}

/// The solid of a hose that is worked out.
pub fn made(data: &Hose, worked: &Worked, feature: Option<FeatureId>) -> Result<Body, Failure> {
    let laid = worked.laid.get(data.shown).ok_or("err_hose_shown")?;
    if laid.least.0 < FOLDED * 0.5 * data.outer {
        return Err("err_hose_folded".into());
    }
    let points = laid.line.points.clone();
    let segs = along_line(points, laid.along, laid.ends, laid.least.0).ok_or("err_hose_shape")?;
    let path = CenterCurve {
        segs,
        closed: false,
    };
    let (at, way) = path.segs[0].start();
    let (regions, ids) = section::outline(&BarSection::Round {
        outer: data.outer,
        inner: data.inner,
    })?;
    let plane = section::plane(at, way, 0.0);
    let spec = SweepSpec::new(Control::KeepAngle);
    let swept = sweep(&plane, &regions, &path, &spec).map_err(|_| "err_hose_shape")?;
    let me = feature.unwrap_or(FeatureId(0));
    let name = |tag: &SweepTag| {
        let (role, element) = match tag {
            SweepTag::Side { curve, .. } if ids[*curve] == ids[0] => (Role::Side, 1),
            SweepTag::Side { .. } => (Role::Side, 2),
            SweepTag::StartCap { .. } => (Role::StartCap, 1),
            SweepTag::EndCap { .. } => (Role::EndCap, 1),
        };
        FaceName::new(me, role, ElementId(element), 0)
    };
    let mut faces: Vec<FaceName> = swept.tags.iter().map(name).collect();
    body::number_pieces(&swept.solid, &mut faces);
    Ok(Body::new(swept.solid, faces))
}
