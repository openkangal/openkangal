// SPDX-License-Identifier: AGPL-3.0-or-later
//! Lays parts one after the other, each as far to the start of the sheet as
//! it goes, and as low as it goes there.
//!
//! For two convex pieces the places where they would lie on each other are
//! the inside of a polygon ([`super::polygon::kept_free`]); the best free
//! place is a corner of one of these polygons, or where the edges of two of
//! them, or of one and the frame, cross.

use super::polygon::{extent, kept_free, Shape};
use super::{Ask, Laid};
use glam::DVec2;
use std::collections::HashMap;

/// So deep two parts may lie in each other by rounding, mm.
const DEEP: f64 = 1e-6;

/// A part turned one way, in its convex pieces.
struct Turned {
    pieces: Vec<Vec<DVec2>>,
    size: [DVec2; 2],
}

/// Where a piece may not be, with the box around it.
struct Shut {
    ring: Vec<DVec2>,
    size: [DVec2; 2],
}

/// The parts of a job, and what was worked out for pairs of them.
pub struct Table<'a> {
    ask: &'a Ask,
    /// The turns that are tried, by their number among those allowed.
    pub ways: Vec<usize>,
    turned: Vec<Vec<Turned>>,
    sag: Vec<f64>,
    pairs: HashMap<[usize; 4], Vec<Vec<DVec2>>>,
}

/// A part lying on a sheet.
type Lying = (usize, usize, DVec2);

