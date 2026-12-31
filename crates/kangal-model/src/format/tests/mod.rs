// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tests of the format description: the readers, the specification and the
//! schema files.

mod validator;
mod walk;

use super::*;
use crate::doc::Document;
use crate::test_support::{all_features, schema_errors};
use std::collections::BTreeSet;

fn all_features_json() -> Value {
    serde_json::from_str(&all_features().to_json_at(Some("2026-11-17T10:00:00Z"))).unwrap()
}

#[test]
fn the_all_features_document_survives_a_round_trip() {
    let doc = all_features();
    let back = Document::from_json(&doc.to_json_at(None)).unwrap();
    assert_eq!(back.state, doc.state);
    assert_eq!(back.meta.revision, doc.meta.revision);
    assert_eq!(back.meta.id, doc.meta.id);
}

/// The version a specification names (in its title and in the envelope
/// row) is the constant of the code, for all three file formats.
#[cfg(not(target_arch = "wasm32"))]
#[test]
fn the_specifications_name_the_version_of_the_code() {
    let formats = [
        ("kpart.md", crate::doc::FORMAT_VERSION, reference_markdown()),
        (
            "kproduct.md",
            crate::product::FORMAT_VERSION,
            crate::product_format::reference_markdown(),
        ),
        (
            "kdraw.md",
            crate::drawing::FORMAT_VERSION,
            crate::drawing_format::reference_markdown(),
        ),
        (
            "kanalysis.md",
            crate::analysis::FORMAT_VERSION,
            crate::analysis_format::reference_markdown(),
        ),
        (
            "kgraph.md",
            crate::design_loop::FORMAT_VERSION,
            crate::graph_format::reference_markdown(),
        ),
    ];
    for (file, version, reference) in formats {
        assert!(
            reference.contains(&format!("describes version {version}")),
            "{file}: the envelope row does not say version {version}"
        );
        let text = std::fs::read_to_string(doc_path(file))
            .unwrap()
            .replace("\r\n", "\n");
        assert!(
            text.contains(&format!("**format version {version}**")),
            "{file}: the title does not say version {version}"
        );
        // The generated splice puts the right number in whatever is there.
        let stale = text.replace(
            &format!("**format version {version}**"),
            "**format version 1**",
        );
        let fixed = splice_reference_with(&stale, &reference).unwrap();
        assert!(fixed.contains(&format!("**format version {version}**")));
    }
}

#[cfg(not(target_arch = "wasm32"))]
fn doc_path(name: &str) -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../docs/format")
        .join(name)
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn the_field_reference_of_the_specification_is_up_to_date() {
    let path = doc_path("kpart.md");
    let stored = std::fs::read_to_string(&path)
        .unwrap_or_default()
        .replace("\r\n", "\n");
    let wanted = splice_reference(&stored).unwrap_or_else(|| {
        panic!("docs/format/kpart.md lacks the markers {BEGIN_MARK} / {END_MARK}")
    });
    if std::env::var_os("UPDATE_FORMAT_DOC").is_some() {
        std::fs::write(&path, &wanted).expect("docs/format/kpart.md can be written");
        return;
    }
    assert!(
            stored == wanted,
            "the field reference in docs/format/kpart.md is not what the description in format/types/ \
             generates; run UPDATE_FORMAT_DOC=1 cargo test -p kangal-model format:: and commit the file"
        );
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn the_schema_file_is_up_to_date() {
    let path = doc_path("kpart.schema.json");
    let text = schema_text();
    if std::env::var_os("UPDATE_FORMAT_DOC").is_some() {
        std::fs::write(&path, &text).expect("the schema can be written");
        return;
    }
    let stored = std::fs::read_to_string(&path)
        .unwrap_or_default()
        .replace("\r\n", "\n");
    assert!(
        stored == text,
        "docs/format/kpart.schema.json is not what format/ generates; run \
             UPDATE_FORMAT_DOC=1 cargo test -p kangal-model format:: and commit the file"
    );
}

#[test]
fn the_file_type_constants_are_the_ones_the_specification_names() {
    assert!(SPEC_MD.contains(MEDIA_TYPE));
    assert!(SPEC_MD.contains(UTI));
    assert!(SPEC_MD.contains(&format!(".{EXTENSION}")));
    assert_eq!(FORMAT_NAME, "kpart");
}
