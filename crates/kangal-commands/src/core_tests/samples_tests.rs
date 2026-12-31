// SPDX-License-Identifier: AGPL-3.0-or-later
//! The sample parts (`tests/samples/`), of the version this program writes:
//! each with its known content (`<name>.expected.json`), and a file with
//! members the program does not know. A format change sets their version
//! (`cargo xtask format-bump`).

use super::summary::summary;
use crate::doc::{Document, FORMAT_VERSION};
use crate::session::Session;
use serde_json::Value;
use std::path::PathBuf;

fn dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../kangal-core/tests/samples")
}

fn read(name: &str) -> String {
    std::fs::read_to_string(dir().join(name)).unwrap_or_else(|e| panic!("{name}: {e}"))
}

fn sample_names() -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(dir())
        .unwrap()
        .filter_map(|e| e.ok()?.file_name().into_string().ok())
        .filter_map(|n| n.strip_suffix(".kpart").map(str::to_owned))
        .collect();
    names.sort();
    names
}

#[test]
fn every_sample_opens_with_the_known_content() {
    for name in sample_names() {
        let expected: Value =
            serde_json::from_str(&read(&format!("{name}.expected.json"))).unwrap();
        let mut s = Session::new();
        assert!(
            s.opened(&read(&format!("{name}.kpart")), None),
            "{name} does not open"
        );
        assert!(!s.cx.build.any_failed(), "{name}: {:?}", s.cx.build.errors);
        let got = summary(&s);
        for key in [
            "name",
            "features",
            "sketch_elements",
            "constraints",
            "solids",
            "warnings",
            "deactivated",
            "in_work_feature",
            "parameters",
        ] {
            assert_eq!(got[key], expected[key], "{name}: {key}");
        }
        // The volume is that of the triangles of the view, which are up to
        // 0.16 % short on round faces.
        let (a, b) = (
            got["volume"].as_f64().unwrap(),
            expected["volume"].as_f64().unwrap(),
        );
        assert!(
            (a - b).abs() < 2e-3 * b.max(1.0),
            "{name}: volume {a}, expected {b}"
        );
        assert!(
            !s.cx.doc.is_modified(),
            "{name}: opening is not a modification"
        );
        assert!(
            !s.cx.doc.meta.id.is_empty(),
            "{name}: every document has an id once open"
        );
    }
}

#[test]
fn every_sample_saves_as_a_current_file_that_validates_and_reads_back() {
    for name in sample_names() {
        let doc = Document::from_json(&read(&format!("{name}.kpart"))).unwrap();
        let saved = doc.to_json_at(None);
        let file: Value = serde_json::from_str(&saved).unwrap();
        assert_eq!(file["version"], FORMAT_VERSION, "{name}");
        let errs = crate::test_support::schema_errors(&saved);
        assert!(errs.is_empty(), "{name} saved: {errs:#?}");
        let back = Document::from_json(&saved).unwrap();
        assert_eq!(back.state, doc.state, "{name}");
        assert_eq!(back.meta.id, doc.meta.id, "{name}");
    }
}

#[test]
fn the_file_with_reserved_and_unknown_members_keeps_them_all() {
    let original: Value = serde_json::from_str(&read("unknown_members.kpart")).unwrap();
    let mut s = Session::new();
    assert!(s.opened(&read("unknown_members.kpart"), None));
    // An edit, then Save.
    s.cx.doc.checkpoint();
    s.cx.doc.state.name = "edited".into();
    let saved: Value = serde_json::from_str(&s.document_text()).unwrap();
    for key in ["id", "origin", "created", "revision", "vault"] {
        assert_eq!(saved[key], original[key], "envelope member {key}");
    }
    let (old, new) = (&original["document"], &saved["document"]);
    for key in ["properties", "review"] {
        assert_eq!(new[key], old[key], "document member {key}");
    }
    assert_eq!(new["features"][5]["tag"], old["features"][5]["tag"]);
    assert_eq!(new["features"][4]["kind"]["Sketch"]["solver_hint"], 3);
    assert_eq!(
        new["features"][4]["kind"]["Sketch"]["constraints"][0]["note"],
        "keep me"
    );
    assert_eq!(new["name"], "edited");
}

/// The first JSON block after `heading` in the specification.
fn spec_example(heading: &str) -> String {
    let text = crate::format::SPEC_MD.replace("\r\n", "\n");
    let after = &text[text.find(heading).expect("heading in the specification")..];
    let start = after.find("```json\n").expect("a json block") + "```json\n".len();
    let end = after[start..].find("\n```").expect("end of the block");
    after[start..start + end].to_owned()
}

#[test]
fn the_example_in_the_specification_opens_and_validates() {
    let example = spec_example("**A minimal file**");
    let errs = crate::test_support::schema_errors(&example);
    assert!(errs.is_empty(), "{errs:#?}");
    let mut s = Session::new();
    assert!(s.opened(&example, None));
    assert!(s.cx.build.errors.is_empty());
    assert_eq!(s.cx.build.shapes.len(), 1);
    assert!((s.cx.build.shapes[0].mesh.volume() - 200.0).abs() < 1e-9);
    assert_eq!(s.cx.doc.meta.id, "6f1c2a3e-8d4b-4c7a-9e21-0a5b7c9d1e33");
}
