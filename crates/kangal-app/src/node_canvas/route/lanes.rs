// SPDX-License-Identifier: AGPL-3.0-or-later
//! Wires side by side. Ways are found one net at a time, so several may run
//! on one line; here each net gets a line of its own next to the others, as
//! far as the room between the boxes allows. Only the pieces between the
//! first and the last corner move: the ends are where the dots are.

use super::{Boxes, Path, GAP};
use eframe::egui::{pos2, Pos2, Rect};

/// A moved wire keeps at least this far from boxes.
const LEAST: f32 = 7.0;
/// Closer than this counts as the same place.
const SAME: f32 = 0.01;

/// Which pieces are moved: those that run up and down, or those that run
/// left and right.
#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Upright,
    Level,
}

impl Kind {
    /// Where a piece of this kind stands, and how far along it `p` is.
    fn split(self, p: Pos2) -> (f32, f32) {
        match self {
            Kind::Upright => (p.x, p.y),
            Kind::Level => (p.y, p.x),
        }
    }

    fn put(self, p: Pos2, at: f32) -> Pos2 {
        match self {
            Kind::Upright => pos2(at, p.y),
            Kind::Level => pos2(p.x, at),
        }
    }

    fn sides(self, r: &Rect) -> [f32; 4] {
        match self {
            Kind::Upright => [r.left(), r.right(), r.top(), r.bottom()],
            Kind::Level => [r.top(), r.bottom(), r.left(), r.right()],
        }
    }
}

/// A piece one net has on one line, with all its ways that run on it.
struct Item {
    net: usize,
    at: f32,
    from: f32,
    to: f32,
    /// The way and the number of the corner the piece begins at.
    members: Vec<(usize, usize)>,
    /// So far it can move before it comes to a box.
    low: f32,
    high: f32,
    /// Smaller stands first among those on one line: then the ways nest and
    /// do not cross.
    order: f32,
}

impl Item {
    fn is_beside(&self, other: &Item) -> bool {
        self.net != other.net && self.from < other.to + GAP && other.from < self.to + GAP
    }
}

/// `ways`, the ways of each net, side by side.
pub(super) fn spaced(boxes: &Boxes, mut ways: Vec<Vec<Path>>) -> Vec<Vec<Path>> {
    for kind in [Kind::Upright, Kind::Level] {
        let mut items = items(boxes, &ways, kind);
        let sort = |a: &Item, b: &Item| a.at.total_cmp(&b.at).then(a.order.total_cmp(&b.order));
        items.sort_by(sort);
        for (item, at) in places(&items, &ways, kind) {
            for &(way, k) in &items[item].members {
                let path = &mut ways[items[item].net][way];
                path[k] = kind.put(path[k], at);
                path[k + 1] = kind.put(path[k + 1], at);
            }
        }
    }
    ways
}

fn items(boxes: &Boxes, ways: &[Vec<Path>], kind: Kind) -> Vec<Item> {
    let mut out = Vec::new();
    for (net, paths) in ways.iter().enumerate() {
        let mut own: Vec<Item> = Vec::new();
        for (way, path) in paths.iter().enumerate() {
            for k in 1..path.len().saturating_sub(2) {
                if let Some(item) = item(path, net, way, k, kind) {
                    merge(&mut own, item);
                }
            }
        }
        out.extend(own);
    }
    for item in &mut out {
        (item.low, item.high) = room(boxes, item, kind);
    }
    out
}

/// The piece from corner `k` of `path` on, if it is one of `kind`.
fn item(path: &Path, net: usize, way: usize, k: usize, kind: Kind) -> Option<Item> {
    let (at, start) = kind.split(path[k]);
    let (next, end) = kind.split(path[k + 1]);
    if at != next || start == end {
        return None;
    }
    let before = kind.split(path[k - 1]).0;
    let way_on = (end - start).signum();
    Some(Item {
        net,
        at,
        from: start.min(end),
        to: start.max(end),
        members: vec![(way, k)],
        low: f32::NEG_INFINITY,
        high: f32::INFINITY,
        order: match before < at {
            true => -way_on * start,
            false => way_on * start,
        },
    })
}

/// Adds `new` to the piece of the same net it runs on, if there is one.
fn merge(own: &mut Vec<Item>, mut new: Item) {
    let touches = |a: &Item, b: &Item| a.at == b.at && a.from <= b.to && b.from <= a.to;
    while let Some(n) = own.iter().position(|i| touches(i, &new)) {
        let old = own.swap_remove(n);
        new.from = new.from.min(old.from);
        new.to = new.to.max(old.to);
        new.order = old.order;
        new.members.extend(old.members);
    }
    own.push(new);
}

/// How far `item` can move to both sides.
fn room(boxes: &Boxes, item: &Item, kind: Kind) -> (f32, f32) {
    let (mut low, mut high) = (f32::NEG_INFINITY, f32::INFINITY);
    for r in boxes.values() {
        let [near, far, from, to] = kind.sides(r);
        if from - LEAST >= item.to || to + LEAST <= item.from {
            continue;
        }
        // What stands closer already comes no closer.
        if far <= item.at {
            low = low.max((far + LEAST).min(item.at));
        } else if near >= item.at {
            high = high.min((near - LEAST).max(item.at));
        }
    }
    (low, high)
}

/// The first and last piece of a way, which stay where they are.
struct Fixed {
    net: usize,
    y: f32,
    from: f32,
    to: f32,
    /// The upright item at its free end.
    item: Option<usize>,
    /// It begins at a dot and ends at the item, or the other way round.
    is_first: bool,
}

