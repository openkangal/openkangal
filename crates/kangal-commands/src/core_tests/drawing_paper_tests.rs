// SPDX-License-Identifier: AGPL-3.0-or-later
//! What stands on the paper of a drawing, with the texts of the modules.

use crate::doc::Document;
use crate::drawing_paper::{paper_sheet, Stamp};
use crate::drawing_source::Sources;
use kangal_kernel::draw2d::{Prim, Sheet};
use kangal_vault::State;

fn words(sheet: &Sheet) -> Vec<String> {
    let mut out = Vec::new();
    for s in &sheet.strokes {
        if let Prim::Text { text, .. } = &s.prim {
            out.push(text.clone());
        }
    }
    out
}

fn stamp(state: State) -> Stamp {
    Stamp {
        state,
        revision: "B".into(),
        released: None,
    }
}

#[test]
fn a_released_paper_says_so_in_its_block_and_any_other_across_the_sheet_too() {
    let doc = Document::new_drawing("Plate".into());
    let id = doc.drawing().unwrap().active_sheet;
    let sheet = |s: &Stamp| paper_sheet(&doc, &Sources::default(), id, Some(s), false).unwrap();
    let mut released = stamp(State::Released);
    released.released = Some(("Mia".into(), "2026-12-30".into()));
    let plain = words(&paper_sheet(&doc, &Sources::default(), id, None, false).unwrap());
    let count = |said: &[String], word: &str| said.iter().filter(|w| *w == word).count();
    let said = words(&sheet(&released));
    // More than the plain paper has: the zones of its frame are letters too.
    for word in ["Released", "B", "Mia", "2026-12-30"] {
        assert_eq!(count(&said, word), count(&plain, word) + 1, "{word}");
    }
    let open = sheet(&stamp(State::InWork));
    let said = words(&open);
    assert_eq!(count(&said, "In Work"), 2);
    // The drawing itself is as it was, and a plain one says nothing.
    assert!(doc.state.properties.custom.is_empty());
    assert!(!plain.contains(&"State".to_owned()));
    assert_eq!(released.subject(), "Revision B, Released, 2026-12-30, Mia");
}