impl<'a> Table<'a> {
    pub fn new(ask: &'a Ask, shapes: &[Shape]) -> Table<'a> {
        let least = shapes.iter().map(|s| s.area).fold(f64::INFINITY, f64::min);
        let open = if ask.openings { least } else { f64::INFINITY };
        let off = |s: &Shape| match ask.openings {
            true => s.sag.max(s.hole_sag),
            false => s.sag,
        };
        let turned = shapes.iter().map(|s| {
            let ways = ask.turns.angles().into_iter().map(|angle| {
                let own = s.turned(angle);
                Turned {
                    size: own.extent(),
                    pieces: own.pieces(open),
                }
            });
            ways.collect()
        });
        Table {
            ask,
            ways: (0..ask.turns.angles().len()).collect(),
            turned: turned.collect(),
            sag: shapes.iter().map(off).collect(),
            pairs: HashMap::new(),
        }
    }

    /// Lays the parts of `order` on as many sheets as they need; those that
    /// fit on none are left.
    pub fn lay(&mut self, order: &[usize]) -> (Vec<Laid>, Vec<usize>) {
        let mut sheets: Vec<Vec<Lying>> = Vec::new();
        // A part laid later finds no better place than one like it before.
        let mut before: HashMap<[usize; 3], Option<DVec2>> = HashMap::new();
        let (mut out, mut left) = (Vec::new(), Vec::new());
        for &part in order {
            let mut n = 0;
            let found = loop {
                if n == sheets.len() {
                    sheets.push(Vec::new());
                }
                if let Some((turn, at)) = self.best(part, n, &sheets[n], &mut before) {
                    break Some((n, turn, at));
                }
                if sheets[n].is_empty() {
                    sheets.pop();
                    break None;
                }
                n += 1;
            };
            match found {
                Some((sheet, turn, at)) => {
                    sheets[sheet].push((part, turn, at));
                    out.push(Laid {
                        part,
                        sheet,
                        turn: self.ask.turns.angles()[turn],
                        at,
                    });
                }
                None => left.push(part),
            }
        }
        (out, left)
    }

    /// The best place on a sheet over all ways to turn the part: the one that
    /// ends nearest to the start of the sheet.
    fn best(
        &mut self,
        part: usize,
        sheet: usize,
        lying: &[Lying],
        before: &mut HashMap<[usize; 3], Option<DVec2>>,
    ) -> Option<(usize, DVec2)> {
        let mut best: Option<(f64, f64, usize, DVec2)> = None;
        for turn in self.ways.clone() {
            let key = [part, turn, sheet];
            let from = match before.get(&key) {
                Some(None) => continue,
                Some(Some(at)) => Some(*at),
                None => None,
            };
            let at = self.place(part, turn, lying, from);
            before.insert(key, at);
            let Some(at) = at else { continue };
            let [_, hi] = self.turned[part][turn].size;
            let (end, top) = (at.x + hi.x, at.y + hi.y);
            let nearer = |b: &(f64, f64, usize, DVec2)| {
                end < b.0 - 1e-6 || end < b.0 + 1e-6 && top < b.1 - 1e-6
            };
            if best.as_ref().is_none_or(nearer) {
                best = Some((end, top, turn, at));
            }
        }
        best.map(|b| (b.2, b.3))
    }

    /// The first free place of a part turned one way: least x, then least y;
    /// not before `from`.
    fn place(
        &mut self,
        part: usize,
        turn: usize,
        lying: &[Lying],
        from: Option<DVec2>,
    ) -> Option<DVec2> {
        let border = self.ask.border + self.sag[part];
        let [lo, hi] = self.turned[part][turn].size;
        let first = DVec2::splat(border) - lo;
        let last = self.ask.sheet - DVec2::splat(border) - hi;
        if (last - first).min_element() < -DEEP {
            return None;
        }
        let last = last.max(first);
        let mut shut: Vec<Shut> = Vec::new();
        for &(other, way, at) in lying {
            for ring in self.pair([other, way, part, turn]) {
                let ring: Vec<DVec2> = ring.iter().map(|p| *p + at).collect();
                let size = extent(&ring);
                // Only what reaches into the frame matters.
                if (size[1] - first).min_element() > DEEP && (last - size[0]).min_element() > DEEP {
                    shut.push(Shut { ring, size });
                }
            }
        }
        // Reaching just to the edge is free, so frame lines count too.
        let mut places = vec![
            first,
            DVec2::new(first.x, last.y),
            DVec2::new(last.x, first.y),
        ];
        for s in &shut {
            places.extend(&s.ring);
            for [p, q] in sides(&s.ring) {
                for k in 0..2 {
                    let run = q[k] - p[k];
                    for edge in [first[k], last[k]] {
                        let t = (edge - p[k]) / run;
                        if run != 0.0 && (0.0..=1.0).contains(&t) {
                            let mut at = p.lerp(q, t);
                            at[k] = edge;
                            places.push(at);
                        }
                    }
                }
            }
        }
        for (i, a) in shut.iter().enumerate() {
            for b in &shut[i + 1..] {
                let clear = (a.size[0] - b.size[1]).max(b.size[0] - a.size[1]);
                if clear.max_element() <= 0.0 {
                    crossings(&a.ring, &b.ring, &mut places);
                }
            }
        }
        let before = |p: &DVec2, q: &DVec2| p.x.total_cmp(&q.x).then(p.y.total_cmp(&q.y));
        let inside =
            |p: &DVec2| (*p - first).min_element() >= -DEEP && (last - *p).min_element() >= -DEEP;
        let later = |p: &DVec2| from.is_none_or(|f| p.x > f.x - DEEP);
        places.retain(|p| inside(p) && later(p));
        for p in &mut places {
            *p = p.clamp(first, last);
        }
        places.sort_by(before);
        places
            .into_iter()
            .find(|p| shut.iter().all(|s| !deep(s, *p)))
    }

    /// Where `part` may not be beside `other` at the origin.
    fn pair(&mut self, key: [usize; 4]) -> &[Vec<DVec2>] {
        let [other, way, part, turn] = key;
        let gap = self.ask.gap + self.sag[other] + self.sag[part];
        let turned = &self.turned;
        self.pairs.entry(key).or_insert_with(|| {
            let fixed = &turned[other][way].pieces;
            let moved = &turned[part][turn].pieces;
            let rings = fixed.iter().flat_map(|a| moved.iter().map(move |b| (a, b)));
            rings.map(|(a, b)| kept_free(a, b, gap)).collect()
        })
    }
}

fn sides(ring: &[DVec2]) -> impl Iterator<Item = [DVec2; 2]> + '_ {
    let next = ring.iter().cycle().skip(1);
    ring.iter().zip(next).map(|(p, q)| [*p, *q])
}

/// Is `p` inside a convex ring by more than rounding?
fn deep(s: &Shut, p: DVec2) -> bool {
    if (p - s.size[0]).min_element() <= DEEP || (s.size[1] - p).min_element() <= DEEP {
        return false;
    }
    sides(&s.ring).all(|[a, b]| {
        let d = b - a;
        d.perp_dot(p - a) > DEEP * d.length()
    })
}

fn crossings(a: &[DVec2], b: &[DVec2], out: &mut Vec<DVec2>) {
    for [p, q] in sides(a) {
        let u = q - p;
        for [r, s] in sides(b) {
            let v = s - r;
            let turn = u.perp_dot(v);
            if turn == 0.0 {
                continue;
            }
            let t = (r - p).perp_dot(v) / turn;
            let w = (r - p).perp_dot(u) / turn;
            if (0.0..=1.0).contains(&t) && (0.0..=1.0).contains(&w) {
                out.push(p + u * t);
            }
        }
    }
}
