// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tree row fields of the options of sketched features and patterns
//! (docs/design/part-options.md): each only when it is used.

use super::*;
use kangal_core::doc::{
    AngularMode, CircPattern, CopyRules, ExtrudeEnds, FarHead, Growth, Hole, HoleTolerance, Places,
    ProfileSource, RectPattern, SpacingMode, Stagger, Stretch, ThinProfile,
};

/// The outlines used of a sketch, or the face or curve that is the profile.
pub(super) fn profile(s: &Session, source: &Option<ProfileSource>, row: &mut Value) {
    match source {
        Some(ProfileSource::Elements(e)) => {
            row["outlines"] = json!(e.iter().map(|id| id.0).collect::<Vec<_>>());
        }
        Some(ProfileSource::Geometry(r)) => row["profile"] = json!(reference_text(s, r)),
        None => {}
    }
}

pub(super) fn thin(thin: &Option<ThinProfile>, row: &mut Value) {
    if let Some(t) = thin {
        row["thick_profile"] = json!({
            "thickness1": num(t.thickness1),
            "thickness2": num(t.thickness2),
            "neutral_fiber": t.neutral,
            "merge_ends": t.merge_ends,
        });
    }
}

/// Where a pad or pocket begins and the choices about its ends.
pub(super) fn ends(s: &Session, ends: &ExtrudeEnds, row: &mut Value) {
    if ends.whole {
        row["whole_length"] = json!(true);
    }
    if let Some(begin) = ends.begin {
        row["begin"] = num(begin);
    }
    for (point, key) in [(&ends.point, "first_limit"), (&ends.point2, "second_limit")] {
        if let Some(point) = point {
            row[key]["point"] = json!(reference_text(s, point));
        }
    }
    if ends.outside {
        row["outside"] = json!(true);
    }
    if !ends.faces.is_empty() {
        let faces = ends.faces.iter().map(|r| reference_text(s, r));
        row["more_faces"] = json!(faces.collect::<Vec<_>>());
    }
}

pub(super) fn hole(h: &Hole, row: &mut Value) {
    if h.all_points {
        row["all_points"] = json!(true);
    }
    if let Some(d) = h.end_diameter {
        row["end_diameter"] = num(d);
    }
    match &h.tolerance {
        Some(HoleTolerance::Class(class)) => row["tolerance"] = json!(class),
        Some(HoleTolerance::Deviations { upper, lower }) => {
            row["tolerance"] = json!([num(*upper), num(*lower)]);
        }
        None => {}
    }
    if let Some(far) = &h.more.far {
        row["far_recess"] = match far {
            FarHead::Bore { diameter, depth } => {
                json!({"type": "Counterbored", "diameter": num(*diameter), "depth": num(*depth)})
            }
            FarHead::Sink { diameter, angle } => json!({
                "type": "Countersunk",
                "diameter": num(*diameter),
                "angle": num(angle.to_degrees()),
            }),
        };
    }
    for (value, key) in [
        (h.more.under, "head_under_face"),
        (h.more.flat, "flat_diameter"),
    ] {
        if let Some(v) = value {
            row[key] = num(v);
        }
    }
    if let Some((i, fit)) = kangal_core::screw_holes::of(h) {
        row["screw"] = json!({
            "size": kangal_core::screw_holes::SCREWS[i].name,
            "fit": format!("{fit:?}"),
        });
    }
}

pub(super) fn rect_pattern(p: &RectPattern, row: &mut Value) {
    for (d, key) in [(&p.first, "first"), (&p.second, "second")] {
        if d.mode == SpacingMode::Unequal {
            row[key]["steps"] = json!(d.steps.iter().map(|v| num(*v)).collect::<Vec<_>>());
        }
    }
    for (d, key) in [(&p.first, "first"), (&p.second, "second")] {
        if d.follow {
            row[key]["follow"] = json!(true);
        }
        match d.stretch {
            Some(Stretch::By(v)) => row[key]["longer_by"] = num(v),
            Some(Stretch::Times(v)) => row[key]["longer_times"] = num(v),
            None => {}
        }
    }
    if p.rotation != 0.0 {
        row["rotation"] = num(p.rotation.to_degrees());
    }
    match p.stagger {
        Some(Stagger::Half) => row["stagger"] = json!("half"),
        Some(Stagger::Step(v)) => row["stagger"] = num(v),
        None => {}
    }
}

