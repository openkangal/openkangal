// SPDX-License-Identifier: AGPL-3.0-or-later
//! Where the design stands among the blocks, and which ways lead round.

use super::*;

const SIZE: Vec2 = egui::vec2(170.0, 60.0);

fn places(all: &[(u32, f32, f32)]) -> Places {
    let one = |(id, x, y): &(u32, f32, f32)| {
        let rect = Rect::from_min_size(egui::pos2(*x, *y), SIZE);
        (NodeId(*id), rect)
    };
    all.iter().map(one).collect()
}

fn ids(all: &[u32]) -> Vec<NodeId> {
    all.iter().map(|n| NodeId(*n)).collect()
}

/// Two variables, two results and a search that changes the first variable.
fn way() -> WayRound {
    WayRound {
        designs: vec![DesignBlock {
            lines: vec!["Bracket".into(), "Static.1".into()],
            variables: ids(&[1, 2]),
            results: ids(&[3, 4]),
        }],
        tried: vec![(NodeId(5), NodeId(1))],
    }
}

fn is_clear(rect: Rect, places: &Places) -> bool {
    places.values().all(|b| !b.intersects(rect))
}

#[test]
fn the_design_stands_between_variables_and_results() {
    let mut at = places(&[
        (1, 0.0, 0.0),
        (2, 0.0, 100.0),
        (3, 500.0, 0.0),
        (4, 500.0, 100.0),
    ]);
    let hub = hubs(&way(), &at).remove(0);
    assert!(hub.rect.left() > 170.0 && hub.rect.right() < 500.0);
    assert!((hub.rect.center().y - 80.0).abs() < 1.0, "{:?}", hub.rect);
    // A block in that place is gone round.
    at.insert(NodeId(9), hub.rect);
    let other = hubs(&way(), &at).remove(0);
    assert!(other.rect.left() > 170.0 && other.rect.right() < 500.0);
    assert!(is_clear(other.rect, &at));
}

#[test]
fn without_room_between_it_stands_under_all() {
    // The results left of the variables, as with a rule that feeds back.
    let at = places(&[
        (1, 500.0, 0.0),
        (2, 500.0, 100.0),
        (3, 0.0, 0.0),
        (4, 0.0, 100.0),
    ]);
    let hub = hubs(&way(), &at).remove(0);
    assert!(hub.rect.top() > 160.0, "{:?}", hub.rect);
    // Two designs do not cover each other.
    let mut two = way();
    two.designs.push(two.designs[0].clone());
    let both = hubs(&two, &at);
    assert!(is_clear(both[1].rect, &at));
    assert!(!both[0].rect.intersects(both[1].rect));
}

#[test]
fn ways_lead_from_each_variable_through_the_design_and_back() {
    let at = places(&[
        (1, 0.0, 0.0),
        (2, 0.0, 100.0),
        (3, 500.0, 0.0),
        (4, 500.0, 100.0),
        (5, 900.0, 0.0),
    ]);
    let way = way();
    let hubs = hubs(&way, &at);
    let all = ways(&way, &hubs, &at);
    let keys: Vec<Start> = all.iter().map(|w| w.0.clone()).collect();
    let [one, two] = [1, 2].map(|n| Start::Variable(NodeId(n)));
    let through = Start::Design(0);
    let back = Start::Search(NodeId(5));
    assert_eq!(keys, [one, two, through.clone(), through, back]);
    // Out on the right, in on the left.
    for (_, [from, to]) in &all {
        let edge = |on: BoxId| match on == box_of(0) {
            true => hubs[0].rect,
            false => at[&NodeId(on as u32)],
        };
        assert_eq!(from.at.x, edge(from.on).right());
        assert_eq!(to.at.x, edge(to.on).left());
    }
    assert!(
        all[4].1[1].at.x < all[4].1[0].at.x,
        "the last one runs back"
    );
}

#[test]
fn many_studies_are_counted() {
    let many: Vec<String> = (1..=9).map(|n| format!("Case.{n}")).collect();
    let shown = cut(&many);
    assert_eq!(shown.len(), LINES);
    assert_eq!(shown.last().map(String::as_str), Some("+ 5"));
    assert_eq!(cut(&many[..LINES]), many[..LINES]);
}
