// SPDX-License-Identifier: AGPL-3.0-or-later
//! Where the cards stand on the page, in units of the map: where the user put
//! them, or by their links, givers at the left. How large they are and how
//! they are arranged says `kangal_core::study_map::layout`.

use crate::app::node_canvas::BoxId;
use eframe::egui::{pos2, vec2, Pos2, Rect, Vec2};
use kangal_core::study_map::layout::{self as cards, card_size, GAP};
pub(super) use kangal_core::study_map::layout::{
    is_done, picture_height, BUTTONS, HEADER, LINE, PAD, REASON_LINES, ROW,
};
use kangal_core::study_map::{Card, SourceCard, Step, StudyMap};
use std::collections::BTreeMap;

/// Where each box stands, in units of the map.
pub(super) type Places = BTreeMap<BoxId, Rect>;

/// The source card that was not put on the map, among the boxes; ids count
/// up from 1.
pub(super) const UNPLACED: BoxId = BoxId::MAX;

fn rect(card: &Card, at: Pos2) -> Rect {
    Rect::from_min_size(at, card_size(card).into())
}

/// The box of a source card.
pub(super) fn source_key(card: &SourceCard) -> BoxId {
    card.id.unwrap_or(UNPLACED)
}

/// A source card with `rows` rows.
pub(super) fn source_size(rows: usize) -> Vec2 {
    cards::source_size(rows).into()
}

fn placed(at: [f64; 2]) -> Pos2 {
    pos2(at[0] as f32, at[1] as f32)
}

/// Where each card stands: the user's place, or its place by the links, moved
/// down until it covers none; what was not put on the map left of all.
pub(super) fn places(map: &StudyMap) -> Places {
    let by_links = cards::arranged(map);
    let own = |c: &Card| Some((c.id, rect(c, placed(c.place?))));
    let source = |s: &SourceCard| {
        let at = Rect::from_min_size(placed(s.place?), source_size(s.rows.len()));
        Some((source_key(s), at))
    };
    let sources = map.sources.iter().filter_map(source);
    let mut out: Places = map.cards.iter().filter_map(own).collect();
    out.extend(sources);
    for card in map.cards.iter().filter(|c| c.place.is_none()) {
        let Some(at) = by_links.get(&card.id) else {
            continue;
        };
        let mut at = rect(card, (*at).into());
        // It goes down past each of the others once at most.
        for _ in 0..out.len() {
            let Some(other) = out.values().find(|r| r.intersects(at)) else {
                break;
            };
            at = at.translate(vec2(0.0, other.bottom() + GAP[1] - at.top()));
        }
        out.insert(card.id, at);
    }
    for card in map.sources.iter().filter(|s| s.place.is_none()) {
        let at = left_of(&out, source_size(card.rows.len()));
        out.insert(source_key(card), at);
    }
    out
}

/// A free place for a box of `size` left of all others, so that what leaves
/// it runs to the right.
pub(super) fn left_of(boxes: &Places, size: Vec2) -> Rect {
    let all = boxes.values().copied().reduce(Rect::union);
    let at = all.map_or(Pos2::ZERO, |all| {
        pos2(all.left() - GAP[0] - size.x, all.top())
    });
    Rect::from_min_size(at, size)
}

/// The source card nobody put on the map, when it was not there `before` or
/// now stands elsewhere: it makes way for the others and may leave the page.
pub(super) fn moved_source(before: &Places, now: &Places) -> Option<BoxId> {
    let here = now.get(&UNPLACED)?;
    (before.get(&UNPLACED) != Some(here)).then_some(UNPLACED)
}

/// The middle of the row of `step`, below the top of a card.
pub(super) fn row_at(card: &Card, step: Step) -> Option<f32> {
    let row = card.steps.iter().position(|s| s.step == step)?;
    Some(HEADER + ROW * (row as f32 + 0.5))
}

#[cfg(test)]
mod tests {
    use super::*;
    use kangal_core::analysis::ItemId;
    use kangal_core::study_map::layout::SOURCE_WIDTH;
    use kangal_core::study_map::Wire;

