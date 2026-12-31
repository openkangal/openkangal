// SPDX-License-Identifier: AGPL-3.0-or-later
//! What strikes a body, by the tubes between drops and not by counting them: a net of drops sets
//! out far before it; the water between three neighbours lands between the three places they
//! strike. The sum over the wall is the area they set out from, so none is lost.

use glam::DVec3;
use std::collections::{BTreeSet, HashMap};

/// The net is widened so often, at most, where drops at its rim still strike.
const WIDER: usize = 12;
/// A tube is spread over so many places along a side, at most.
const PLACES: usize = 8;

/// Where a drop strikes, and on which skin.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Mark {
    pub at: DVec3,
    pub skin: u32,
}

/// What became of a drop.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Drop {
    /// `None`: it passed.
    pub mark: Option<Mark>,
    /// Its speed square to the net over that of the stream far away: the start plane may still
    /// feel the body.
    pub square: f64,
}

/// Start places in a plane.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Net {
    pub middle: DVec3,
    /// Its two ways, unit and square to each other.
    pub ways: [DVec3; 2],
    /// Of a mesh.
    pub step: f64,
    /// Meshes from the middle to both ends of each way.
    pub low: [i64; 2],
    pub high: [i64; 2],
    /// A tube that partly strikes is cut in four so often.
    pub cuts: u32,
}

/// Water that lands between three places of one skin.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Patch {
    pub corners: [DVec3; 3],
    pub skin: u32,
    /// Of the stream far away that brings it.
    pub area: f64,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Tubes {
    pub patches: Vec<Patch>,
    /// Drops followed.
    pub flown: usize,
    /// Drops at the rim of the net still strike: some is missing.
    pub cut_off: bool,
}

type Knot = [i64; 2];

struct Flown<'a> {
    net: Net,
    /// Of the finest net in a mesh.
    fine: i64,
    known: HashMap<Knot, Drop>,
    fly: &'a mut dyn FnMut(&[DVec3]) -> Vec<Drop>,
}

impl Flown<'_> {
    fn need(&mut self, knots: impl Iterator<Item = Knot>) {
        // In their order, so that the same case gives the same digits.
        let new: BTreeSet<Knot> = knots.filter(|k| !self.known.contains_key(k)).collect();
        if new.is_empty() {
            return;
        }
        let new: Vec<Knot> = new.into_iter().collect();
        let size = self.net.step / self.fine as f64;
        let [u, v] = self.net.ways;
        let places: Vec<DVec3> = new
            .iter()
            .map(|[i, j]| self.net.middle + (u * *i as f64 + v * *j as f64) * size)
            .collect();
        let drops = (self.fly)(&places);
        self.known.extend(new.into_iter().zip(drops));
    }

    fn drop(&self, k: &Knot) -> Drop {
        self.known.get(k).copied().unwrap_or_default()
    }

    /// The sides of the net a drop on which strikes: low and high of both ways.
    fn struck_rims(&self) -> [bool; 4] {
        let [low, high] = [self.net.low, self.net.high].map(|e| e.map(|n| n * self.fine));
        let mut out = [false; 4];
        for (k, d) in &self.known {
            if d.mark.is_some() {
                for w in 0..2 {
                    out[2 * w] |= k[w] <= low[w];
                    out[2 * w + 1] |= k[w] >= high[w];
                }
            }
        }
        out
    }

    fn knots(&self) -> Vec<Knot> {
        let [low, high] = [self.net.low, self.net.high];
        let fine = self.fine;
        (low[1]..=high[1])
            .flat_map(|j| (low[0]..=high[0]).map(move |i| [i * fine, j * fine]))
            .collect()
    }
}

