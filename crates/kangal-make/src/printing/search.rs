// SPDX-License-Identifier: AGPL-3.0-or-later
//! The best way up by what matters to the user (docs/design/additive.md,
//! "Which way up"): the support, the height, how rough the steps of the
//! layers leave the skin, and the area that hangs. Directions all round the
//! part are tried, then small turns about the best of them.

use super::orient::{standing, way, Way};
use super::wishes::{Against, NotDown, Wishes};
use crate::part::Part;
use crate::shop::PrintLimits;
use glam::{DQuat, DVec3};

/// Best ones that are looked at more closely.
const CLOSER: usize = 3;
/// Turns tried around such a one, and how often they are halved.
const TURNS: usize = 6;
const HALVED: usize = 3;
/// Closer than this it is the same way (cosine of about 1°).
const SAME: f64 = 0.99985;

/// How much each thing counts, 0: not at all.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Weights {
    /// Support material and the time it takes.
    pub support: f64,
    pub height: f64,
    /// The steps of the layers on sloping faces.
    pub steps: f64,
    /// Faces that hang and will be rough below.
    pub hanging: f64,
}

/// A way up with what counts.
#[derive(Clone, Debug)]
pub struct Rated {
    pub way: Way,
    /// The mean height of the steps on the skin, mm.
    pub steps: f64,
    /// mm²
    pub hanging: f64,
    /// 0: nothing could be better.
    pub score: f64,
    /// What of the faces to be kept clean speaks against it.
    pub against: Vec<Against>,
}

impl Rated {
    /// How much of the faces to be kept clean is touched, mm².
    pub fn touched(&self) -> f64 {
        self.against.iter().map(Against::area).sum()
    }
}

/// The mean height of the steps layers of `layer` mm leave on the skin: on a
/// face leaning by `a` the cusps are `layer · cos a` high; one that lies flat
/// has none (Dolenc and Mäkelä, "Slicing procedures for layered
/// manufacturing techniques", 1994).
pub fn steps(part: &Part, up: DVec3, layer: f64) -> f64 {
    let (mut sum, mut whole) = (0.0, 0.0);
    for s in &part.spots {
        let slope = s.n.dot(up).abs();
        whole += s.area;
        if slope < 0.99999 {
            sum += s.area * slope * layer;
        }
    }
    sum / f64::max(whole, f64::MIN_POSITIVE)
}

/// `count` directions spread evenly over a sphere (a Fibonacci spiral).
fn spread(count: usize) -> impl Iterator<Item = DVec3> {
    let golden = std::f64::consts::PI * (3.0 - 5f64.sqrt());
    (0..count).map(move |n| {
        let z = 1.0 - (2.0 * n as f64 + 1.0) / count as f64;
        let (s, c) = (golden * n as f64).sin_cos();
        let r = (1.0 - z * z).sqrt();
        DVec3::new(r * c, r * s, z)
    })
}

struct Search<'a> {
    part: &'a Part<'a>,
    limits: &'a PrintLimits,
    layer: f64,
    weights: Weights,
    wishes: &'a Wishes,
    /// What the scores are measured by, so that numbers of different kinds
    /// can be added: the volume of the part, its longest way, the height of
    /// a layer and its skin.
    whole: [f64; 4],
}

impl Search<'_> {
    fn rate(&self, up: DVec3) -> Rated {
        let way = way(self.part, self.limits, up);
        let hanging = way.hanging.hanging.iter().map(|h| h.area).sum();
        let steps = steps(self.part, up, self.layer);
        let w = &self.weights;
        let score = [
            (w.support, self.limits.support * way.hanging.below),
            (w.height, way.size[2]),
            (w.steps, steps),
            (w.hanging, hanging),
        ];
        let score = score.iter().zip(self.whole);
        Rated {
            score: score.map(|((w, v), whole)| w * v / whole).sum::<f64>()
                + self.wishes.score(self.part, up, self.layer),
            against: self.wishes.against(&way),
            way,
            steps,
            hanging,
        }
    }
}

/// What fits first, then what touches least of the faces to be kept clean.
fn order(all: &mut [Rated]) {
    all.sort_by(|a, b| {
        (b.way.fits.cmp(&a.way.fits))
            .then(a.touched().total_cmp(&b.touched()))
            .then(a.score.total_cmp(&b.score))
    });
}

/// Tries the ways the part stands on its faces and axes and `more` others
/// all round, the best first. `stopped` ends it with what is known.
pub fn search(
    part: &Part,
    limits: &PrintLimits,
    layer: f64,
    weights: Weights,
    more: usize,
    stopped: &dyn Fn() -> bool,
) -> Vec<Rated> {
    let none = Wishes::default();
    // Without a face to lie down nothing can be refused.
    search_with(part, limits, layer, (weights, &none), more, stopped).unwrap_or_default()
}

/// [`search`] with wishes about single faces. Ways that touch a clean face
/// come after all others, the least touched first.
pub fn search_with(
    part: &Part,
    limits: &PrintLimits,
    layer: f64,
    (weights, wishes): (Weights, &Wishes),
    more: usize,
    stopped: &dyn Fn() -> bool,
) -> Result<Vec<Rated>, NotDown> {
    let some = |v: f64| v.max(f64::MIN_POSITIVE);
    let own = Search {
        part,
        limits,
        layer,
        weights,
        wishes,
        whole: [
            some(part.mesh.volume().abs()),
            some((part.hi - part.lo).length()),
            some(layer),
            some(part.mesh.area()),
        ],
    };
    if let Some(up) = wishes.forced(part)? {
        return Ok(vec![own.rate(up)]);
    }
    let mut all: Vec<Rated> = Vec::new();
    let put = |all: &mut Vec<Rated>, up: DVec3| {
        let known = all.iter().any(|r| r.way.up.dot(up) > SAME);
        if !known && !stopped() {
            all.push(own.rate(up));
        }
    };
    for up in standing(part).into_iter().chain(spread(more)) {
        put(&mut all, up);
    }
    order(&mut all);
    if more > 0 {
        let wide = (4.0 * std::f64::consts::PI / more as f64).sqrt();
        let best: Vec<DVec3> = all.iter().take(CLOSER).map(|r| r.way.up).collect();
        for mut up in best {
            let mut turn = 0.5 * wide;
            for _ in 0..HALVED {
                let side = up.any_orthonormal_vector();
                for n in 0..TURNS {
                    let round = std::f64::consts::TAU * n as f64 / TURNS as f64;
                    let axis = DQuat::from_axis_angle(up, round) * side;
                    put(&mut all, DQuat::from_axis_angle(axis, turn) * up);
                }
                // On from the best one near it.
                let near = all.iter().filter(|r| r.way.up.dot(up) > (1.5 * turn).cos());
                let least = |a: &&Rated, b: &&Rated| {
                    let touched = a.touched().total_cmp(&b.touched());
                    touched.then(a.score.total_cmp(&b.score))
                };
                if let Some(b) = near.min_by(least) {
                    up = b.way.up;
                }
                turn *= 0.5;
            }
        }
        order(&mut all);
    }
    Ok(all)
}
