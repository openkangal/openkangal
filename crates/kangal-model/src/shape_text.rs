// SPDX-License-Identifier: AGPL-3.0-or-later
//! What decides the shape of a part, as text (docs/design/analysis-document.md,
//! "States").

use crate::doc::Document;

/// Its features and parameters without what only the tree and the view show: a
/// body that is hidden, painted or renamed is the same body.
///
/// Decision: beside `drawing::source_text`, which drawings keep in their files
/// and which holds names and what is hidden.
pub fn shape_text(doc: &Document) -> String {
    let s = &doc.state;
    let own = s.features.iter();
    let own: Vec<_> = own
        .map(|f| (f.id, &f.kind, f.deactivated, &f.extra))
        .collect();
    let mut text = serde_json::to_string(&own).unwrap_or_default();
    text += &serde_json::to_string(&s.parameters).unwrap_or_default();
    text + &play_text(doc)
}

/// The play all holes are cut with, which no feature holds; nothing for a part
/// without one, so that what was stored of it before still holds.
pub(crate) fn play_text(doc: &Document) -> String {
    let play = doc.state.hole_rules.play.filter(|p| *p != 0.0);
    play.map_or_else(String::new, |p| format!(" play {p}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::drawing::source_text;

    #[test]
    fn the_play_of_the_holes_is_a_part_of_the_shape() {
        let mut doc = Document::new();
        let before = [shape_text(&doc), source_text(&doc)];
        doc.state.hole_rules.play = Some(0.3);
        let after = [shape_text(&doc), source_text(&doc)];
        assert!(before[0] != after[0] && before[1] != after[1]);
        doc.state.hole_rules.play = Some(0.0);
        assert_eq!([shape_text(&doc), source_text(&doc)], before);
    }
}
