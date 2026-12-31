// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tests of the core's `diag` that need the built-in modules (a command or a
//! text); the others are with the code.

use crate::command::FieldValue;
use crate::diag::logger::{self, Captured};
use crate::diag::*;
use crate::doc::FeatureId;
use crate::naming::{FaceName, Role, SubName};
use crate::session::Session;
use crate::sketch::ElementId;
use glam::DVec2;
use log::Level;

fn v(x: f64, y: f64) -> DVec2 {
    DVec2::new(x, y)
}

fn face(feature: FeatureId, role: Role, element: u32) -> FaceName {
    FaceName {
        feature,
        role,
        element: ElementId(element),
        piece: 0,
        instance: None,
        seen: None,
    }
}

/// A 60 x 40 plate, 10 thick, with a hole of radius 6 (sketched and padded
/// through the session's entry points, so the journal replays it), and a
/// fillet of radius 4 on the top front edge. Returns the pad and the fillet.
fn plate(s: &mut Session) -> (FeatureId, FeatureId) {
    assert!(s.run("sketch"));
    let xy = s.cx.doc.state.features[0].id;
    s.click(xy, false);
    assert!(s.run("rectangle"));
    s.point(v(0.0, 0.0), 0.0);
    s.set_live("lf_width", Some(FieldValue::Length(60.0)));
    s.set_live("lf_height", Some(FieldValue::Length(40.0)));
    assert!(s.run("circle"));
    s.point(v(30.0, 20.0), 0.0);
    s.point(v(36.0, 20.0), 0.0);
    assert!(s.run("exit_sketch"));
    assert!(s.run("pad"));
    s.set_field("f_length", FieldValue::Length(10.0));
    s.ok();
    assert_eq!(s.error, None);
    let pad = s.cx.doc.state.features.last().unwrap().id;
    s.click_empty();
    assert!(s.run("edge_fillet"));
    let shape = &s.cx.build.shapes[0];
    let (feature, sub) = (shape.feature, shape.resolve(&top_front(pad)).unwrap());
    s.click_sub(feature, sub, false);
    s.set_field("f_fillet_radius", FieldValue::Length(4.0));
    s.ok();
    assert_eq!(s.error, None);
    let fillet = s.cx.doc.state.features.last().unwrap().id;
    assert_eq!(s.cx.build.error(fillet), None);
    (pad, fillet)
}

fn top_front(pad: FeatureId) -> SubName {
    let mut faces = vec![face(pad, Role::EndCap, 1), face(pad, Role::Side, 1)];
    faces.sort();
    SubName::Edge(faces.into())
}

/// Makes the pad `height` thick through its dialog.
fn pad_height(s: &mut Session, pad: FeatureId, height: f64) {
    s.click_empty();
    s.activate(pad);
    s.set_field("f_length", FieldValue::Length(height));
    s.ok();
    assert_eq!(s.error, None);
}

fn failure_records(records: &[Captured]) -> Vec<&Captured> {
    records
        .iter()
        .filter(|r| r.target == TARGET && r.field("error").is_some())
        .collect()
}

#[test]
fn a_feature_that_starts_failing_is_logged_once_with_its_stage_and_inputs() {
    let mut s = Session::new();
    let (pad, fillet) = plate(&mut s);
    // A plate 2 thick cannot carry a fillet of 4 on its top edge.
    let ((), records) = logger::capture(|| pad_height(&mut s, pad, 2.0));
    let key = s.cx.build.error(fillet).expect("the fillet fails");
    let failures = failure_records(&records);
    assert_eq!(failures.len(), 1, "{records:#?}");
    let r = failures[0];
    assert_eq!(r.level, Level::Warn);
    assert_eq!(r.field("feature"), Some(fillet.0.to_string().as_str()));
    assert_eq!(r.field("name"), Some("EdgeFillet.1"));
    assert_eq!(r.field("kind"), Some("EdgeFillet"));
    assert_eq!(r.field("error"), Some(key));
    assert_eq!(r.field("stage"), Some("dress_up"), "{key}");
    assert_eq!(r.field("body"), Some("PartBody"));
    // The edge it rounds, by topological name.
    let inputs = r.field("inputs").unwrap();
    assert!(
        inputs.contains("Edge(Pad.1:EndCap.1,Pad.1:Side.1)"),
        "{inputs}"
    );
    // The message is the user's, in English, with its detail.
    let message =
        s.cx.build
            .failure(fillet)
            .unwrap()
            .text(crate::i18n::Lang::En);
    assert_eq!(r.message, format!("EdgeFillet.1 failed: {message}"));
    // The same record over the session's API.
    let record = &s.failure_records()[0];
    assert_eq!(record.feature, fillet);
    assert_eq!(record.stage, Stage::DressUp);
    assert_eq!(record.json()["inputs"], serde_json::json!(record.inputs));

    // An update that keeps the failure does not log it again; one that
    // mends it and breaks it again does.
    let ((), again) = logger::capture(|| pad_height(&mut s, pad, 2.5));
    assert!(failure_records(&again).is_empty(), "{again:#?}");
    let ((), mended) = logger::capture(|| {
        pad_height(&mut s, pad, 10.0);
        pad_height(&mut s, pad, 2.0);
    });
    assert_eq!(failure_records(&mended).len(), 1);
    // Opening the part logs its failures: every one is new there.
    let text = s.document_text();
    let ((), opened) = logger::capture(|| assert!(Session::new().opened(&text, None)));
    assert_eq!(failure_records(&opened).len(), 1);
    assert!(opened
        .iter()
        .any(|r| r.target == "kangal_core::open" && r.field("parse_ms").is_some()));
}

