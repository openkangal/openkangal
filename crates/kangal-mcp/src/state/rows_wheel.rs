// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tree row fields of a Bladed Wheel and of a Volute; their dimensions are
//! among the feature's parameters.

use super::*;
use kangal_core::bladed_wheel::BladedWheel;
use kangal_core::doc::{FeatureId, Reference};
use kangal_core::volute::Volute;

pub(super) fn bladed_wheel(s: &Session, row: &mut Value, x: &BladedWheel) {
    row["type"] = json!(format!("{:?}", x.spec.kind));
    row["result"] = json!(format!("{:?}", x.result));
    row["fibres"] = json!(format!("{:?}", x.spec.fibres));
    row["section"] = json!(format!("{:?}", x.spec.section));
    row["middle"] = json!(format!("{:?}", x.spec.middle));
    row["clockwise"] = json!(x.spec.clockwise);
    row["reversed"] = json!(x.reversed);
    stand(s, row, x.of, [&x.plane, &x.center]);
}

pub(super) fn volute(s: &Session, row: &mut Value, x: &Volute) {
    row["shape"] = json!(format!("{:?}", x.spec.shape));
    row["growth"] = json!(format!("{:?}", x.spec.growth));
    row["result"] = json!(format!("{:?}", x.result));
    row["clockwise"] = json!(x.spec.clockwise);
    row["to_back"] = json!(x.spec.to_back);
    row["reversed"] = json!(x.reversed);
    stand(s, row, x.of, [&x.plane, &x.center]);
}

/// The wheel it belongs to and where it stands.
fn stand(
    s: &Session,
    row: &mut Value,
    of: Option<FeatureId>,
    [plane, center]: [&Option<Reference>; 2],
) {
    if let Some(of) = of {
        row["wheel"] = json!(feature_name(s, of));
    }
    for (key, r) in [("plane", plane), ("center", center)] {
        if let Some(r) = r {
            row[key] = json!(reference_text(s, r));
        }
    }
}
