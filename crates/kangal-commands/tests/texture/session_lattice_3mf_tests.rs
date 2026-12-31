// SPDX-License-Identifier: AGPL-3.0-or-later
//! 3MF beams of a lattice with a node blend and of a drilled lattice
//! (docs/design/implicit-core.md §12.6): a 60 x 30 x 12 plate filled with a
//! cubic lattice, blended at its nodes, then drilled through.

use crate::command::{FieldValue, FileRequest};
use crate::common::plates::{id_of, pad_of};
use crate::doc::{FeatureId, FeatureKind};
use crate::export::Format;
use crate::session::Session;
use glam::DVec3;

fn length(s: &mut Session, key: &str, value: f64) {
    s.set_field(key, FieldValue::Length(value));
}

fn choose(s: &mut Session, key: &str, selected: usize) {
    s.set_field(
        key,
        FieldValue::Choice {
            options: &[],
            selected,
        },
    );
}

fn attr(line: &str, name: &str) -> Option<f64> {
    let key = format!(" {name}=\"");
    let start = line.find(&key)? + key.len();
    let end = line[start..].find('"')?;
    line[start..start + end].parse().ok()
}

/// The 3MF model of `feature` exported.
fn model_of(s: &mut Session, feature: FeatureId) -> String {
    s.click_empty();
    assert!(s.run("export"));
    s.click(feature, false);
    let index = Format::ALL
        .iter()
        .position(|f| *f == Format::ThreeMf)
        .unwrap();
    choose(s, "f_format", index);
    s.ok();
    assert_eq!(s.error, None);
    let Some(FileRequest::Export { bytes, .. }) = s.cx.file_request.take() else {
        panic!("no export");
    };
    let entries = crate::export::zip::read_stored(&bytes).unwrap();
    String::from_utf8(entries[2].data.clone()).unwrap()
}

/// The beams' ends of a model.
fn beam_ends(model: &str) -> Vec<DVec3> {
    let vertices: Vec<DVec3> = model
        .lines()
        .filter(|l| l.starts_with("<vertex "))
        .map(|l| {
            DVec3::new(
                attr(l, "x").unwrap(),
                attr(l, "y").unwrap(),
                attr(l, "z").unwrap(),
            )
        })
        .collect();
    model
        .lines()
        .filter(|l| l.starts_with("<b:beam "))
        .flat_map(|l| {
            [
                vertices[attr(l, "v1").unwrap() as usize],
                vertices[attr(l, "v2").unwrap() as usize],
            ]
        })
        .collect()
}

#[test]
fn a_blended_drilled_lattice_goes_to_3mf_as_beams_and_balls() {
    let mut s = Session::new();
    pad_of(&mut s, 60.0, 30.0, 12.0, None);
    let body = id_of(&s, "PartBody");
    s.click_empty();
    assert!(s.run("gt_lattice_fill"));
    s.click(body, false);
    choose(&mut s, "f_gt_type", 0);
    length(&mut s, "f_gt_cell", 6.0);
    length(&mut s, "f_gt_radius", 0.6);
    length(&mut s, "f_gt_blend", 0.8);
    length(&mut s, "f_gt_skin", 1.0);
    length(&mut s, "f_gt_preview_cell", 0.6);
    s.ok();
    assert_eq!(s.error, None);
    // A warning on the coarse preview mesh is fine; nothing fails.
    assert!(
        s.cx.build.errors.iter().all(|e| e.1.starts_with("warn_")),
        "{:?}",
        s.cx.build.errors
    );
    let fill = id_of(&s, "Lattice Fill.1");

    // The node blend: a ball at the nodes, a quarter of the blend over
    // the strut radius.
    let model = model_of(&mut s, fill);
    let balls: Vec<f64> = model
        .split("<b2:ball ")
        .skip(1)
        .map(|b| attr(&format!(" {b}"), "r").unwrap())
        .collect();
    assert!(balls.len() > 50, "{}", balls.len());
    assert!(
        balls.iter().all(|r| (r - (0.6 + 0.2)).abs() < 1e-9),
        "{balls:?}"
    );
    assert!(model.contains("requiredextensions=\"b\""));

    // Drilled through the middle: still beams, none inside the bore.
    s.click_empty();
    s.click(fill, false);
    assert!(s.run("define_in_work_object"));
    let xy = id_of(&s, "xy plane");
    s.click_empty();
    assert!(s.run("ref_plane"));
    s.click(xy, false);
    length(&mut s, "f_pl_offset", 12.0);
    s.ok();
    let top = s.cx.doc.state.features.last().unwrap().id;
    s.click_empty();
    assert!(s.run("hole"));
    s.click_at(top, DVec3::new(30.0, 15.0, 12.0), false);
    length(&mut s, "f_hole_diameter", 8.0);
    length(&mut s, "f_hole_depth", 20.0);
    s.ok();
    assert_eq!(s.error, None);
    assert!(
        s.cx.build.errors.iter().all(|e| e.1.starts_with("warn_")),
        "{:?}",
        s.cx.build.details
    );
    let hole =
        s.cx.doc
            .state
            .features
            .iter()
            .rev()
            .find(|f| matches!(f.kind, FeatureKind::Hole(_)))
            .unwrap()
            .id;
    let model = model_of(&mut s, hole);
    assert!(
        model.contains("<b:beamlattice"),
        "beams, not triangles only"
    );
    let ends = beam_ends(&model);
    assert!(ends.len() > 200, "{}", ends.len());
    for p in &ends {
        let r = (p.truncate() - glam::DVec2::new(30.0, 15.0)).length();
        assert!(r >= 4.0 - 1e-6, "{p} inside the bore");
    }
    // Beams stop at the bore (the clip is inset by half the skin, 0.5):
    // some end near its wall.
    assert!(ends.iter().any(|p| {
        let r = (p.truncate() - glam::DVec2::new(30.0, 15.0)).length();
        r < 4.0 + 0.6
    }));
    // The skin is drilled too: no skin vertex inside the bore.
    let skin_in_bore = model
        .lines()
        .filter(|l| l.starts_with("<vertex "))
        .map(|l| {
            DVec3::new(
                attr(l, "x").unwrap(),
                attr(l, "y").unwrap(),
                attr(l, "z").unwrap(),
            )
        })
        .filter(|p| (p.truncate() - glam::DVec2::new(30.0, 15.0)).length() < 4.0 - 0.7)
        .count();
    assert_eq!(skin_in_bore, 0);
}