#[test]
fn logging_does_not_change_the_result() {
    let build = |capture: bool| {
        let mut s = Session::new();
        let (pad, _) = plate(&mut s);
        if capture {
            logger::capture(|| pad_height(&mut s, pad, 2.0));
        } else {
            pad_height(&mut s, pad, 2.0);
        }
        (
            s.cx.build.errors.clone(),
            s.cx.build.shapes[0].mesh.volume(),
        )
    };
    assert_eq!(build(true), build(false));
}

#[test]
fn the_update_times_every_feature_and_names_the_slowest() {
    let mut s = Session::new();
    let (pad, fillet) = plate(&mut s);
    let t = s.update_timings();
    let ids: Vec<FeatureId> = t.features.iter().map(|f| f.feature).collect();
    assert!(ids.contains(&pad) && ids.contains(&fillet), "{ids:?}");
    assert!(t.total_ms > 0.0);
    let stages: Vec<&str> = t.stages.iter().map(|s| s.0).collect();
    assert_eq!(stages, ["prepare", "features", "tessellate", "measures"]);
    let walk: f64 = t.features.iter().map(|f| f.ms).sum();
    assert!(walk <= t.total_ms + 1e-6, "{walk} > {}", t.total_ms);
    // A change of the fillet runs it and nothing upstream of it.
    s.click_empty();
    s.activate(fillet);
    s.set_field("f_fillet_radius", FieldValue::Length(3.0));
    s.ok();
    let t = s.update_timings();
    let ran: Vec<FeatureId> = t
        .features
        .iter()
        .filter(|f| f.ran)
        .map(|f| f.feature)
        .collect();
    assert_eq!(ran, [fillet]);
    let slowest = t.slowest(2);
    assert!(slowest[0].ms >= slowest[1].ms);
    let json = timings_json(&s.cx.doc, t, SLOWEST);
    assert_eq!(json["features_run"], 1);
    assert!(json["slowest"].as_array().unwrap().len() <= SLOWEST);
    assert!(json["slowest"][0]["feature"].is_string());
    assert!(json["total_ms"].as_f64().unwrap() > 0.0);
}

#[test]
fn opening_a_file_is_timed() {
    let mut s = Session::new();
    plate(&mut s);
    let text = s.document_text();
    let mut b = Session::new();
    assert_eq!(b.open_timing(), None);
    assert!(b.opened(&text, None));
    let t = b.open_timing().unwrap();
    assert!(t.parse_ms > 0.0 && t.load_ms >= t.rebuild_ms && t.rebuild_ms > 0.0);
    assert_eq!(t.rebuild_ms, b.update_timings().total_ms);
}

#[test]
fn a_bug_report_holds_every_part_and_reopens() {
    let mut s = Session::new();
    let (pad, fillet) = plate(&mut s);
    pad_height(&mut s, pad, 2.0);
    assert!(s.cx.build.error(fillet).is_some());
    set_info("gpu", "Test Adapter (Cpu, Vulkan)");
    // A command in progress stays open through the report.
    s.click_empty();
    assert!(s.run("edge_chamfer"));
    assert!(s.run("save_bug_report"));
    assert_eq!(s.active_id(), Some("edge_chamfer"));
    let Some(crate::command::FileRequest::Export {
        name,
        extension,
        bytes,
    }) = s.cx.file_request.take()
    else {
        panic!("the report is handed to the front end");
    };
    assert_eq!(extension, "zip");
    assert!(name.ends_with("-bug-report"), "{name}");
    let files = zip::read(&bytes).expect("the archive reads back");
    let names: Vec<&str> = files.iter().map(|f| f.0.as_str()).collect();
    let part_name = format!("{}.kpart", s.cx.doc.state.name);
    assert_eq!(
        names,
        [
            "README.txt",
            part_name.as_str(),
            "session.kjournal",
            "openkangal.log",
            "report.json"
        ]
    );
    let text = |name: &str| {
        String::from_utf8(files.iter().find(|f| f.0 == name).unwrap().1.clone()).unwrap()
    };
    assert!(text("README.txt").contains("no user name"));

    // The part reopens with the same failure and the same solid.
    let mut opened = Session::new();
    assert!(opened.opened(&text(&part_name), None));
    assert_eq!(opened.cx.build.errors, s.cx.build.errors);
    assert_eq!(
        opened.cx.build.shapes[0].mesh.volume(),
        s.cx.build.shapes[0].mesh.volume()
    );
    // The journal replays the session to the same document.
    let mut replayed = Session::new();
    let result = replayed.run_macro(&text("session.kjournal")).unwrap();
    assert_eq!(result.failure, None);
    assert_eq!(
        serde_json::to_string(&replayed.cx.doc.state).unwrap(),
        serde_json::to_string(&s.cx.doc.state).unwrap()
    );

    let report: serde_json::Value = serde_json::from_str(&text("report.json")).unwrap();
    assert_eq!(report["openkangal_bug_report"], report::REPORT_VERSION);
    assert_eq!(report["program"]["version"], crate::version::NUMBER);
    assert_eq!(report["environment"]["gpu"], "Test Adapter (Cpu, Vulkan)");
    assert_eq!(report["document"]["active_command"], "edge_chamfer");
    let failed = &report["failed_features"][0];
    assert_eq!(failed["feature"], "EdgeFillet.1");
    assert_eq!(failed["stage"], "dress_up");
    assert!(failed["message"].as_str().unwrap().len() > 10);
    let last = &report["update"]["last"];
    assert!(last["total_ms"].as_f64().unwrap() > 0.0);
    assert_eq!(
        last["slowest"].as_array().unwrap().len(),
        s.update_timings().features.len()
    );
    // Nothing of the machine: no paths.
    let all = text("report.json");
    assert!(!all.contains(":\\\\") && !all.contains("/home/"), "{all}");
}
