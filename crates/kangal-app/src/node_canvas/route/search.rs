// SPDX-License-Identifier: AGPL-3.0-or-later
//! Looking for the ways of one net. Each goes out to the right and comes in
//! from the left. The usual shapes, a step or a lane beside boxes, are tried
//! first, the cheapest free one is taken; only where none fits, or it goes
//! far round, the slower search between the boxes (`detour.rs`) follows.

use super::detour;
use super::effort::Effort;
use super::shape::{corners_only, length, parting};
use super::{BoxId, Boxes, End, Net, Path, CLEAR, GRAIN};
use eframe::egui::{pos2, vec2, Pos2, Rect};

/// The distances from boxes tried one after the other, where they stand
/// close together.
const CLEARS: [f32; 4] = [CLEAR, 7.0, 3.0, 1.0];
/// A corner is worth so much of way.
pub(super) const BEND: f32 = 10.0;
/// Running into the own trunk again after leaving it.
const TOUCH: f32 = 400.0;
/// So far round, and the slower search may know better.
const FAR_ROUND: f32 = 500.0;
/// A step stands in the middle between near boxes, else this far from the
/// output.
const STEP_AT: f32 = 45.0;

/// The ways of `net`, in the order of its inputs. Each goes along those
/// before it as far as that is shorter; the nearest input comes first.
pub(super) fn tree(boxes: &Boxes, net: &Net, effort: &mut Effort) -> Vec<Path> {
    let far = |n: &usize| length(&[net.from.at, net.to[*n].at]);
    let mut order: Vec<usize> = (0..net.to.len()).collect();
    order.sort_by(|a, b| far(a).total_cmp(&far(b)));
    let mut out = vec![Path::new(); net.to.len()];
    let mut laid: Vec<Path> = Vec::new();
    for n in order {
        let path = way(boxes, net.from, net.to[n], &laid, effort);
        if !path.is_empty() {
            laid.push(path.clone());
        }
        out[n] = path;
    }
    out
}

fn way(boxes: &Boxes, from: End, to: End, laid: &[Path], effort: &mut Effort) -> Path {
    if !(from.at.is_finite() && to.at.is_finite()) {
        return Path::new();
    }
    for clear in CLEARS {
        let field = Field::new(boxes, clear, from, to, |_| true);
        if let Some(path) = field.way(laid, effort) {
            return path;
        }
    }
    // An end is covered by another box: the wire can only come out from
    // under that one.
    let covers = |r: &Rect| {
        let near = r.expand(2.0);
        near.contains(from.at) || near.contains(to.at)
    };
    let field = Field::new(boxes, 1.0, from, to, |r| !covers(r));
    field.way(laid, effort).unwrap_or_else(|| field.straight())
}

/// How far a wire runs straight at its ends. Between boxes near each other a
/// step fits only close to these two; all others keep their distance.
fn stub(from: Pos2, to: Pos2, clear: f32) -> f32 {
    let room = to.x - from.x;
    match room >= 2.0 {
        true => clear.min(0.25 * room),
        false => clear,
    }
}

/// The boxes about a wire, each with the clear distance around it.
struct Field {
    walls: Vec<Rect>,
    /// Those a wire could meet as soon as it leaves its box, or before it
    /// is in.
    at_from: Vec<Rect>,
    at_to: Vec<Rect>,
    from: Pos2,
    to: Pos2,
    /// Where the wire is free to turn.
    start: Pos2,
    end: Pos2,
}

/// Does the line from `a` to `b`, along an axis, meet the inside of `wall`?
fn meets(wall: &Rect, a: Pos2, b: Pos2) -> bool {
    a.x.min(b.x) < wall.right()
        && a.x.max(b.x) > wall.left()
        && a.y.min(b.y) < wall.bottom()
        && a.y.max(b.y) > wall.top()
}

fn is_free(walls: &[Rect], a: Pos2, b: Pos2) -> bool {
    !walls.iter().any(|w| meets(w, a, b))
}

/// A way and what it costs.
type Priced = (f32, Path);

impl Field {
    fn new(boxes: &Boxes, clear: f32, from: End, to: End, counts: impl Fn(&Rect) -> bool) -> Field {
        let stub = stub(from.at, to.at, clear);
        let wall = |(id, r): (&BoxId, &Rect)| {
            let mut wall = r.expand(clear);
            if *id == from.on {
                wall.max.x = r.right() + stub;
            }
            if *id == to.on {
                wall.min.x = r.left() - stub;
            }
            wall
        };
        let others = |own: End| -> Vec<Rect> {
            let all = boxes.iter().filter(|(id, r)| **id != own.on && counts(r));
            all.map(wall).collect()
        };
        let is_own = |id| id == from.on || id == to.on;
        let all = boxes.iter().filter(|(id, r)| is_own(**id) || counts(r));
        Field {
            walls: all.map(wall).collect(),
            at_from: others(from),
            at_to: others(to),
            from: from.at,
            to: to.at,
            start: from.at + vec2(stub, 0.0),
            end: to.at - vec2(stub, 0.0),
        }
    }

    /// The whole way with `between` its two turning places.
    fn whole(&self, between: &[Pos2]) -> Path {
        let ends = [self.from, self.start].into_iter();
        let all = ends.chain(between.iter().copied());
        corners_only(all.chain([self.end, self.to]).collect())
    }

    /// A step that heeds nothing.
    fn straight(&self) -> Path {
        let x = 0.5 * (self.start.x + self.end.x);
        self.whole(&[pos2(x, self.start.y), pos2(x, self.end.y)])
    }

