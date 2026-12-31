// SPDX-License-Identifier: AGPL-3.0-or-later
//! How much the patches see of each other. `areas[i][j]` is the area of
//! patch `i` times the part of its view that patch `j` fills; it is the same
//! from `j` to `i`.

use super::facets::Patch;
use super::lambert::{across, seen, Triangle};
use super::mirrors::{hidden, Image};
use super::model::Mirror;
use super::rays::Obstacles;
use crate::vec3::{dot, norm, sub, V3};
use std::f64::consts::PI;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed};
use std::sync::Mutex;

/// Farther apart than this many of their sizes, two triangles are points.
const FAR: f64 = 10.0;
/// Nearer than this, the first one is cut in four, up to so many times.
const NEAR: f64 = 1.5;
const CUTS: usize = 3;
/// Lines looked along between two patches before each point is asked.
const LOOKS: usize = 8;
/// Threads at most: others work on the computer too.
const THREADS: usize = 4;

#[derive(Clone, Copy)]
struct Facet {
    corners: Triangle,
    centre: V3,
    normal: V3,
    area: f64,
    /// From the centre to the farthest corner.
    radius: f64,
}

impl Facet {
    fn of(corners: Triangle) -> Facet {
        let double = across(&corners);
        let size = norm(double);
        let centre = mean(&corners, [1.0 / 3.0; 3]);
        Facet {
            corners,
            centre,
            normal: double.map(|v| v / size.max(f64::MIN_POSITIVE)),
            area: 0.5 * size,
            radius: corners
                .iter()
                .map(|p| norm(sub(*p, centre)))
                .fold(0.0, f64::max),
        }
    }

    fn quarters(&self) -> [Facet; 4] {
        let [a, b, c] = self.corners;
        let half = |p: V3, q: V3| [0, 1, 2].map(|k| 0.5 * (p[k] + q[k]));
        let (ab, bc, ca) = (half(a, b), half(b, c), half(c, a));
        [[a, ab, ca], [ab, b, bc], [ca, bc, c], [ab, bc, ca]].map(Facet::of)
    }

    /// Does any corner of `other` lie before it?
    fn faces(&self, other: &Facet) -> bool {
        let before = |p: &V3| dot(self.normal, sub(*p, self.centre)) > 1e-12 * self.radius;
        other.corners.iter().any(before)
    }
}

fn mean(t: &Triangle, by: V3) -> V3 {
    [0, 1, 2].map(|k| by[0] * t[0][k] + by[1] * t[1][k] + by[2] * t[2][k])
}

/// What stands in the way of a line, if that has to be asked.
type Hides<'a> = Option<&'a dyn Fn(V3, V3) -> bool>;

/// The area of `a` times the part of its view that `b` fills.
fn exchange(a: &Facet, b: &Facet, hides: Hides, cuts: usize) -> f64 {
    if !a.faces(b) || !b.faces(a) {
        return 0.0;
    }
    let way = sub(b.centre, a.centre);
    let distance = norm(way);
    let sizes = a.radius + b.radius;
    if distance > FAR * sizes {
        let (out, onto) = (dot(a.normal, way), -dot(b.normal, way));
        if out <= 0.0 || onto <= 0.0 || hides.is_some_and(|h| h(a.centre, b.centre)) {
            return 0.0;
        }
        return a.area * b.area * out * onto / (PI * distance.powi(4));
    }
    // At the edge of a shadow one more cut finds it better.
    let edge = hides.is_some() && cuts == CUTS;
    if (distance < NEAR * sizes || edge) && cuts > 0 {
        let parts = a.quarters();
        return parts.iter().map(|p| exchange(p, b, hides, cuts - 1)).sum();
    }
    let mut sum = 0.0;
    for corner in 0..3 {
        let mut by = [1.0 / 6.0; 3];
        by[corner] = 2.0 / 3.0;
        let x = mean(&a.corners, by);
        let part = seen(x, a.normal, &b.corners);
        if part > 0.0 {
            sum += part * hides.map_or(1.0, |h| open_part(x, a.normal, b, h));
        }
    }
    a.area * sum / 3.0
}

