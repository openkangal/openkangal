// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tree row fields of the kept checks of finished skins.

use super::*;
use kangal_core::skin_check::LightKind;
use kangal_core::surface_check::{CheckKind, SurfaceCheck};

/// The settings of the kind it is. What it finds is read in its dialog.
pub(super) fn skin_check_row(s: &Session, x: &SurfaceCheck, row: &mut Value) {
    let k = &x.skin;
    let text = |r: &Option<Reference>| json!(r.as_ref().map(|r| reference_text(s, r)));
    match x.kind {
        CheckKind::Distance => {
            let names = k.against.iter().map(|&f| feature_name(s, f));
            row["against"] = json!(names.collect::<Vec<_>>());
            row["allowed"] = num(k.allowed);
            row["reach"] = num(k.reach);
            row["both_ways"] = json!(k.both_ways);
        }
        CheckKind::Light => {
            row["light"] = json!(format!("{:?}", k.light));
            if k.light == LightKind::Isophotes {
                row["step_angle"] = num(k.step_angle.to_degrees());
            } else {
                row["lamp"] = text(&k.lamp);
                row["eye"] = text(&k.eye);
                row["spacing"] = num(k.spacing);
                row["count"] = json!(k.count);
            }
        }
        CheckKind::Cuts => {
            row["spacing"] = num(k.spacing);
            row["count"] = json!(k.count);
            row["offset"] = num(k.offset);
        }
        CheckKind::Heights => row["spacing"] = num(k.spacing),
        CheckKind::List => {
            let rules = k.rules.iter();
            let rule = |r: &kangal_core::skin_check::SkinLimit| json!({"rule": format!("{:?}", r.rule), "limit": num(r.limit)});
            row["rules"] = json!(rules.map(rule).collect::<Vec<_>>());
        }
        CheckKind::Draft | CheckKind::Curvature | CheckKind::Connect => {}
    }
}
