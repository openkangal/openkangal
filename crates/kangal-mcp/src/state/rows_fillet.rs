// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tree row fields of a fillet's options: only those that are not the
//! defaults (docs/design/fillet-options.md).

use super::*;
use kangal_core::doc::{
    CornerKind, FaceFillet, FaceFilletSize, FilletCorners, FilletLimit, FilletOptions,
    FilletSection, FilletSize,
};

pub(super) fn options(s: &Session, id: FeatureId, row: &mut Value, o: &FilletOptions) {
    section(row, o.section, o.conic, o.tension);
    if o.size == FilletSize::Width {
        row["size"] = json!("Width");
        row["width"] = num(o.width);
    }
    if !o.keep.is_empty() {
        let edges = o.keep.iter().map(|e| SubName::Edge(e.clone()));
        let words: Vec<_> = edges.map(|e| sub_text(s, id, &e)).collect();
        row["edges_to_keep"] = json!(words);
    }
    if !o.own.is_empty() {
        let own = o.own.iter().map(|x| {
            let edge = sub_text(s, id, &SubName::Edge(x.edge.clone()));
            json!({ "edge": edge, "size": num(x.size) })
        });
        row["own_sizes"] = json!(own.collect::<Vec<_>>());
    }
    corners(s, id, row, &o.corners);
    limits(s, row, &o.limits);
}

/// What closes the corners, when it is not left to the ball.
fn corners(s: &Session, id: FeatureId, row: &mut Value, c: &FilletCorners) {
    if c.kind != CornerKind::Automatic {
        row["corners"] = json!(format!("{:?}", c.kind));
    }
    if c.setback > 0.0 {
        row["setback"] = num(c.setback);
    }
    if !c.own.is_empty() {
        let own = c.own.iter().map(|x| {
            json!({
                "edge": sub_text(s, id, &SubName::Edge(x.edge.clone())),
                "near": [num(x.at.x), num(x.at.y), num(x.at.z)],
                "length": num(x.length),
            })
        });
        row["own_setbacks"] = json!(own.collect::<Vec<_>>());
    }
}

/// The elements a fillet or chamfer ends on, if any.
pub(super) fn limits(s: &Session, row: &mut Value, list: &[FilletLimit]) {
    if !list.is_empty() {
        let limit = |l: &FilletLimit| {
            let mut out = json!({
                "element": reference_text(s, &l.element),
                "other_side": l.other_side,
            });
            if let Some(p) = l.at {
                out["at"] = json!([num(p.x), num(p.y), num(p.z)]);
            }
            out
        };
        row["limits"] = json!(list.iter().map(limit).collect::<Vec<_>>());
    }
}

pub(super) fn section(row: &mut Value, section: FilletSection, conic: f64, tension: f64) {
    match section {
        FilletSection::Circular => {}
        FilletSection::Conic => {
            row["section"] = json!("Conic");
            row["conic_parameter"] = num(conic);
        }
        FilletSection::Curvature => {
            row["section"] = json!("Curvature");
            row["tension"] = num(tension);
        }
    }
}

pub(super) fn face_fillet(s: &Session, id: FeatureId, row: &mut Value, x: &FaceFillet) {
    let faces = x.faces.iter().map(|n| sub_text(s, id, &SubName::Face(*n)));
    row["faces"] = json!(faces.collect::<Vec<_>>());
    match x.size {
        FaceFilletSize::Radius => row["radius"] = num(x.radius),
        FaceFilletSize::TwoRadii => {
            row["radius"] = num(x.radius);
            row["end_radius"] = num(x.end_radius);
            row["variation"] = json!(format!("{:?}", x.variation));
        }
        FaceFilletSize::HoldCurve => {
            let edges = x.hold.iter().map(|e| SubName::Edge(e.clone()));
            let words: Vec<_> = edges.map(|e| sub_text(s, id, &e)).collect();
            row["hold_curve"] = json!(words);
        }
    }
    section(row, x.section, x.conic, x.tension);
}
