// SPDX-License-Identifier: AGPL-3.0-or-later
//! Every kind of file the program reads, with a byte order mark in front.

use crate::doc::Document;
use crate::test_support::all_features;

/// A file some editor saved with a byte order mark reads like the same
/// file without it, whatever reads it: documents of each kind,
/// recovery records, journals, the stored settings.
#[test]
fn every_reader_takes_a_text_with_a_byte_order_mark() {
    let bom = |t: String| format!("\u{feff}{t}");
    let part = all_features();
    let read = Document::read(&bom(part.to_json_at(None))).expect("a part with a BOM");
    assert_eq!(read.state.features.len(), part.state.features.len());
    assert!(!read.state.features.is_empty());
    let product = Document::new_product("Gearbox".into());
    let read = Document::read(&bom(product.to_json_at(None))).expect("a product with a BOM");
    assert!(read.is_product());
    assert_eq!(read.state.name, "Gearbox");
    let drawing = Document::new_drawing("Bracket".into());
    let read = Document::read(&bom(drawing.to_json_at(None))).expect("a drawing with a BOM");
    assert!(read.drawing().is_some());
    assert_eq!(
        crate::product::format_of(&bom(drawing.to_json_at(None))).as_deref(),
        Some(crate::drawing::FORMAT_NAME)
    );
    assert!(crate::product::identity_of(&bom(product.to_json_at(None))).is_some());
    let mut options = crate::options::Options::default();
    options.field_decimals = 5;
    assert_eq!(
        crate::options::Options::from_json(&bom(options.to_json())),
        options
    );
    let journal = crate::journal::Journal::new();
    assert!(crate::journal::Journal::parse(&bom(journal.text())).is_ok());
    let record = crate::recovery::Record {
        key: String::new(),
        document: "a1".into(),
        name: "Part1".into(),
        location: None,
        file: None,
        kind: crate::recovery::DocKind::Part,
        snapshot: Some(part.to_json_at(None)),
        steps: Vec::new(),
        last_at: None,
        damaged: false,
    };
    let read = crate::recovery::Record::parse(&bom(record.text())).expect("a record");
    assert_eq!(read.name, "Part1");
    assert!(!read.damaged);
}