/// The part of `b` that can be seen from `x`.
fn open_part(x: V3, normal: V3, b: &Facet, hides: &dyn Fn(V3, V3) -> bool) -> f64 {
    let (mut open, mut all) = (0u32, 0u32);
    for q in b.quarters().iter().flat_map(Facet::quarters) {
        if dot(normal, sub(q.centre, x)) > 0.0 {
            all += 1;
            open += u32::from(!hides(x, q.centre));
        }
    }
    if all == 0 {
        // Only a corner rises above the plane of the point.
        return f64::from(!hides(x, b.centre));
    }
    f64::from(open) / f64::from(all)
}

/// The patches, and what stands between them.
pub(crate) struct Scene<'a> {
    patches: Vec<Vec<Facet>>,
    mirrors: &'a [Mirror],
    images: Vec<Image>,
    things: Obstacles,
}

impl<'a> Scene<'a> {
    pub fn new(
        patches: &[Patch],
        mirrors: &'a [Mirror],
        images: Vec<Image>,
        things: Obstacles,
    ) -> Scene<'a> {
        let facets = |p: &Patch| p.triangles.iter().copied().map(Facet::of).collect();
        Scene {
            patches: patches.iter().map(facets).collect(),
            mirrors,
            images,
            things,
        }
    }

    /// Patch `i` against image `image` of patch `j`.
    fn pair(&self, i: usize, j: usize, image: &Image) -> f64 {
        let own = &self.patches[i];
        let moved: Vec<Facet>;
        let other = if image.is_the_thing() {
            &self.patches[j]
        } else {
            let of = |f: &Facet| Facet::of(image.of(self.mirrors, &f.corners));
            moved = self.patches[j].iter().map(of).collect();
            &moved
        };
        let see = |a: &Facet, b: &Facet| a.faces(b) && b.faces(a);
        if !own.iter().any(|a| other.iter().any(|b| see(a, b))) {
            return 0.0;
        }
        let hides = |a: V3, b: V3| hidden(&self.things, self.mirrors, a, b);
        // Two small far patches need one line, which is asked for below.
        let far =
            |a: &Facet, b: &Facet| norm(sub(b.centre, a.centre)) > FAR * (a.radius + b.radius);
        let one_line =
            own.len() * other.len() < LOOKS && own.iter().all(|a| other.iter().all(|b| far(a, b)));
        let ask: Hides = match one_line {
            true => Some(&hides),
            false => match look(own, other, &hides) {
                Some(true) => None,
                Some(false) => return 0.0,
                None => Some(&hides),
            },
        };
        let back = |a: V3, b: V3| hides(b, a);
        let ask_back: Hides = ask.map(|_| &back as &dyn Fn(V3, V3) -> bool);
        let mut sum = 0.0;
        for a in own {
            for b in other {
                // The smaller one has the points, the other one is exact.
                sum += if b.area < a.area {
                    exchange(b, a, ask_back, CUTS)
                } else {
                    exchange(a, b, ask, CUTS)
                };
            }
        }
        sum
    }

    /// All pairs, by rows. `None` when stopped.
    pub fn areas(&self, stopped: &dyn Fn() -> bool) -> Option<Vec<f64>> {
        let n = self.patches.len();
        let rows: Vec<Mutex<Vec<f64>>> = (0..n).map(|_| Mutex::new(Vec::new())).collect();
        let (next, stop) = (AtomicUsize::new(0), AtomicBool::new(false));
        let work = |asks: Option<&dyn Fn() -> bool>| loop {
            if asks.is_some_and(|s| s()) {
                stop.store(true, Relaxed);
            }
            let i = next.fetch_add(1, Relaxed);
            if i >= n || stop.load(Relaxed) {
                return;
            }
            let of = |j: usize| self.images.iter().map(|m| self.pair(i, j, m)).sum();
            let row: Vec<f64> = (i..n).map(of).collect();
            *rows[i].lock().expect("no row panics") = row;
        };
        std::thread::scope(|scope| {
            for _ in 1..kangal_limits::threads().min(THREADS) {
                scope.spawn(|| work(None));
            }
            work(Some(stopped));
        });
        if stop.load(Relaxed) {
            return None;
        }
        let mut out = vec![0.0; n * n];
        for (i, row) in rows.into_iter().enumerate() {
            let row = row.into_inner().expect("no row panics");
            for (j, v) in (i..n).zip(row) {
                out[i * n + j] = v;
                out[j * n + i] = v;
            }
        }
        Some(out)
    }
}