    fn card(id: ItemId, place: Option<[f64; 2]>) -> Card {
        Card {
            id,
            name: format!("Study.{id}"),
            icon: "ana_case_static",
            place,
            current: false,
            steps: Vec::new(),
            reason: None,
            computable: false,
            figures: Vec::new(),
        }
    }

    fn result(from: ItemId, to: ItemId) -> Wire {
        Wire {
            back: false,
            from,
            to,
            what: "solution",
            name: "",
            ready: true,
        }
    }

    #[test]
    fn a_study_stands_right_of_what_goes_into_it() {
        let map = StudyMap {
            cards: vec![card(1, None), card(2, None), card(3, None)],
            sources: Vec::new(),
            wires: vec![result(3, 1), result(2, 3)],
        };
        let at = places(&map);
        assert!(at[&2].right() < at[&3].left() && at[&3].right() < at[&1].left());
    }

    #[test]
    fn cards_without_a_place_cover_none() {
        let map = StudyMap {
            cards: vec![card(1, Some([10.0, 10.0])), card(2, None), card(3, None)],
            sources: Vec::new(),
            wires: Vec::new(),
        };
        let at = places(&map);
        assert_eq!(at[&1].min, pos2(10.0, 10.0));
        assert!(!at[&1].intersects(at[&2]) && !at[&2].intersects(at[&3]));
        assert!(!at[&1].intersects(at[&3]));
    }

    #[test]
    fn cards_find_a_place_beside_one_that_is_anywhere() {
        for far in [1.0e9, -1.0e9, 1.0e300, f64::INFINITY, f64::NAN] {
            for place in [[0.0, far], [far, 0.0], [far, far]] {
                let map = StudyMap {
                    cards: vec![card(1, Some(place)), card(2, None), card(3, None)],
                    sources: Vec::new(),
                    wires: Vec::new(),
                };
                let at = places(&map);
                assert_eq!(at.len(), 3, "{place:?}");
                assert!(!at[&2].intersects(at[&3]), "{place:?}");
            }
        }
    }

    fn source(id: Option<ItemId>, place: Option<[f64; 2]>, studies: Vec<ItemId>) -> SourceCard {
        let row = kangal_core::study_map::Source {
            base: kangal_core::analysis::Base::Geometry,
            step: Step::Geometry,
            name: "",
            text: String::new(),
            studies,
        };
        SourceCard {
            id,
            place,
            rows: vec![row],
        }
    }

    #[test]
    fn a_source_stands_left_of_what_it_feeds() {
        let map = StudyMap {
            cards: vec![card(1, None), card(2, None)],
            sources: vec![
                source(None, None, vec![2]),
                source(Some(9), Some([500.0, 900.0]), vec![1]),
            ],
            wires: Vec::new(),
        };
        let at = cards::arranged(&map);
        assert!(at[&9][0] + SOURCE_WIDTH < at[&1][0]);
        let at = places(&map);
        assert_eq!(at[&9].min, pos2(500.0, 900.0), "where it was put");
        let others = at.iter().filter(|(id, _)| **id != UNPLACED);
        assert!(others
            .map(|o| o.1)
            .all(|r| at[&UNPLACED].right() < r.left()));
    }

    #[test]
    fn a_source_nobody_put_there_is_told_when_it_comes_and_when_it_moves() {
        let map = |x: f64, sources| {
            places(&StudyMap {
                cards: vec![card(1, Some([x, 0.0]))],
                sources,
                wires: Vec::new(),
            })
        };
        let with = |x| map(x, vec![source(None, None, vec![1])]);
        assert_eq!(moved_source(&map(0.0, vec![]), &with(0.0)), Some(UNPLACED));
        assert_eq!(moved_source(&with(0.0), &with(0.0)), None);
        assert_eq!(moved_source(&with(0.0), &with(-300.0)), Some(UNPLACED));
        assert_eq!(moved_source(&with(0.0), &map(0.0, vec![])), None);
        let own = source(Some(9), Some([-900.0, 0.0]), vec![1]);
        assert_eq!(moved_source(&map(0.0, vec![]), &map(0.0, vec![own])), None);
    }
}