fn fixed(ways: &[Vec<Path>], items: &[Item]) -> Vec<Fixed> {
    let of = |net: usize, way: usize, k: usize| {
        let own = |i: &Item| i.net == net && i.members.contains(&(way, k));
        items.iter().position(own)
    };
    let mut out = Vec::new();
    for (net, paths) in ways.iter().enumerate() {
        for (way, path) in paths.iter().enumerate().filter(|p| p.1.len() > 1) {
            let last = path.len() - 1;
            for (k, is_first) in [(0, true), (last - 1, false)] {
                let beside = if is_first { 1 } else { last.saturating_sub(2) };
                out.push(Fixed {
                    net,
                    y: path[k].y,
                    from: path[k].x.min(path[k + 1].x),
                    to: path[k].x.max(path[k + 1].x),
                    item: (last > 2).then(|| of(net, way, beside)).flatten(),
                    is_first,
                });
            }
        }
    }
    out
}

/// Where each of `items`, which are sorted, comes to stand.
fn places(items: &[Item], ways: &[Vec<Path>], kind: Kind) -> Vec<(usize, f32)> {
    let ends = fixed(ways, items);
    let mut at: Vec<f32> = (0..items.len()).map(|n| wanted(items, n)).collect();
    for n in 0..items.len() {
        let beside: Vec<usize> = (0..n).filter(|m| items[n].is_beside(&items[*m])).collect();
        let sight = Sight {
            items,
            ends: &ends,
            at: &at,
            kind,
        };
        let place = sight.free_place(n, &beside);
        at[n] = place;
    }
    at.into_iter().enumerate().collect()
}

/// Those on one line spread evenly to both sides of it.
fn wanted(items: &[Item], n: usize) -> f32 {
    let own = &items[n];
    let is_same = |m: &usize| {
        let other = &items[*m];
        *m != n && (other.at - own.at).abs() < GAP && own.is_beside(other)
    };
    let before = (0..n).filter(is_same).count() as f32;
    let after = (n + 1..items.len()).filter(is_same).count() as f32;
    let at = own.at + 0.5 * (before - after) * GAP;
    at.max(own.low).min(own.high)
}

/// The items while they are placed one after the other.
struct Sight<'a> {
    items: &'a [Item],
    ends: &'a [Fixed],
    at: &'a [f32],
    kind: Kind,
}

impl Sight<'_> {
    /// The free place nearest to where item `n` wants to be. Where the room
    /// is too narrow for all, they stand closer.
    fn free_place(&self, n: usize, beside: &[usize]) -> f32 {
        let own = &self.items[n];
        let wanted = self.at[n];
        let own_ends: Vec<&Fixed> = self.ends.iter().filter(|e| e.item == Some(n)).collect();
        let mut others: Vec<f32> = beside.iter().map(|m| self.at[*m]).collect();
        others.extend(self.lines(n, &own_ends));
        for gap in [GAP, 0.5 * GAP, 0.25 * GAP] {
            let mut tried = vec![wanted, own.low, own.high];
            tried.extend(others.iter().flat_map(|v| [v + gap, v - gap]));
            tried.retain(|v| v.is_finite() && *v >= own.low && *v <= own.high);
            tried.sort_by(|a, b| (a - wanted).abs().total_cmp(&(b - wanted).abs()));
            let free = |v: &f32| self.is_free(n, beside, &own_ends, *v, gap - SAME);
            if let Some(place) = tried.into_iter().find(free) {
                return place;
            }
        }
        wanted
    }

    /// The lines of others that `n` has to look out for though it runs
    /// beside none of them.
    fn lines(&self, n: usize, own_ends: &[&Fixed]) -> Vec<f32> {
        let net = self.items[n].net;
        let others = self.ends.iter().filter(|e| e.net != net);
        let is_near = |e: &Fixed| own_ends.iter().any(|own| (own.y - e.y).abs() < GAP);
        let line = |e: &Fixed| match self.kind {
            Kind::Upright => e.item.filter(|_| is_near(e)).map(|i| self.at[i]),
            Kind::Level => self.runs_along(n, e).then_some(e.y),
        };
        others.filter_map(line).collect()
    }

    fn runs_along(&self, n: usize, end: &Fixed) -> bool {
        let own = &self.items[n];
        own.net != end.net && own.from < end.to && end.from < own.to
    }

    fn is_free(&self, n: usize, beside: &[usize], own_ends: &[&Fixed], at: f32, gap: f32) -> bool {
        let is_apart = |m: &usize| (self.at[*m] - at).abs() >= gap;
        if !beside.iter().all(is_apart) {
            return false;
        }
        match self.kind {
            // No end of a wire lies on that of another net.
            Kind::Upright => own_ends.iter().all(|own| {
                let (from, to) = match own.is_first {
                    true => (own.from, at),
                    false => (at, own.to),
                };
                // Two wires into one dot do meet there.
                let is_same_dot = |e: &Fixed| {
                    let dot = |f: &Fixed| if f.is_first { f.from } else { f.to };
                    e.is_first == own.is_first && e.y == own.y && dot(e) == dot(own)
                };
                let others = self
                    .ends
                    .iter()
                    .filter(|e| e.net != own.net && !is_same_dot(e));
                others.filter(|e| (e.y - own.y).abs() < gap).all(|e| {
                    let other = e.item.map(|i| self.at[i]);
                    let (start, end) = match (other, e.is_first) {
                        (Some(at), true) => (e.from, at),
                        (Some(at), false) => (at, e.to),
                        (None, _) => (e.from, e.to),
                    };
                    to + gap <= start || end + gap <= from
                })
            }),
            Kind::Level => {
                let ends = self.ends.iter().filter(|e| self.runs_along(n, e));
                ends.map(|e| (e.y - at).abs()).all(|d| d >= gap)
            }
        }
    }
}