/// Looks along some lines between two patches: all open, all closed, or
/// `None` when they differ or no line can be drawn.
fn look(own: &[Facet], other: &[Facet], hides: &dyn Fn(V3, V3) -> bool) -> Option<bool> {
    let point = |of: &[Facet], k: usize| {
        let f = &of[k * of.len() / LOOKS % of.len()];
        let mut by = [0.2; 3];
        by[k % 3] = 0.6;
        (mean(&f.corners, by), f.normal)
    };
    let mut found = None;
    for k in 0..LOOKS {
        let (a, up) = point(own, k);
        // Not the same place on both sides, so the lines cross.
        let (b, down) = point(other, (5 * k + 3) % LOOKS);
        let way = sub(b, a);
        if dot(up, way) <= 0.0 || dot(down, way) >= 0.0 {
            continue;
        }
        let open = !hides(a, b);
        if found.is_some_and(|f| f != open) {
            return None;
        }
        found = Some(open);
    }
    found
}

/// What the numbers miss.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Missed {
    /// The mean over the area of how far the views of a patch are from
    /// making a whole.
    pub mean: f64,
}

/// Rounds that make the views whole.
const ROUNDS: usize = 200;

/// Makes the views of every patch fill its area (`closed`), or no more than
/// that, without a difference between there and back. What an open space
/// lacks goes to the surroundings: the second value, for each patch.
pub(crate) fn make_whole(areas: &mut [f64], own: &[f64], closed: bool) -> (Missed, Vec<f64>) {
    let n = own.len();
    let sum = |a: &[f64], i: usize| a[i * n..(i + 1) * n].iter().sum::<f64>();
    let all: f64 = own.iter().sum();
    let off = |i: usize| {
        let off = sum(areas, i) - own[i];
        if closed {
            off.abs()
        } else {
            off.max(0.0)
        }
    };
    let missed = Missed {
        mean: (0..n).map(off).sum::<f64>() / all,
    };
    let mut factors = vec![1.0f64; n];
    for _ in 0..ROUNDS {
        let mut change = 0.0f64;
        let rows: Vec<f64> = (0..n)
            .map(|i| {
                let row = areas[i * n..(i + 1) * n].iter().zip(&factors);
                factors[i] * row.map(|(a, f)| a * f).sum::<f64>()
            })
            .collect();
        for i in 0..n {
            if rows[i] > own[i] || (closed && rows[i] > 0.0) {
                let by = (own[i] / rows[i]).sqrt();
                factors[i] *= by;
                change = kangal_field::larger(change, (by - 1.0).abs());
            }
        }
        if change < 1e-13 {
            break;
        }
    }
    for i in 0..n {
        for j in 0..n {
            areas[i * n + j] *= factors[i] * factors[j];
        }
    }
    let over = (0..n).map(|i| sum(areas, i) / own[i]).fold(1.0, f64::max);
    areas.iter_mut().for_each(|a| *a /= over);
    let mut left: Vec<f64> = (0..n).map(|i| (own[i] - sum(areas, i)).max(0.0)).collect();
    if closed {
        // The last rounding stays with the patch itself.
        for (i, l) in left.iter_mut().enumerate() {
            areas[i * n + i] += std::mem::take(l);
        }
    }
    (missed, left)
}
