// SPDX-License-Identifier: AGPL-3.0-or-later
//! A strip between two zones in which the ends of plies are spread out
//! (docs/design/composites.md, "Strips"): where the strip gets wider, so does
//! the way from one end to the next.
//!
//! A place in it has the share `u = a / (a + b)`, `a` and `b` being its
//! distances to the two zones. A ply ends along a line of one share.

use crate::area::{Area, Loop, Side};
use crate::border::{on_row, Border};
use crate::error::LayupError;
use crate::skin::{turned_about, Skin};
use glam::DVec3;

/// Places along the border from which a line of one share is looked for.
const PLACES: f64 = 200.0;
/// Between the directions looked in at a corner, radians.
const FAN: f64 = 0.17;
const HALVINGS: usize = 40;

/// How much of a strip belongs to a ply.
#[derive(Clone, Debug, PartialEq)]
pub enum Part {
    Nothing,
    Some(Area),
    Whole,
}

#[derive(Clone, Debug)]
pub struct Strip {
    /// Its two neighbours, the smaller number first.
    pub zones: [usize; 2],
    area: Area,
    /// The border to each of them, the way the contour of the strip goes.
    sides: [Vec<Side>; 2],
    /// The way from the end of the first border to the second one, and from the
    /// end of that one back; `None`: both go all the way round.
    edges: Option<[Vec<DVec3>; 2]>,
}

fn joined(sides: &[Side]) -> Vec<DVec3> {
    let mut out: Vec<DVec3> = Vec::new();
    for s in sides {
        let skip = usize::from(!out.is_empty());
        out.extend(&s.points[skip..]);
    }
    out
}

fn distance(sides: &[Side], p: DVec3) -> f64 {
    let each = sides.iter().map(|s| on_row(&s.points, p).0);
    each.fold(f64::INFINITY, f64::min)
}

const SHAPE: LayupError =
    LayupError::Value("a strip lies between two zones and touches no other one");

impl Strip {
    /// Zone `n` of `areas`, whose `borders` are those of all of them.
    pub fn new(n: usize, areas: &[&Area], borders: &[Border]) -> Result<Strip, LayupError> {
        let mut own: Vec<&Border> = borders.iter().filter(|b| b.area == n).collect();
        let mut zones: Vec<usize> = own.iter().filter_map(|b| b.neighbour).collect();
        zones.sort_unstable();
        zones.dedup();
        let [first, second] = zones[..] else {
            return Err(SHAPE);
        };
        let of = |zone: usize| -> Vec<Side> {
            let there = own.iter().filter(|b| b.neighbour == Some(zone));
            there.map(|b| b.side.clone()).collect()
        };
        let area = areas[n].clone();
        let round = own.iter().all(|b| b.neighbour.is_some());
        if round && area.loops.len() == 2 {
            return Ok(Strip {
                zones: [first, second],
                area,
                sides: [of(first), of(second)],
                edges: None,
            });
        }
        if area.loops.len() != 1 {
            return Err(SHAPE);
        }
        // Once round, beginning where the border to the first zone does.
        let count = own.len();
        let begins = |k: &usize| {
            let before = own[(k + count - 1) % count].neighbour;
            own[*k].neighbour == Some(first) && before != Some(first)
        };
        let mut starts = (0..count).filter(begins);
        let (Some(start), None) = (starts.next(), starts.next()) else {
            return Err(SHAPE);
        };
        own.rotate_left(start);
        let mut runs: Vec<(Option<usize>, Vec<Side>)> = Vec::new();
        for b in own {
            match runs.last_mut() {
                Some((key, sides)) if *key == b.neighbour => sides.push(b.side.clone()),
                _ => runs.push((b.neighbour, vec![b.side.clone()])),
            }
        }
        let mut runs = runs.into_iter().peekable();
        let from = runs.next().ok_or(SHAPE)?.1;
        let ahead = match runs.next_if(|r| r.0.is_none()) {
            Some((_, sides)) => joined(&sides),
            None => Vec::new(),
        };
        let to = runs.next().filter(|r| r.0 == Some(second));
        let to = to.ok_or(SHAPE)?.1;
        let back = match runs.next_if(|r| r.0.is_none()) {
            Some((_, sides)) => joined(&sides),
            None => Vec::new(),
        };
        if runs.next().is_some() {
            return Err(SHAPE);
        }
        let corner = |own: Vec<DVec3>, at: DVec3| if own.is_empty() { vec![at] } else { own };
        let ends = [from[from.len() - 1].end(), from[0].start()];
        Ok(Strip {
            zones: [first, second],
            area,
            sides: [from, to],
            edges: Some([corner(ahead, ends[0]), corner(back, ends[1])]),
        })
    }

