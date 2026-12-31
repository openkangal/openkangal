// SPDX-License-Identifier: AGPL-3.0-or-later
//! The search behind Find Sizes (docs/design/find-sizes.md): numbers within
//! limits that make a design lightest or give it a wished volume. It knows
//! nothing of parts: `make` says what a design weighs, or that it cannot be.

use kangal_calibrate::search::lowest;
use std::cell::RefCell;

/// What a design is judged by.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Weighed {
    /// kg.
    pub mass: f64,
    /// mm².
    pub area: f64,
    /// mm³.
    pub volume: f64,
}

/// What there is to be as little of as can be.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Least {
    #[default]
    Mass,
    Area,
}

impl Least {
    fn of(self, w: &Weighed) -> f64 {
        match self {
            Least::Mass => w.mass,
            Least::Area => w.area,
        }
    }
}

/// The limits of one size, where it is now, and the step it is found to.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Range {
    pub from: f64,
    pub to: f64,
    pub now: f64,
    pub step: f64,
}

impl Range {
    fn within(&self, x: f64) -> f64 {
        x.clamp(self.from, self.to)
    }

    /// On the step: the found sizes are then numbers one can write into a
    /// drawing, and places closer than that are one design, made once.
    fn stepped(&self, x: f64) -> f64 {
        self.within((x / self.step).round() * self.step)
    }

    fn at(&self, share: f64) -> f64 {
        self.from + share * (self.to - self.from)
    }
}

pub struct Wish<'a> {
    pub sizes: &'a [Range],
    pub least: Least,
    /// The volume every design has: the last size is set so that it does.
    pub volume: Option<f64>,
    /// How many designs may be made.
    pub most: usize,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Found {
    pub values: Vec<f64>,
    pub is: Weighed,
    /// How many designs were made or refused.
    pub tried: usize,
    /// All designs that could be were as good as each other.
    pub all_alike: bool,
    /// The designs that may be made were used up before the search was done.
    pub cut_short: bool,
}

/// How close the volume comes to the wished one, as a share of it.
const VOLUME_WITHIN: f64 = 1.0e-7;

struct Trials<'a, F> {
    wish: &'a Wish<'a>,
    make: F,
    tried: usize,
    /// The last size that gave the wished volume: the next one is near.
    last: f64,
    /// Every place that was judged, and the design there.
    known: Vec<(Vec<f64>, Option<(Vec<f64>, Weighed)>)>,
}

impl<F: FnMut(&[f64]) -> Option<Weighed>> Trials<'_, F> {
    fn design(&mut self, values: &[f64]) -> Option<Weighed> {
        if self.tried >= self.wish.most {
            return None;
        }
        self.tried += 1;
        (self.make)(values)
    }

    fn judge(&mut self, free: &[f64]) -> f64 {
        let on_step = free.iter().zip(self.wish.sizes);
        let free: Vec<f64> = on_step.map(|(x, r)| r.stepped(*x)).collect();
        let least = self.wish.least;
        if let Some((_, known)) = self.known.iter().find(|k| k.0 == free) {
            return known.as_ref().map_or(f64::INFINITY, |k| least.of(&k.1));
        }
        let made = match self.wish.volume {
            Some(volume) => self.with_volume(&free, volume),
            None => self.design(&free).map(|w| (free.clone(), w)),
        };
        let value = made.as_ref().map_or(f64::INFINITY, |k| least.of(&k.1));
        self.known.push((free, made));
        value
    }

    /// The design with the sizes `free` whose last size gives `volume`.
    ///
    /// The volume is met by solving for one size and not by a price on
    /// missing it: a price leaves it off by a little, and nobody can say how
    /// high it must be.
    fn with_volume(&mut self, free: &[f64], volume: f64) -> Option<(Vec<f64>, Weighed)> {
        let range = *self.wish.sizes.last()?;
        let with = |t: f64| [free, &[t]].concat();
        let is_met = |off: f64| off.abs() <= VOLUME_WITHIN * volume;
        let look = |s: &mut Self, t: f64| {
            let w = s.design(&with(t))?;
            Some((t, w.volume - volume, w))
        };
        // Along the chord from where the last design had it: most volumes
        // grow nearly evenly with a size, so this takes three or four.
        let near = self.last;
        let mut a = look(self, near);
        let aside = 0.02 * (range.to - range.from);
        let beside = match near + aside > range.to {
            true => near - aside,
            false => near + aside,
        };
        let mut b = match a {
            Some(p) if is_met(p.1) => None,
            Some(_) => look(self, beside),
            None => None,
        };
        for _ in 0..8 {
            let (Some(p), Some(q)) = (a, b) else { break };
            if is_met(q.1) {
                break;
            }
            let next = range.within(q.0 - q.1 * (q.0 - p.0) / (q.1 - p.1));
            if !next.is_finite() || next == q.0 {
                break;
            }
            (a, b) = (b, look(self, next));
        }
        if let Some(p) = [a, b].into_iter().flatten().find(|p| is_met(p.1)) {
            self.last = p.0;
            return Some((with(p.0), p.2));
        }
        // Else between two designs, one with too little and one with too
        // much. Where an end of the limits cannot be made, look in between.
        let ends = [look(self, range.from), look(self, range.to)];
        let mut line: Vec<_> = vec![ends[0]];
        if ends.iter().any(Option::is_none) {
            line.extend((1..6).map(|k| look(self, range.at(f64::from(k) / 6.0))));
        }
        line.push(ends[1]);
        let line: Vec<_> = line.into_iter().flatten().collect();
        let met = line.iter().find(|p| is_met(p.1)).copied();
        let pair = (line.windows(2)).find(|w| (w[0].1 > 0.0) != (w[1].1 > 0.0));
        let found = match (met, pair) {
            (Some(p), _) => p,
            (None, None) => return None,
            (None, Some(pair)) => {
                let (mut p, mut q) = (pair[0], pair[1]);
                // The chord, with the end that stays counted half
                // (the Illinois rule), so that both ends close in.
                let (mut fp, mut fq) = (p.1, q.1);
                let mut found = None;
                for _ in 0..40 {
                    let m = look(self, (p.0 * fq - q.0 * fp) / (fq - fp))?;
                    if is_met(m.1) {
                        found = Some(m);
                        break;
                    }
                    if (m.1 > 0.0) == (q.1 > 0.0) {
                        (q, fq, fp) = (m, m.1, 0.5 * fp);
                    } else {
                        (p, q) = (q, m);
                        (fp, fq) = (p.1, m.1);
                    }
                }
                found?
            }
        };
        self.last = found.0;
        Some((with(found.0), found.2))
    }
}

