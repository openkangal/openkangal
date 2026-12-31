// SPDX-License-Identifier: AGPL-3.0-or-later
//! Several holes of one feature by clicks (docs/design/hole-extras.md §1):
//! the holes beside the first one, each a point of the feature's positioning
//! sketch. A point keeps its number for good, so what later features took of a
//! hole stays with it when others go.

use crate::hole::point_of;
use crate::sketch::{ElementId, ElementRole, Sketch, SketchEntity};
use glam::DVec2;

/// Numbers of holes that have no point yet, for the preview.
const NEW: u32 = 1_000_000;

/// The holes beside the first one.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct HolePlaces {
    /// Clicks add and remove holes.
    pub on: bool,
    /// The point each has in the sketch, none before OK, and where it is.
    others: Vec<(Option<ElementId>, DVec2)>,
}

impl HolePlaces {
    /// The points of `sketch` beside the first one; `all`: there is a hole at
    /// each. Kept also when there is none, so that a switch turned on and off
    /// loses no point.
    pub fn of(sketch: Option<&Sketch>, all: bool) -> HolePlaces {
        let points = sketch.filter(|s| point_of(s).is_some());
        let others = points
            .map(|s| crate::hole::points_of(s, true))
            .unwrap_or_default();
        let others: Vec<_> = others
            .into_iter()
            .skip(1)
            .map(|(id, p)| (Some(id), p))
            .collect();
        HolePlaces {
            on: all && points.is_some(),
            others,
        }
    }

    pub fn count(&self) -> usize {
        1 + self.others.len()
    }

    /// What the tool is made at beside the first place.
    pub fn numbered(&self) -> Vec<(ElementId, DVec2)> {
        let number = |(i, (id, p)): (usize, &(Option<ElementId>, DVec2))| {
            (id.unwrap_or(ElementId(NEW + i as u32)), *p)
        };
        self.others.iter().enumerate().map(number).collect()
    }

    /// A click at `p`: a hole of radius `r` round it goes, else one comes. The
    /// new first place, when that one goes and another takes over.
    pub fn click(&mut self, first: DVec2, p: DVec2, r: f64) -> Option<DVec2> {
        if first.distance(p) < r {
            // The last hole stays: a feature without one is nothing.
            return (!self.others.is_empty()).then(|| self.others.remove(0).1);
        }
        match self.others.iter().position(|o| o.1.distance(p) < r) {
            Some(i) => {
                self.others.remove(i);
            }
            None => self.others.push((None, p)),
        }
        None
    }

    /// Writes the holes into the positioning `sketch`: a point for each new
    /// one, none for those that went.
    pub fn write(&self, sketch: &mut Sketch) {
        if !self.on {
            return;
        }
        let first = point_of(sketch).map(|p| p.0);
        let gone: Vec<ElementId> = sketch
            .elements
            .iter()
            .filter(|e| matches!(e.curve, SketchEntity::Point { .. }))
            .filter(|e| e.role == ElementRole::Standard && Some(e.id) != first)
            .map(|e| e.id)
            .filter(|id| !self.others.iter().any(|o| o.0 == Some(*id)))
            .collect();
        for id in gone {
            sketch.remove(id);
        }
        for (id, p) in &self.others {
            if id.is_none() {
                sketch.add(SketchEntity::Point { p: *p });
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::doc::FeatureId;
    use crate::sketch::Support;

    #[test]
    fn clicks_add_and_remove_holes_whose_numbers_are_not_used_again() {
        let p = DVec2::new;
        let mut sketch = Sketch::new(Support::Plane(FeatureId(1)));
        sketch.add(SketchEntity::Point { p: p(0.0, 0.0) });
        let mut places = HolePlaces {
            on: true,
            ..HolePlaces::default()
        };
        for x in [20.0, 40.0] {
            assert_eq!(places.click(p(0.0, 0.0), p(x, 0.0), 5.0), None);
        }
        assert_eq!(places.count(), 3);
        places.write(&mut sketch);
        let mut places = HolePlaces::of(Some(&sketch), true);
        assert_eq!(places.count(), 3);
        // The one at 40 goes, one at 60 comes: it has a number of its own.
        let old = places.numbered()[1].0;
        places.click(p(0.0, 0.0), p(41.0, 1.0), 5.0);
        places.click(p(0.0, 0.0), p(60.0, 0.0), 5.0);
        places.write(&mut sketch);
        let now = HolePlaces::of(Some(&sketch), true).numbered();
        assert_eq!(now.len(), 2);
        assert!(now[1].0 > old && now[1].1 == p(60.0, 0.0));
        // The first one goes: the next takes its place.
        assert_eq!(
            places.click(p(0.0, 0.0), p(1.0, 0.0), 5.0),
            Some(p(20.0, 0.0))
        );
        assert_eq!(places.count(), 2);
    }
}