    /// Where it is narrowest, mm.
    pub fn width(&self) -> f64 {
        let of = |own: &[Side], other: &[Side]| {
            let points = own.iter().flat_map(|s| &s.points);
            points
                .map(|p| distance(other, *p))
                .fold(f64::INFINITY, f64::min)
        };
        let [a, b] = &self.sides;
        of(a, b).min(of(b, a))
    }

    fn share(&self, p: DVec3) -> f64 {
        let [a, b] = [0, 1].map(|k| distance(&self.sides[k], p));
        a / (a + b).max(f64::MIN_POSITIVE)
    }

    /// The way along an edge of the part from the first zone to the place with
    /// this share.
    fn along_edge(&self, skin: &Skin, way: &[DVec3], share: f64) -> Vec<DVec3> {
        let mut out = vec![way[0]];
        for w in way.windows(2) {
            if self.share(w[1]) < share {
                out.push(w[1]);
                continue;
            }
            let (mut low, mut high) = (0.0, 1.0);
            for _ in 0..HALVINGS {
                let middle = 0.5 * (low + high);
                match self.share(w[0].lerp(w[1], middle)) < share {
                    true => low = middle,
                    false => high = middle,
                }
            }
            out.push(skin.at(w[0].lerp(w[1], high), None).point);
            break;
        }
        out
    }

    /// Straight over the skin from a place of the first border to this share.
    /// `None` when the strip ends before, or another place of the border is
    /// nearer to it.
    fn reach(&self, skin: &Skin, p: DVec3, along: DVec3, share: f64) -> Option<DVec3> {
        let from = skin.at(p, None);
        let to = |l: f64| skin.walk(from, along, l).0;
        let mut high = distance(&self.sides[1], p);
        let mut tries = 0;
        while self.share(to(high).point) < share {
            (high, tries) = (2.0 * high, tries + 1);
            if tries > 4 {
                return None;
            }
        }
        let mut low = 0.0;
        for _ in 0..HALVINGS {
            let middle = 0.5 * (low + high);
            match self.share(to(middle).point) < share {
                true => low = middle,
                false => high = middle,
            }
        }
        let spot = to(high);
        let nearest = distance(&self.sides[0], spot.point);
        let own = spot.point.distance(p);
        let there = self.area.contains(spot.point, spot.normal);
        (there && own - nearest <= 1e-6 * (1.0 + own)).then_some(spot.point)
    }

    /// The places of one share in the order of the first border.
    fn line(&self, skin: &Skin, share: f64) -> Vec<DVec3> {
        let row = joined(&self.sides[0]);
        let long: f64 = row.windows(2).map(|w| w[0].distance(w[1])).sum();
        let step = long / PLACES;
        let inwards = |p: DVec3, along: DVec3| {
            let n = skin.at(p, None).normal;
            n.cross(along).normalize_or_zero()
        };
        // The places to start from, each with its directions.
        let mut from: Vec<(DVec3, DVec3)> = Vec::new();
        let mut last = match &self.edges {
            Some([_, back]) if back.len() > 1 => {
                Some((back[back.len() - 2] - row[0]).normalize_or_zero())
            }
            Some(_) => None,
            None => {
                let n = row.len();
                Some(inwards(row[0], row[n - 1] - row[n - 2]))
            }
        };
        let mut corner = |p: DVec3, next: DVec3, from: &mut Vec<(DVec3, DVec3)>| {
            if let Some(last) = last {
                // A fan where the border turns away from the strip.
                let normal = skin.at(p, None).normal;
                let turn = normal.dot(last.cross(next)).atan2(last.dot(next));
                let steps = (-turn / FAN).ceil().max(0.0) as usize;
                for k in 1..steps {
                    let by = turn * k as f64 / steps as f64;
                    from.push((p, turned_about(normal, last, by)));
                }
                from.push((p, last));
            }
            from.push((p, next));
            last = Some(next);
        };
        for w in row.windows(2) {
            let next = inwards(w[0], w[1] - w[0]);
            corner(w[0], next, &mut from);
            let n = (w[0].distance(w[1]) / step).ceil().max(1.0) as usize;
            for k in 1..n {
                let p = skin.at(w[0].lerp(w[1], k as f64 / n as f64), None).point;
                from.push((p, inwards(p, w[1] - w[0])));
            }
        }
        let end = row[row.len() - 1];
        match &self.edges {
            Some([ahead, _]) if ahead.len() > 1 => {
                corner(end, (ahead[1] - end).normalize_or_zero(), &mut from);
            }
            _ => {
                let n = row.len();
                from.push((end, inwards(end, row[n - 1] - row[n - 2])));
            }
        }
        let reached = from
            .iter()
            .map(|(p, along)| self.reach(skin, *p, *along, share));
        reached.flatten().collect()
    }