/// Sends the drops of `net` out with `fly`, which gets start places and tells what became of each.
pub fn tubes(net: Net, fly: &mut dyn FnMut(&[DVec3]) -> Vec<Drop>) -> Tubes {
    let mut all = Flown {
        net,
        fine: 1 << net.cuts,
        known: HashMap::new(),
        fly,
    };
    let mut cut_off = true;
    for _ in 0..WIDER {
        let knots = all.knots();
        all.need(knots.into_iter());
        let rims = all.struck_rims();
        if !rims.contains(&true) {
            cut_off = false;
            break;
        }
        for w in 0..2 {
            let more = ((all.net.high[w] - all.net.low[w]) / 4).max(1);
            all.net.low[w] -= if rims[2 * w] { more } else { 0 };
            all.net.high[w] += if rims[2 * w + 1] { more } else { 0 };
        }
    }
    let fine = all.fine;
    let [low, high] = [all.net.low, all.net.high];
    let mut open: Vec<[Knot; 3]> = Vec::new();
    for j in low[1]..high[1] {
        for i in low[0]..high[0] {
            let at = |a: i64, b: i64| [(i + a) * fine, (j + b) * fine];
            open.push([at(0, 0), at(1, 0), at(1, 1)]);
            open.push([at(0, 0), at(1, 1), at(0, 1)]);
        }
    }
    let mut out = Tubes {
        cut_off,
        ..Tubes::default()
    };
    let mut area = 0.5 * net.step * net.step;
    for level in 0..=net.cuts {
        all.need(open.iter().flatten().copied());
        let mut mixed = Vec::new();
        for t in &open {
            let drops = t.map(|k| all.drop(&k));
            let marks: Vec<(Mark, f64)> =
                (drops.iter().filter_map(|d| Some((d.mark?, d.square)))).collect();
            let Some((first, _)) = marks.first() else {
                continue;
            };
            let square = marks.iter().map(|m| m.1).sum::<f64>() / marks.len() as f64;
            let alike = marks.len() == 3 && marks.iter().all(|m| m.0.skin == first.skin);
            if alike {
                out.patches.push(Patch {
                    corners: [0, 1, 2].map(|n| marks[n].0.at),
                    skin: first.skin,
                    area: area * square,
                });
            } else if level < net.cuts {
                mixed.push(*t);
            } else {
                // The corners that strike stand for a third each.
                out.patches.extend(marks.iter().map(|(m, square)| Patch {
                    corners: [m.at; 3],
                    skin: m.skin,
                    area: area * square / 3.0,
                }));
            }
        }
        open = mixed
            .into_iter()
            .flat_map(|[a, b, c]| {
                let half = |p: Knot, q: Knot| [(p[0] + q[0]) / 2, (p[1] + q[1]) / 2];
                let [ab, bc, ca] = [half(a, b), half(b, c), half(c, a)];
                [[a, ab, ca], [ab, b, bc], [ca, bc, c], [ab, bc, ca]]
            })
            .collect();
        area *= 0.25;
    }
    out.flown = all.known.len();
    out
}

impl Patch {
    fn long(&self) -> f64 {
        let [a, b, c] = self.corners;
        (a.distance(b)).max(b.distance(c)).max(c.distance(a))
    }

    /// Along a side.
    fn places(&self, size: f64) -> usize {
        ((self.long() / size).ceil() as usize).clamp(1, PLACES)
    }

    /// How far apart the places of [`Patch::spread`] lie at most: more than `size` where a tube
    /// strikes at a slant and there would be too many.
    pub fn apart(&self, size: f64) -> f64 {
        self.long() / self.places(size) as f64
    }

    /// Spreads its area over places no farther apart than `size`: each gets the same part.
    pub fn spread(&self, size: f64, put: &mut dyn FnMut(DVec3, f64)) {
        let [a, b, c] = self.corners;
        let n = self.places(size);
        let part = self.area / (n * n) as f64;
        let at = |i: f64, j: f64| a + (b - a) * (i / n as f64) + (c - a) * (j / n as f64);
        let third = 1.0 / 3.0;
        for j in 0..n {
            for i in 0..n - j {
                let (x, y) = (i as f64, j as f64);
                put(at(x + third, y + third), part);
                if i + j + 1 < n {
                    put(at(x + 2.0 * third, y + 2.0 * third), part);
                }
            }
        }
    }
}