    fn way(&self, laid: &[Path], effort: &mut Effort) -> Option<Path> {
        let free = is_free(&self.at_from, self.from, self.start)
            && is_free(&self.at_to, self.end, self.to);
        if !free {
            return None;
        }
        let usual = self.usual(laid);
        let least = length(&[self.start, self.end]);
        if let Some((_, path)) = usual.as_ref().filter(|u| u.0 < least + FAR_ROUND) {
            return Some(path.clone());
        }
        let round = detour::corners(&self.walls, self.start, self.end, effort);
        let round = round.map(|between| self.priced(&between, laid, 0.0));
        let both = usual.into_iter().chain(round);
        both.min_by(|a, b| a.0.total_cmp(&b.0)).map(|p| p.1)
    }

    /// What is new of the way counts, and its corners.
    fn priced(&self, between: &[Pos2], laid: &[Path], extra: f32) -> Priced {
        let path = self.whole(between);
        let parts = laid.iter().map(|other| parting(other, &path));
        let shared = parts.max_by(|a, b| a.1.total_cmp(&b.1));
        let (at, along) = shared.unwrap_or((self.from, 0.0));
        let bends = path.len().saturating_sub(2) as f32;
        let touches = match laid.is_empty() {
            true => 0,
            false => touches(&path, at, along, laid),
        };
        let price = length(&path) - along + BEND * bends + TOUCH * touches as f32 + extra;
        (price, path)
    }

    /// The cheapest free way of a usual shape.
    fn usual(&self, laid: &[Path]) -> Option<Priced> {
        let mut all: Vec<Priced> = Vec::new();
        self.steps(laid, &mut all);
        self.lanes(laid, &mut all);
        all.sort_by(|a, b| a.0.total_cmp(&b.0));
        // Its ends were looked at; they touch the clear distance of the
        // own boxes.
        let is_open = |path: &Path| {
            let inner = [self.start].into_iter();
            let inner = inner.chain(corners(path).iter().copied());
            let inner: Path = inner.chain([self.end]).collect();
            inner.windows(2).all(|p| is_free(&self.walls, p[0], p[1]))
        };
        all.into_iter().find(|p| is_open(&p.1))
    }

    /// Out, up or down once, and in.
    fn steps(&self, laid: &[Path], all: &mut Vec<Priced>) {
        let (s, e) = (self.start, self.end);
        if s.x > e.x {
            return;
        }
        if s.y == e.y {
            all.push(self.priced(&[], laid, 0.0));
            return;
        }
        let middle = 0.5 * (s.x + e.x);
        let wanted = middle.min(self.from.x + STEP_AT).max(s.x);
        let wanted = (wanted / GRAIN).round() * GRAIN;
        let across = Rect::from_two_pos(s, e);
        let near = self.walls.iter().filter(|w| w.intersects(across));
        let mut xs = vec![wanted, s.x, e.x];
        xs.extend(near.flat_map(|w| [w.left(), w.right()]));
        xs.extend(lines(laid, |p| p.x));
        xs.sort_by(f32::total_cmp);
        xs.dedup();
        for x in xs.into_iter().filter(|x| (s.x..=e.x).contains(x)) {
            let between = [pos2(x, s.y), pos2(x, e.y)];
            all.push(self.priced(&between, laid, 0.05 * (x - wanted).abs()));
        }
    }

    /// Out, to a lane above or below boxes, along it, and in.
    fn lanes(&self, laid: &[Path], all: &mut Vec<Priced>) {
        let (s, e) = (self.start, self.end);
        let strip = s.x.min(e.x)..=s.x.max(e.x);
        let near = |w: &&Rect| w.left() <= *strip.end() && w.right() >= *strip.start();
        let near = self.walls.iter().filter(near);
        let mut ys = vec![s.y, e.y];
        ys.extend(near.flat_map(|w| [w.top(), w.bottom()]));
        ys.extend(lines(laid, |p| p.y));
        ys.sort_by(f32::total_cmp);
        ys.dedup();
        let mut outs = vec![s.x];
        outs.extend(lines(laid, |p| p.x).filter(|x| *x > s.x));
        outs.sort_by(f32::total_cmp);
        outs.dedup();
        for x in outs {
            for &y in &ys {
                let between = [pos2(x, s.y), pos2(x, y), pos2(e.x, y), pos2(e.x, e.y)];
                all.push(self.priced(&between, laid, 0.0));
            }
        }
    }
}

/// `path` without its ends. One whose ends lie on each other is a single
/// place and has no corners.
fn corners(path: &Path) -> &[Pos2] {
    path.get(1..path.len().saturating_sub(1))
        .unwrap_or_default()
}

/// The places of the corners of `laid` along one axis.
fn lines(laid: &[Path], of: fn(&Pos2) -> f32) -> impl Iterator<Item = f32> + '_ {
    laid.iter().flat_map(move |p| corners(p).iter().map(of))
}

/// How often `path` comes upon `laid` again after leaving it at `at`, that
/// is `along` from its beginning.
fn touches(path: &Path, at: Pos2, along: f32, laid: &[Path]) -> usize {
    let mut far = 0.0;
    let mut rest = vec![at];
    for p in path.windows(2) {
        far += length(p);
        if far > along {
            rest.push(p[1]);
        }
    }
    let Some(&next) = rest.get(1) else {
        return 0;
    };
    // The place it leaves at is no touch.
    let step = next - at;
    rest[0] = at + step / step.length().max(1.0) * 0.5;
    let near = |a: &[Pos2], b: &[Pos2]| {
        Rect::from_two_pos(a[0], a[1]).intersects(Rect::from_two_pos(b[0], b[1]))
    };
    let on = |own: &[Pos2]| {
        let all = laid.iter().flat_map(|l| l.windows(2));
        all.filter(|other| near(own, other)).count()
    };
    rest.windows(2).map(on).sum()
}
