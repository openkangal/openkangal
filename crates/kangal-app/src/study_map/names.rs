// SPDX-License-Identifier: AGPL-3.0-or-later
//! The names of results on the wires of the map: each stands on its wire where no
//! card covers it, on more lines where the way between two cards is narrow
//! (docs/design/canvas-wires.md).

use eframe::egui::{pos2, vec2, Align2, Color32, FontId, Galley, Painter, Pos2, Rect, Vec2};
use std::sync::Arc;

/// A piece of wire this long, in pixels, has room for a name.
const NAMED: f32 = 120.0;
/// A name is tried on one line, then no wider than this, in units of the map.
const NARROWER: [f32; 3] = [f32::INFINITY, 100.0, 60.0];
/// Where on a level piece of the wire a name is tried, its middle first.
const ALONG: [f32; 7] = [0.5, 0.35, 0.65, 0.2, 0.8, 0.1, 0.9];
/// The ground of a name reaches so far over its words.
const GROUND: Vec2 = vec2(5.0, 2.0);

/// The names; one place holds each once.
#[derive(Default)]
pub(super) struct Names(Vec<Name>);

struct Name {
    /// Points on the wire, the best one first.
    places: Vec<Pos2>,
    names: Vec<&'static str>,
    colour: Color32,
}

/// Where the name of a wire has room to stand on: the middle of its longest
/// level piece, or over the highest place of a wire of short ones, so that it
/// hides no step.
fn name_place(points: &[Pos2]) -> Option<Pos2> {
    let level = points.windows(2).filter(|p| p[0].y == p[1].y);
    let long = |p: &[Pos2]| (p[1].x - p[0].x).abs();
    let longest = level.max_by(|a, b| long(a).total_cmp(&long(b)))?;
    match long(longest) >= NAMED {
        true => Some(longest[0].lerp(longest[1], 0.5)),
        false => {
            let middle = points[0].lerp(*points.last()?, 0.5);
            let top = points.iter().map(|p| p.y).fold(f32::INFINITY, f32::min);
            Some(pos2(middle.x, top))
        }
    }
}

/// [`name_place`], then others on the wire, those on its longest pieces first.
fn places(points: &[Pos2]) -> Vec<Pos2> {
    let Some(best) = name_place(points) else {
        return Vec::new();
    };
    let mut level: Vec<&[Pos2]> = points.windows(2).filter(|p| p[0].y == p[1].y).collect();
    let long = |p: &[Pos2]| (p[1].x - p[0].x).abs();
    level.sort_by(|a, b| long(b).total_cmp(&long(a)));
    let along = |p: &[Pos2]| ALONG.map(|t| p[0].lerp(p[1], t));
    let others = level.into_iter().flat_map(along);
    std::iter::once(best).chain(others).collect()
}

/// Where words of `size` stand at one of `places`, over the wire or else under
/// it, `gap` from it, clear of all `taken`.
fn free(places: &[Pos2], size: Vec2, gap: f32, taken: &[Rect]) -> Option<Rect> {
    let both = |at: &Pos2| {
        [
            Align2::CENTER_BOTTOM.anchor_size(*at - vec2(0.0, gap), size),
            Align2::CENTER_TOP.anchor_size(*at + vec2(0.0, gap), size),
        ]
    };
    let is_free = |r: &Rect| {
        let own = r.expand2(GROUND);
        !taken.iter().any(|t| t.intersects(own))
    };
    places.iter().flat_map(both).find(is_free)
}

impl Names {
    pub fn add(&mut self, points: &[Pos2], name: &'static str, colour: Color32) {
        let places = places(points);
        let Some(at) = places.first() else {
            return;
        };
        match (self.0.iter_mut()).find(|n| n.places[0].distance(*at) < 2.0) {
            Some(there) if there.names.contains(&name) => {}
            Some(there) => there.names.push(name),
            None => self.0.push(Name {
                places,
                names: vec![name],
                colour,
            }),
        }
    }

    /// Paints them beside the `cards`, on a ground of their own. One that has no
    /// free place on its wire stands over the cards, not behind them.
    pub fn paint(&self, painter: &Painter, zoom: f32, cards: &[Rect], ground: Color32) {
        let mut taken = cards.to_vec();
        // Clear of the line and of an arrow on it.
        let gap = 7.0 * zoom.max(0.6) + 2.0;
        let font = FontId::proportional((13.0 * zoom).max(10.0));
        for name in &self.0 {
            let text = name.names.join(", ");
            let laid = |width: f32| -> Arc<Galley> {
                painter.layout(text.clone(), font.clone(), name.colour, width * zoom)
            };
            let found = NARROWER.iter().find_map(|width| {
                let galley = laid(*width);
                let place = free(&name.places, galley.size(), gap, &taken)?;
                Some((galley, place))
            });
            let (galley, place) = found.unwrap_or_else(|| {
                let galley = laid(f32::INFINITY);
                let foot = name.places[0] - vec2(0.0, gap);
                let place = Align2::CENTER_BOTTOM.anchor_size(foot, galley.size());
                (galley, place)
            });
            painter.rect_filled(place.expand2(GROUND), 3.0, ground);
            painter.galley(place.min, galley, name.colour);
            taken.push(place);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_stands_over_its_wire_and_hides_no_step() {
        let step = [
            pos2(0.0, 0.0),
            pos2(40.0, 0.0),
            pos2(40.0, 60.0),
            pos2(80.0, 60.0),
        ];
        assert_eq!(name_place(&step), Some(pos2(40.0, 0.0)));
        let round = [
            pos2(0.0, 0.0),
            pos2(9.0, 0.0),
            pos2(9.0, -50.0),
            pos2(-291.0, -50.0),
        ];
        assert_eq!(name_place(&round), Some(pos2(-141.0, -50.0)));
        assert_eq!(name_place(&[]), None);
        assert!(places(&[]).is_empty());
    }

    #[test]
    fn a_name_goes_where_no_card_covers_it() {
        let wire = [pos2(0.0, 0.0), pos2(400.0, 0.0)];
        let size = vec2(60.0, 12.0);
        let card = |x: f32, y: f32| Rect::from_min_size(pos2(x, y), vec2(100.0, 200.0));
        let own = places(&wire);
        // Nothing in the way: over the middle.
        let first = free(&own, size, 5.0, &[]).unwrap();
        assert_eq!(first.center().x, 200.0);
        assert!(first.bottom() < 0.0);
        // A card over the middle of the wire: under it.
        let under = free(&own, size, 5.0, &[card(150.0, -200.0)]).unwrap();
        assert!(under.top() > 0.0);
        // One across the wire: beside it.
        let across = card(150.0, -100.0);
        let beside = free(&own, size, 5.0, &[across]).unwrap();
        assert!(!across.intersects(beside));
        // No room between cards for so wide a name.
        let all = [card(-90.0, -100.0), card(50.0, -100.0)];
        assert_eq!(free(&places(&wire[..1]), size, 5.0, &all), None);
        let short = [pos2(10.0, 0.0), pos2(50.0, 0.0)];
        assert_eq!(free(&places(&short), size, 5.0, &all), None);
        assert!(free(&places(&short), vec2(24.0, 24.0), 5.0, &all).is_some());
    }
}
