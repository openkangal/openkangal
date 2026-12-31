// SPDX-License-Identifier: AGPL-3.0-or-later
//! The sample products, drawings, analyses and design graphs
//! (`tests/samples/`), all of the version this program writes: each opens and
//! is saved as it was. (Parts: `kangal-commands`, `core_tests/samples_tests.rs`.)

use crate::doc::Document;
use serde_json::Value;

const FORMATS: [(&str, u32); 4] = [
    (crate::product::FORMAT_NAME, crate::product::FORMAT_VERSION),
    (crate::drawing::FORMAT_NAME, crate::drawing::FORMAT_VERSION),
    (
        crate::analysis::FORMAT_NAME,
        crate::analysis::FORMAT_VERSION,
    ),
    (
        crate::design_loop::FORMAT_NAME,
        crate::design_loop::FORMAT_VERSION,
    ),
];

fn dir() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/samples")
}

#[test]
fn every_sample_opens_and_is_saved_as_it_was() {
    let mut read = std::collections::BTreeSet::new();
    for entry in std::fs::read_dir(dir()).unwrap() {
        let path = entry.unwrap().path();
        let ending = path.extension().and_then(|e| e.to_str()).unwrap_or("");
        let Some((format, version)) = FORMATS.into_iter().find(|f| f.0 == ending) else {
            continue;
        };
        let name = path.display();
        let text = std::fs::read_to_string(&path).unwrap();
        let file: Value = serde_json::from_str(&text).unwrap();
        assert_eq!(file["format"], format, "{name}");
        assert_eq!(file["version"], version, "{name}");
        let doc = Document::read(&text).unwrap_or_else(|e| panic!("{name}: {e:?}"));
        let saved = doc.to_json_at(None);
        let back = Document::read(&saved).unwrap_or_else(|e| panic!("{name} saved: {e:?}"));
        assert_eq!(back.state, doc.state, "{name}");
        read.insert(format);
    }
    assert_eq!(
        read.len(),
        FORMATS.len(),
        "one sample of each kind at least"
    );
}

/// A design graph keeps its blocks, the wire back, the names of the documents
/// it works with and the rounds that were run.
#[test]
fn a_design_graph_is_read_whole() {
    use crate::design_loop::engine::End;
    use crate::design_loop::{DimensionRef, StudyRef};
    let text = std::fs::read_to_string(dir().join("graph.kgraph")).unwrap();
    let doc = Document::read(&text).unwrap();
    let own = doc.design_loop().unwrap();
    assert_eq!(own.documents[0].name, "Plate check");
    let nodes = &own.graph.blocks.graph.nodes;
    assert_eq!((nodes.len(), own.graph.blocks.graph.wires.len()), (6, 5));
    let text = |node: usize, name: &str| match &nodes[node].options[name] {
        kangal_artisan::Value::Text(t) => t.as_str(),
        other => panic!("{name}: {other:?}"),
    };
    let of = DimensionRef::parse(text(0, "of")).unwrap();
    assert_eq!(of.to_string(), text(0, "of"));
    let study = StudyRef::parse(text(1, "study")).unwrap();
    assert_eq!((&study.document, study.study), (&own.documents[0].id, 3));
    let back = &own.graph.feedback[0];
    assert_eq!((back.from.node.0, back.to.node.0), (4, 1));
    let stress: Vec<_> = (own.history.series().iter())
        .map(|r| r.number(&own.graph.blocks.graph.wires[0].from))
        .collect();
    assert_eq!(stress, [Some(125.0), Some(80.0)]);
    assert_eq!(own.history.end, Some(End::Holds));
    assert_eq!(own.history.designs.len(), 2);
    assert_eq!(own.same.sources, [70, 77]);
}