    /// What lies between the zone `from`, one of the two, and the line of the
    /// share `share`, counted from there.
    pub fn part(
        &self,
        skin: &Skin,
        from: usize,
        share: f64,
        close: f64,
    ) -> Result<Part, LayupError> {
        const END: f64 = 1e-9;
        if share <= END {
            return Ok(Part::Nothing);
        }
        if share >= 1.0 - END {
            return Ok(Part::Whole);
        }
        if from == self.zones[1] {
            return self.turned().part(skin, self.zones[1], share, close);
        }
        let line = self.line(skin, share);
        let borders = self.sides[0].clone();
        let Some([ahead, back]) = &self.edges else {
            let mut ring = thinned(&line, close);
            let first = *ring.first().ok_or(LayupError::NoArea)?;
            match ring.last_mut() {
                Some(last) if last.distance(first) <= close => *last = first,
                _ => ring.push(first),
            }
            ring.reverse();
            let inner = Loop::new(vec![Side { points: ring }])?;
            let loops = vec![Loop::new(borders)?, inner];
            return Ok(Part::Some(Area::turned(loops, false)));
        };
        let home: Vec<DVec3> = back.iter().rev().copied().collect();
        let (out, home) = (
            self.along_edge(skin, ahead, share),
            self.along_edge(skin, &home, share),
        );
        let (first, last) = (home[home.len() - 1], out[out.len() - 1]);
        let apart = |p: &DVec3| p.distance(first) > close && p.distance(last) > close;
        let mut row = vec![first];
        row.extend(line.into_iter().filter(apart));
        row.push(last);
        let mut row = thinned(&row, close);
        row.reverse();
        let mut sides = borders;
        if out.len() > 1 {
            sides.push(Side { points: out });
        }
        sides.push(Side { points: row });
        if home.len() > 1 {
            sides.push(Side { points: home }.reversed());
        }
        let own = Loop::new(sides)?;
        Ok(Part::Some(Area::turned(vec![own], false)))
    }

    /// The same strip seen from its other zone.
    fn turned(&self) -> Strip {
        let [a, b] = &self.sides;
        Strip {
            zones: [self.zones[1], self.zones[0]],
            area: self.area.clone(),
            sides: [b.clone(), a.clone()],
            edges: (self.edges.as_ref()).map(|[ahead, back]| {
                let at = |p: DVec3| vec![p];
                // Where the zones meet in a corner, the corner is that of both.
                let own = |way: &Vec<DVec3>, p: DVec3| match way.len() {
                    1 => at(p),
                    _ => way.clone(),
                };
                [own(back, b[b.len() - 1].end()), own(ahead, b[0].start())]
            }),
        }
    }
}

/// A row of points without those that lie within `close` of the line between
/// their neighbours.
fn thinned(row: &[DVec3], close: f64) -> Vec<DVec3> {
    let Some((first, last)) = row.first().zip(row.last()) else {
        return Vec::new();
    };
    if row.len() < 3 {
        return row.to_vec();
    }
    let along = [*first, *last];
    let off = |p: &DVec3| match first.distance(*last) > close {
        true => on_row(&along, *p).0,
        false => p.distance(*first),
    };
    let inner = 1..row.len() - 1;
    let far = inner.max_by(|a, b| off(&row[*a]).total_cmp(&off(&row[*b])));
    match far.filter(|n| off(&row[*n]) > close) {
        None => vec![*first, *last],
        Some(n) => {
            let mut out = thinned(&row[..=n], close);
            out.pop();
            out.extend(thinned(&row[n..], close));
            out
        }
    }
}

#[cfg(test)]
#[path = "strip_tests.rs"]
mod tests;
