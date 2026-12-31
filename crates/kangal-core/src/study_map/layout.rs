// SPDX-License-Identifier: AGPL-3.0-or-later
//! How large the cards of the study map are, in units of the map, and where
//! they stand when they are arranged by their links, givers at the left
//! (docs/design/study-map.md). The window draws them so; who works without
//! one can put a card where it covers no other.

use super::{Card, MapEdit, SourceCard, Step, StepState, StudyMap, PICTURE_SIZE};
use crate::analysis::ItemId;
use kangal_artisan::columns::columns;
use std::collections::BTreeMap;

pub const WIDTH: f32 = 236.0;
/// The card of what studies are computed on.
pub const SOURCE_WIDTH: f32 = 190.0;
pub const HEADER: f32 = 30.0;
pub const ROW: f32 = 21.0;
/// A line of small text: a reason or a figure.
pub const LINE: f32 = 17.0;
/// The reason of what is missing, on so many lines.
pub const REASON_LINES: usize = 2;
pub const BUTTONS: f32 = 30.0;
pub const PAD: f32 = 8.0;
/// Between two cards.
pub const GAP: [f32; 2] = [120.0, 40.0];

/// Has it results to show?
pub fn is_done(card: &Card) -> bool {
    let last = card.steps.last();
    last.is_some_and(|s| s.step == Step::Results && s.state == StepState::Done)
}

pub fn picture_height() -> f32 {
    let [w, h] = PICTURE_SIZE.map(|n| n as f32);
    (WIDTH - 2.0 * PAD) * h / w
}

/// The height of what stands between the steps and the buttons.
fn below(card: &Card) -> f32 {
    if is_done(card) {
        picture_height() + PAD + LINE * card.figures.len() as f32
    } else if card.reason.is_some() {
        LINE * REASON_LINES as f32
    } else {
        0.0
    }
}

pub fn card_size(card: &Card) -> [f32; 2] {
    let steps = ROW * card.steps.len() as f32;
    [WIDTH, HEADER + steps + below(card) + BUTTONS + PAD]
}

/// A source card with `rows` rows.
pub fn source_size(rows: usize) -> [f32; 2] {
    [SOURCE_WIDTH, HEADER + ROW * rows as f32 + PAD]
}

/// All cards by their links, whatever the user did, but for a source card
/// that was not put on the map: the upper left corner of each.
pub fn arranged(map: &StudyMap) -> BTreeMap<ItemId, [f32; 2]> {
    let placed = |s: &SourceCard| Some((s.id?, s.rows.len()));
    let sources = map.sources.iter().filter_map(placed);
    let sources = sources.map(|(id, rows)| (id, source_size(rows)));
    let cards = map.cards.iter().map(|c| (c.id, card_size(c)));
    let sizes: Vec<_> = sources.chain(cards).collect();
    // What comes back does not put its study behind the one it goes on to.
    let ahead = map.wires.iter().filter(|w| !w.back);
    let mut links: Vec<_> = ahead.map(|w| (w.from, w.to)).collect();
    for card in &map.sources {
        let studies = card.rows.iter().flat_map(|r| &r.studies);
        links.extend(studies.filter_map(|to| Some((card.id?, *to))));
    }
    links.sort_unstable();
    links.dedup();
    columns(&sizes, &links, GAP)
}

/// The edit that arranges the cards.
pub fn arrangement(map: &StudyMap) -> MapEdit {
    let places = arranged(map).into_iter();
    MapEdit::Move(places.map(|(id, at)| (id, at.map(f64::from))).collect())
}