/// What the copies do besides being equal.
pub(super) fn copy_rules(s: &Session, rules: &CopyRules, row: &mut Value) {
    let size = |g: &Growth| {
        let target = kangal_core::params::ParamRef::feature(g.feature, g.path.clone());
        json!({
            "size": s.cx.doc.param_label(&target),
            "way": format!("{:?}", g.way),
            "first_direction_only": g.columns,
        })
    };
    row["sizes"] = json!(rules.sizes.iter().map(size).collect::<Vec<_>>());
    row["on_miss"] = json!(format!("{:?}", rules.on_miss));
}

/// Places of a user pattern that no feature gives.
pub(super) fn places(s: &Session, places: &Places, row: &mut Value) {
    let on = places.reference().map(|r| reference_text(s, r));
    row["places"] = match places {
        Places::Fill(f) => json!({
            "face": on,
            "kind": format!("{:?}", f.kind),
            "step": num(f.step),
            "border": num(f.border),
            "to_middle": f.to_middle,
            "angle": num(f.angle.to_degrees()),
            "centred": f.centred,
        }),
        Places::Table(t) => json!({ "plane": on, "file": t.file, "table": t.text }),
    };
}

pub(super) fn circ_pattern(p: &CircPattern, row: &mut Value) {
    if p.axial.rows > 1 {
        row["axial_rows"] = json!({
            "rows": p.axial.rows,
            "spacing": num(p.axial.spacing),
            "outward": num(p.axial.outward),
            "staggered": p.axial.staggered,
        });
    }
    if p.mode == AngularMode::Unequal {
        row["steps"] = json!(p
            .steps
            .iter()
            .map(|v| num(v.to_degrees()))
            .collect::<Vec<_>>());
    }
}

/// What the sides of a shaft or groove turn up to, for those not given by
/// an angle.
pub(super) fn turn_stops(s: &Session, r: &kangal_core::doc::Revolution, row: &mut Value) {
    use kangal_core::doc::TurnStop;
    for (key, stop) in [
        ("first_limit", r.first_stop),
        ("second_limit", r.second_stop),
    ] {
        match stop {
            None => {}
            Some(TurnStop::UpToNext) => row[key] = json!("up_to_next"),
            Some(TurnStop::UpToFace(target)) => row[key] = json!(support_text(s, &target)),
        }
    }
}

/// Corners, points, section and size of a rib, slot, tube or bar.
pub(super) fn sweep(s: &Session, more: &kangal_core::doc::RibMore, row: &mut Value) {
    use kangal_core::doc::{BarSection, Hollow, PathCorner};
    if let Some(corner) = &more.corner {
        row["corner"] = match corner {
            PathCorner::Mitre => json!({"way": "mitre"}),
            PathCorner::Round { radius } => json!({"way": "round", "radius": num(*radius)}),
            PathCorner::Segments { radius, cuts } => {
                json!({"way": "segments", "radius": num(*radius), "cuts": cuts})
            }
        };
    }
    if let Some(section) = &more.section {
        // It has no sketch.
        row["sketch"] = Value::Null;
        row["section"] = match section {
            BarSection::Round { outer, inner } => {
                json!({"round": {"outer": num(*outer), "inner": num(*inner)}})
            }
            BarSection::Rectangle {
                width,
                height,
                wall,
                radius,
            } => json!({"rectangle": {
                "width": num(*width), "height": num(*height),
                "wall": num(*wall), "radius": num(*radius),
            }}),
            BarSection::Stock { family, size } => {
                json!({"stock": {"family": family, "size": size}})
            }
        };
    }
    if !more.points.is_empty() {
        row["points"] = json!(more.points);
        row["closed"] = json!(more.closed);
    }
    if let Some(share) = more.end_size {
        row["end_size"] = num(share);
    }
    if let Some(guide) = &more.guide {
        row["guide"] = json!(reference_text(s, guide));
    }
    if let Some(turn) = more.turn {
        row["start_angle"] = num(turn.to_degrees());
    }
    if more.longer != [0.0; 2] {
        row["longer"] = json!(more.longer);
    }
    if more.hollow != Hollow::Closed {
        row["hollow"] = json!(format!("{:?}", more.hollow));
    }
}
