// SPDX-License-Identifier: AGPL-3.0-or-later
//! A program built without some of its workbenches (docs/DEVELOPING.md,
//! "Small builds") opens every saved document, keeps what it cannot edit and
//! saves it again. Run it with a small set of workbenches, for example
//! `cargo test -p kangal-commands --no-default-features --test small_build`;
//! it passes with all of them too.

use kangal_core::doc::Document;
use kangal_core::registry::registry;
use kangal_core::session::Session;
use kangal_core::workbench::{workbench, WorkbenchId};

kangal_commands::install_for_tests!();

fn samples() -> Vec<(String, String)> {
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../kangal-core/tests/samples");
    let mut files: Vec<_> = std::fs::read_dir(dir)
        .expect("the samples")
        .map(|f| f.unwrap().path())
        .filter(|p| p.extension().is_some_and(|e| e == "kpart"))
        .collect();
    files.sort();
    files
        .into_iter()
        .map(|p| {
            let text = std::fs::read_to_string(&p).unwrap();
            (p.file_name().unwrap().to_string_lossy().into_owned(), text)
        })
        .collect()
}

#[test]
fn every_workbench_a_document_asks_for_is_there() {
    for id in [
        WorkbenchId::PartDesign,
        WorkbenchId::Sketcher,
        WorkbenchId::Assembly,
        WorkbenchId::Drafting,
        WorkbenchId::Analysis,
    ] {
        for group in workbench(id).groups() {
            for c in group.commands {
                assert!(registry().command(c).is_some(), "{}: {c}", group.name);
            }
        }
    }
}

#[test]
fn every_saved_document_opens_and_saves_with_all_its_features() {
    for (name, text) in samples() {
        let mut s = Session::new();
        assert!(s.opened(&text, None), "{name} does not open");
        // Two samples have a feature that changes nothing: a warning, which `sample_parts` checks.
        assert!(!s.cx.build.any_failed(), "{name}: {:?}", s.cx.build.errors);
        let state = s.cx.doc.state.clone();
        // A double click opens the dialog of the feature, or selects it.
        for f in &state.features {
            s.activate(f.id);
            s.cancel();
        }
        let saved = s.cx.doc.to_json_at(None);
        let back = Document::from_json(&saved).unwrap();
        assert_eq!(back.state.features.len(), state.features.len(), "{name}");
        for (a, b) in back.state.features.iter().zip(&state.features) {
            assert_eq!(a.kind, b.kind, "{name}: {}", b.name);
        }
    }
}