/// The best design within the limits; `None`: none of those tried could be
/// made.
///
/// From the design as it is, downhill without slopes (Nelder and Mead 1965),
/// again from the best place with ever shorter first steps. That search alone
/// folds up at a limit that only says yes or no (a check of the part, a
/// fillet that no longer fits): it then looks in many directions round the
/// best place as well, each time others, as mesh searches do (Audet and
/// Dennis 2006).
pub fn best(wish: &Wish, make: impl FnMut(&[f64]) -> Option<Weighed>) -> Option<Found> {
    let free = match wish.volume {
        Some(_) => wish.sizes.len().checked_sub(1)?,
        None => wish.sizes.len(),
    };
    let ranges = &wish.sizes[..free];
    let trials = RefCell::new(Trials {
        wish,
        make,
        tried: 0,
        last: wish.sizes.last().map_or(0.0, |r| r.within(r.now)),
        known: Vec::new(),
    });
    let judge = |x: &[f64]| trials.borrow_mut().judge(x);

    let mut at: Vec<f64> = ranges.iter().map(|r| r.within(r.now)).collect();
    let mut value = judge(&at);
    for share in [0.5, 0.25, 0.75, 0.0, 1.0] {
        if value.is_finite() {
            break;
        }
        at = ranges.iter().map(|r| r.at(share)).collect();
        value = judge(&at);
    }
    if !value.is_finite() {
        return None;
    }

    let mut share = 0.25;
    let mut turn = 0_u32;
    let is_better = |new: f64, old: f64| new < old - 1.0e-10 * old.abs();
    while free > 0 && ranges.iter().any(|r| share * (r.to - r.from) >= r.step) {
        let before = value;
        turn += 1;
        let steps: Vec<f64> = (ranges.iter().zip(&at))
            .map(|(r, x)| {
                let s = r.step.max(share * (r.to - r.from));
                let up = if turn % 2 == 1 {
                    x + s <= r.to
                } else {
                    x - s < r.from
                };
                if up {
                    s
                } else {
                    -s
                }
            })
            .collect();
        let (x, v) = lowest(&at, &steps, judge);
        if is_better(v, value) {
            (at, value) = (x, v);
        }
        if free > 1 {
            for k in 0..8 * free as u32 {
                let x: Vec<f64> = (at.iter().zip(&steps).enumerate())
                    .map(|(i, (x, s))| x + s * scattered(turn * 64 + k, i as u32))
                    .collect();
                let v = judge(&x);
                if is_better(v, value) {
                    (at, value) = (x, v);
                }
            }
        }
        if !is_better(value, before) {
            share *= 0.2;
        }
        if trials.borrow().tried >= wish.most {
            break;
        }
    }

    let trials = trials.into_inner();
    let made = || trials.known.iter().filter_map(|k| k.1.as_ref());
    let worth = |w: &Weighed| wish.least.of(w);
    let (values, is) = made().min_by(|a, b| worth(&a.1).total_cmp(&worth(&b.1)))?;
    let worst = made().map(|k| worth(&k.1)).reduce(f64::max)?;
    Some(Found {
        values: values.clone(),
        is: *is,
        tried: trials.tried,
        all_alike: made().count() > 1 && worst - worth(is) <= 1.0e-6 * worst.abs(),
        cut_short: trials.tried >= wish.most,
    })
}

/// A number from -1 to 1, spread evenly over `k`, another row for every `i`;
/// always the same one, so that a search can be done again.
fn scattered(k: u32, i: u32) -> f64 {
    // Whole multiples of roots of primes, less their whole part (Weyl).
    const ROOTS: [f64; 6] = [
        0.414_213_562_373_095,
        0.732_050_807_568_877,
        0.236_067_977_499_790,
        0.645_751_311_064_591,
        0.316_624_790_355_400,
        0.605_551_275_463_989,
    ];
    let root = ROOTS[i as usize % ROOTS.len()];
    2.0 * (f64::from(k + 1) * root).fract() - 1.0
}

#[cfg(test)]
#[path = "seeking_tests.rs"]
mod tests;
