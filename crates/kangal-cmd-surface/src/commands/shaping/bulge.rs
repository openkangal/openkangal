// SPDX-License-Identifier: AGPL-3.0-or-later
//! The rows of Deform by a bulge (docs/design/ducts-and-edits.md §9).

use crate::command::{Cx, Field, FieldValue, Unit};
use crate::doc::FeatureId;
use crate::shaping::{Deform, DeformKind};

/// What is told of the bulge made: [`crate::shaping::bulge_told`].
pub(super) type Told = Option<(f64, bool)>;

pub(super) fn told(cx: &Cx, x: &Deform, feature: FeatureId) -> Told {
    if x.kind != DeformKind::Bulge {
        return None;
    }
    let body = |f: FeatureId| cx.build.body(cx.build.home(f));
    crate::shaping::bulge_told(&cx.doc, &cx.build, x, feature, &body)
}

pub(super) fn values(x: &Deform, told: Told) -> Vec<Field> {
    let row = |key, value| Field { key, value };
    let mut rows = vec![row("f_deform_distance", FieldValue::Length(x.distance))];
    let Some((off, trimmed)) = told else {
        return rows;
    };
    if off > 0.0 {
        let value = FieldValue::Reading {
            value: off,
            unit: Unit::Length,
            approx: false,
        };
        rows.push(row("f_deform_bulge_off", value));
    }
    // The border of a trimmed face moves where it lies inside its skin: a
    // person who expects it to stay is told.
    if trimmed {
        let why = FieldValue::Info("deform_bulge_trimmed");
        rows.push(row("f_deform_bulge_border", why));
    }
    rows
}
