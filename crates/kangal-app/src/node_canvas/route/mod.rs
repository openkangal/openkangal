// SPDX-License-Identifier: AGPL-3.0-or-later
//! The ways of wires round boxes, for every canvas with boxes and wires
//! (docs/design/canvas-wires.md). All that leaves one output is one [`Net`]:
//! a trunk that splits. Ways are in units of the canvas and are kept until a
//! box on them moves; the camera plays no part.

mod detour;
mod effort;
mod lanes;
mod search;
mod shape;
#[cfg(test)]
mod tests;

use effort::Effort;
use eframe::egui::{Pos2, Rect};
use kangal_core::artisan::engine::place::nearest;
use std::collections::BTreeMap;

/// Wires keep this far from boxes where there is room.
const CLEAR: f32 = 14.0;
/// Between wires side by side.
const GAP: f32 = 7.0;
/// The size of a box or the place of a dot is seen no finer than this, so
/// that a camera that moves changes no way.
const GRAIN: f32 = 0.25;
/// Ways are looked for within this, either way: twice as far as something
/// can be put on a canvas. The grain still counts there; much farther out a
/// step of a wire is lost in the last digit.
const FAR: f32 = 2.0e6;

/// What tells boxes apart.
pub(crate) type BoxId = u64;

/// An end of a wire: a dot on the edge of a box.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct End {
    pub on: BoxId,
    pub at: Pos2,
}

/// An output and all the inputs it goes to.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Net {
    /// On the right edge of its box.
    pub from: End,
    /// On the left edges of theirs.
    pub to: Vec<End>,
}

type Boxes = BTreeMap<BoxId, Rect>;
/// Corners from an output to an input.
type Path = Vec<Pos2>;

/// A net and its ways, one for each of its inputs.
#[derive(Debug)]
struct Laid {
    net: Net,
    /// As found, whatever other wires do.
    found: Vec<Path>,
    /// What the ways lie in.
    around: Rect,
    /// The effort of a frame ran out over it: it is looked for again.
    is_rough: bool,
    /// Beside the other wires, with round corners.
    drawn: Vec<Path>,
    splits: Vec<Pos2>,
}

/// All wires of a canvas; `K` names an output.
#[derive(Debug)]
pub(crate) struct Wiring<K> {
    boxes: Boxes,
    nets: BTreeMap<K, Laid>,
    /// Of the last frame.
    effort: Effort,
}

impl<K> Default for Wiring<K> {
    fn default() -> Self {
        Wiring {
            boxes: Boxes::new(),
            nets: BTreeMap::new(),
            effort: Effort::default(),
        }
    }
}

/// On the grain, and no farther out than ways are looked for. What is no
/// number stays that.
fn snap(p: Pos2) -> Pos2 {
    if p.any_nan() {
        return p;
    }
    let on = |v: f32| (v / GRAIN).round() * GRAIN;
    nearest([p.x, p.y], FAR).map(on).into()
}

fn snap_end(end: End) -> End {
    End {
        at: snap(end.at),
        ..end
    }
}

/// The boxes that differ, where they were and where they are.
fn changed(old: &Boxes, new: &Boxes) -> Vec<Rect> {
    let differ = |a: &Boxes, b: &Boxes| -> Vec<Rect> {
        let gone = a.iter().filter(|(id, r)| b.get(*id) != Some(*r));
        gone.map(|(_, r)| *r).collect()
    };
    let mut out = differ(old, new);
    out.extend(differ(new, old));
    out
}

impl Laid {
    /// Does a change at `places` leave the ways as they are?
    fn holds(&self, net: &Net, places: &[Rect]) -> bool {
        !self.is_rough && self.net == *net && !places.iter().any(|r| r.intersects(self.around))
    }
}

impl<K: Ord> Wiring<K> {
    /// The boxes and nets as they are now. Only a net whose ends moved, or
    /// that has a changed box on its way, is looked for anew. This is done
    /// while a frame is drawn, so it has an end: where the effort runs out,
    /// the other wires have a simple way until the next call
    /// ([`Wiring::is_rough`]).
    pub fn update(&mut self, boxes: Boxes, nets: Vec<(K, Net)>) {
        let boxes: Boxes = (boxes.into_iter())
            .filter(|(_, r)| !r.any_nan())
            .map(|(id, r)| (id, Rect::from_min_max(snap(r.min), snap(r.max))))
            .collect();
        let places = changed(&self.boxes, &boxes);
        let mut effort = match places.is_empty() && self.is_rough() {
            true => self.effort.more(),
            false => Effort::default(),
        };
        let mut old = std::mem::take(&mut self.nets);
        let mut is_same = places.is_empty() && old.len() == nets.len();
        for (key, net) in nets {
            let net = Net {
                from: snap_end(net.from),
                to: net.to.into_iter().map(snap_end).collect(),
            };
            let kept = old.remove(&key).filter(|l| l.holds(&net, &places));
            let laid = kept.unwrap_or_else(|| {
                is_same = false;
                let is_last_try = effort.is_the_most();
                let found = search::tree(&boxes, &net, &mut effort);
                Laid {
                    around: Rect::from_points(&found.concat()).expand(CLEAR),
                    found,
                    is_rough: effort.ran_out() && !is_last_try,
                    net,
                    drawn: Vec::new(),
                    splits: Vec::new(),
                }
            });
            self.nets.insert(key, laid);
        }
        self.boxes = boxes;
        self.effort = effort;
        if !is_same {
            self.space();
        }
    }

    /// Is there a wire to be looked for again by the next
    /// [`Wiring::update`]?
    pub fn is_rough(&self) -> bool {
        self.nets.values().any(|l| l.is_rough)
    }

    /// Puts the wires side by side and rounds their corners.
    fn space(&mut self) {
        let found = self.nets.values().map(|l| l.found.clone()).collect();
        let ways = lanes::spaced(&self.boxes, found);
        for (laid, paths) in self.nets.values_mut().zip(ways) {
            laid.splits = shape::splits(&paths);
            let round = |p: &Path| shape::rounded(p, &laid.splits, &self.boxes);
            laid.drawn = paths.iter().map(round).collect();
        }
    }

    /// The line from output `key` to its input number `to`.
    pub fn line(&self, key: &K, to: usize) -> &[Pos2] {
        let laid = self.nets.get(key);
        laid.and_then(|l| l.drawn.get(to))
            .map_or(&[], Vec::as_slice)
    }

    /// Where the trunks split, with the output they come from.
    pub fn splits(&self) -> impl Iterator<Item = (&K, Pos2)> {
        let nets = self.nets.iter();
        nets.flat_map(|(key, laid)| laid.splits.iter().map(move |p| (key, *p)))
    }
}
