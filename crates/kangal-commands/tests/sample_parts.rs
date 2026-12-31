// SPDX-License-Identifier: AGPL-3.0-or-later
//! Every sample part (`kangal-core/tests/samples`) opens, rebuilds without an
//! update error, a warning it is not known for, an unsolved sketch or a notice,
//! keeps its sketches where they were stored (a solve of each sketch moves
//! nothing), and survives save / reopen with the same result. The in-crate
//! tests compare a summary; these look at what a user would see.

use kangal_core::doc::FeatureKind;
use kangal_core::session::Session;
use std::path::PathBuf;

kangal_commands::install_for_tests!();

fn samples() -> Vec<(String, String)> {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../kangal-core/tests/samples");
    let mut out: Vec<(String, String)> = std::fs::read_dir(&dir)
        .unwrap()
        .filter_map(|e| {
            let name = e.ok()?.file_name().into_string().ok()?;
            let stem = name.strip_suffix(".kpart")?.to_owned();
            Some((stem, std::fs::read_to_string(dir.join(&name)).unwrap()))
        })
        .collect();
    out.sort();
    out
}

/// The warnings a sample is known for, by feature: some hold one that changes
/// nothing, such as a pocket beside the part.
fn known_warnings(name: &str) -> Vec<(String, String)> {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../kangal-core/tests/samples");
    let text = std::fs::read_to_string(dir.join(format!("{name}.expected.json"))).unwrap();
    let expected: serde_json::Value = serde_json::from_str(&text).unwrap();
    serde_json::from_value(expected["warnings"].clone()).unwrap_or_default()
}

fn told(s: &Session) -> Vec<(String, String)> {
    let named = |id| s.cx.doc.feature(id).unwrap().name.clone();
    (s.cx.build.errors.iter())
        .map(|(id, key)| (named(*id), (*key).to_owned()))
        .collect()
}

fn exact_volume(s: &Session) -> f64 {
    s.cx.build
        .shapes
        .iter()
        .filter(|sh| sh.solid.kind() == Some(kangal_core::kernel::brep::BodyKind::Solid))
        .map(|sh| {
            kangal_core::measure::solid_properties(&sh.solid)
                .expect("measurable")
                .volume
        })
        .sum()
}

#[test]
fn every_sample_opens_and_rebuilds_with_no_word_but_the_known_ones() {
    let files = samples();
    assert!(!files.is_empty());
    for (name, text) in files {
        let mut s = Session::new();
        assert!(s.opened(&text, None), "{name} does not open");
        assert_eq!(s.notice_text(), None, "{name}: a notice on opening");
        let known = known_warnings(&name);
        assert_eq!(told(&s), known, "{name}");
        assert!(
            s.cx.build.unsolved.is_empty(),
            "{name}: unsolved sketches {:?}",
            s.cx.build.unsolved
        );
        assert!(
            s.update_diagnosis().is_none(),
            "{name}: Update Diagnosis opens"
        );
        for sh in &s.cx.build.shapes {
            // Each result by the checker of its kind (sheets, wires and
            // points). An imported mesh has no B-rep to check: its shape is its
            // triangles.
            if sh.is_mesh() {
                continue;
            }
            if let Err(d) = kangal_core::kernel::check_body(&sh.solid) {
                panic!("{name}: check_body {d:?}");
            }
        }
        // Save and reopen: the same solids, the same exact volume, a
        // byte-identical second save.
        let v = exact_volume(&s);
        let saved = s.document_text();
        let mut t = Session::new();
        assert!(t.opened(&saved, None), "{name}: the saved file opens");
        assert_eq!(told(&t), known, "{name} saved");
        assert_eq!(t.cx.build.shapes.len(), s.cx.build.shapes.len(), "{name}");
        assert!(
            (exact_volume(&t) - v).abs() <= 1e-9 * v.max(1.0),
            "{name}: volume {} after a save, {v} before",
            exact_volume(&t)
        );
        // Saved at one and the same time.
        let text = |s: &Session| s.cx.doc.to_json_at(Some("2026-01-01T00:00:00Z"));
        assert_eq!(text(&t), text(&s), "{name}: second save differs");
    }
}

#[test]
fn solving_the_sketches_of_a_saved_part_moves_nothing() {
    // Opening a file solves nothing; entering a sketch does. A sketch whose
    // stored geometry does not satisfy its constraints jumps when the user
    // enters it, and an update after a parameter change uses the solved
    // geometry. Every sketch of a sample must already be solved.
    for (name, text) in samples() {
        let mut s = Session::new();
        assert!(s.opened(&text, None), "{name}");
        for f in &s.cx.doc.state.features {
            let FeatureKind::Sketch(sketch) = &f.kind else {
                continue;
            };
            let mut copy = sketch.clone();
            let solved = kangal_core::constrain::solve(&mut copy, &[]);
            assert!(
                solved.conflicting.is_empty(),
                "{name} {}: conflicting {:?}",
                f.name,
                solved.conflicting
            );
            for (a, b) in sketch.elements.iter().zip(&copy.elements) {
                let (pa, pb) = (format!("{:?}", a.curve), format!("{:?}", b.curve));
                if pa != pb {
                    // Compare numerically: tiny solver noise is allowed.
                    let nums = |t: &str| -> Vec<f64> {
                        t.split(|c: char| !(c.is_ascii_digit() || c == '.' || c == '-' || c == 'e'))
                            .filter_map(|w| w.parse::<f64>().ok())
                            .collect()
                    };
                    let (na, nb) = (nums(&pa), nums(&pb));
                    assert_eq!(na.len(), nb.len(), "{name} {}", f.name);
                    for (x, y) in na.iter().zip(&nb) {
                        assert!(
                            (x - y).abs() < 1e-6,
                            "{name} {}: element {:?} moves on solve: {pa} -> {pb}",
                            f.name,
                            a.id
                        );
                    }
                }
            }
        }
    }
}
