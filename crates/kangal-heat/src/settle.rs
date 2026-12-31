// SPDX-License-Identifier: AGPL-3.0-or-later
//! The rounds in which the temperatures settle: each solves the equations as
//! they are at the temperatures so far. Design: `docs/design/heat.md`,
//! "Solution".

use crate::curve::Moment;
use crate::equations::Equations;
use crate::error::HeatError;
use crate::mixed::Mixed;
use crate::model::HeatMaterial;
use crate::radiation::Coupling;
use crate::result::Note;
use crate::system::{Assembled, System};
use crate::SolveOptions;

/// Heat that the bodies take up during a step, in the form of the implicit
/// steps: `(heat between `from` and now) / time - known` at each freedom.
pub(crate) struct Storing<'a> {
    pub from: &'a [f64],
    pub time: f64,
    pub known: &'a [f64],
}

/// Heat (mW) at each freedom that follows from all temperatures at once.
pub(crate) type Feed<'s> = Box<dyn FnMut(Moment, &[f64]) -> Result<Vec<f64>, HeatError> + 's>;

/// The state of the equations at a model's temperatures.
pub(crate) struct Settler<'s, 'o> {
    pub system: &'s System<'s>,
    equations: Equations<'o>,
    options: SolveOptions<'o>,
    linear: bool,
    /// Heat that is cut back at a temperature makes the first rounds swing
    /// about the kink; once one lies on the right side it goes on whole.
    recovers: bool,
    /// The temperatures of the materials, when they are not what is solved
    /// for.
    pub laws: Option<Vec<f64>>,
    pub feed: Option<Feed<'s>>,
    /// What is fed answers the temperatures strongly: the next ones are made of
    /// all the rounds so far.
    pub mixes: bool,
    /// What came from `feed` the last time, mW.
    pub fed: f64,
    assembled: Assembled,
    out: Vec<f64>,
}

/// How the rounds went.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Settled {
    pub rounds: usize,
    /// The last change, K; of equations that are solved once the change a
    /// second round would make.
    pub change: f64,
}

impl<'s, 'o> Settler<'s, 'o> {
    pub fn new(
        system: &'s System<'s>,
        options: &SolveOptions<'o>,
    ) -> Result<Settler<'s, 'o>, HeatError> {
        Ok(Settler {
            system,
            equations: Equations::new(&system.pattern, &system.holds, options)?,
            options: *options,
            linear: system.is_linear(),
            recovers: system.follows_warmth(),
            laws: None,
            feed: None,
            mixes: false,
            fed: 0.0,
            assembled: Assembled {
                matrix: Vec::new(),
                load: Vec::new(),
                couplings: Vec::new(),
            },
            out: vec![0.0; system.size()],
        })
    }

    /// Brings `t` to the state in balance at `moment`, with the regulated loads
    /// as they are ([`Settler::settle`] finds them too).
    pub(crate) fn rounds(
        &mut self,
        moment: Moment,
        storing: Option<&Storing>,
        t: &mut [f64],
    ) -> Result<Settled, HeatError> {
        for (i, t) in t.iter_mut().enumerate() {
            if let Some(held) = self.system.held(i, moment) {
                *t = held;
            }
        }
        let mut last = vec![0.0; t.len()];
        let (mut before, mut part) = (f64::MAX, 1.0f64);
        let mut mixed = self.mixes.then(Mixed::default);
        for round in 1..=self.options.rounds {
            let missing = self.missing(moment, storing, t)?;
            let mut change = self.equations.solve(&self.assembled, &missing)?;
            // Swinging to and fro: go only part of the way.
            let back: f64 = change.iter().zip(&last).map(|(a, b)| a * b).sum();
            let size = largest(&change);
            if let Some(mixed) = &mut mixed {
                change = mixed.next(t, change);
            } else if back < 0.0 && size > 0.5 * before {
                part = (0.5 * part).max(0.1);
            } else if back > 0.0 && self.recovers {
                part = (2.0 * part).min(1.0);
            }
            for (i, (t, c)) in t.iter_mut().zip(&mut change).enumerate() {
                *c *= part;
                let next = match storing {
                    Some(_) => self.system.warmer(i, *t, *c),
                    None => *t + *c,
                };
                *c = next - *t;
                *t = next;
            }
            if !size.is_finite() {
                break;
            }
            // With laws at given temperatures what is fed is given too.
            if self.laws.is_some() || (self.feed.is_none() && self.linear) {
                return Ok(Settled {
                    rounds: 1,
                    change: 0.0,
                });
            }
            if size <= self.options.settled {
                return Ok(Settled {
                    rounds: round,
                    change: size,
                });
            }
            (last, before) = (change, size);
        }
        Err(HeatError::NotSettled {
            time: None,
            change: before,
        })
    }

    /// Brings the freedoms that are not held into balance with the others as
    /// `t` has them; for equations that do not change with `t`.
    pub fn follow(&mut self, moment: Moment, t: &mut [f64]) -> Result<(), HeatError> {
        let missing = self.missing(moment, None, t)?;
        let change = self.equations.solve(&self.assembled, &missing)?;
        t.iter_mut().zip(change).for_each(|(t, c)| *t += c);
        Ok(())
    }

    /// The heat missing at each freedom, with the matrix for the next round
    /// left in `assembled`.
    fn missing(
        &mut self,
        moment: Moment,
        storing: Option<&Storing>,
        t: &[f64],
    ) -> Result<Vec<f64>, HeatError> {
        let (system, a) = (self.system, &mut self.assembled);
        system.assemble(moment, t, self.laws.as_deref(), self.options.stopped, a)?;
        if let Some(feed) = &mut self.feed {
            let heat = feed(moment, t)?;
            self.fed = heat.iter().sum();
            a.load.iter_mut().zip(heat).for_each(|(l, q)| *l += q);
        }
        system.pattern.times(&a.matrix, t, &mut self.out);
        let mut missing: Vec<f64> = a.load.iter().zip(&self.out).map(|(f, k)| f - k).collect();
        if let Some(s) = storing {
            for (i, m) in missing.iter_mut().enumerate() {
                *m += s.known[i] - system.warmed(i, s.from[i], t[i]) / s.time;
                a.matrix[system.pattern.diagonal[i] as usize] += system.capacity(i, t[i]) / s.time;
            }
        }
        Ok(missing)
    }

    /// How the enclosures couple the temperatures last looked at.
    pub fn couplings(&self) -> &[Coupling] {
        &self.assembled.couplings
    }

    /// The heat that enters the bodies at each freedom from outside the
    /// equations (through the given temperatures), and the size of the
    /// numbers this is a difference of. `taken` is the heat each freedom
    /// takes up, mW.
    pub fn unbalanced(
        &mut self,
        moment: Moment,
        t: &[f64],
        taken: Option<&[f64]>,
    ) -> Result<(Vec<f64>, f64), HeatError> {
        let missing = self.missing(moment, None, t)?;
        let size = self
            .system
            .pattern
            .times(&self.assembled.matrix, t, &mut self.out);
        let of = |(i, m): (usize, f64)| taken.map_or(0.0, |s| s[i]) - m;
        Ok((missing.into_iter().enumerate().map(of).collect(), size))
    }
}

pub(crate) fn largest(values: &[f64]) -> f64 {
    // A number that is none counts as endless.
    let size = |v: &f64| if v.is_nan() { f64::INFINITY } else { v.abs() };
    values.iter().map(size).fold(0.0, f64::max)
}

impl System<'_> {
    /// What 1 mm³ of rod `r` stores; behind the rods come the outsides of
    /// layers, which have their heat in `extra`.
    fn rod_stores(&self, r: usize) -> f64 {
        self.model.rods.get(r).map_or(0.0, |r| r.capacity)
    }

    /// The body of freedom `i`, or its rod.
    fn owner(&self, i: usize) -> Result<usize, usize> {
        let bodies = self.model.bodies.len();
        if i < self.offsets[bodies] {
            Ok(self.offsets.partition_point(|o| *o <= i) - 1)
        } else {
            Err((i - self.offsets[bodies]) / 2)
        }
    }

    /// mJ that freedom `i` takes up between two temperatures.
    pub(crate) fn warmed(&self, i: usize, from: f64, to: f64) -> f64 {
        let per_volume = match self.owner(i) {
            Ok(b) => {
                let c = self.model.bodies[b].material.capacity.as_ref();
                c.map_or(0.0, |c| c.integral(from, to))
            }
            Err(r) => self.rod_stores(r) * (to - from),
        };
        self.lumps[i] * per_volume + self.extra[i] * (to - from)
    }

    /// Where freedom `i` gets from `t` with the heat its capacity there
    /// needs for the change `c`. A jump of the capacity on the way, as where
    /// it melts, then holds it back at once.
    fn warmer(&self, i: usize, t: f64, c: f64) -> f64 {
        let varying = |b: usize| {
            let own = self.model.bodies[b].material.capacity.as_ref();
            own.filter(|c| !c.is_constant())
        };
        match self.owner(i).ok().and_then(varying) {
            Some(curve) if c != 0.0 && self.holds[i].is_none() => curve.after(t, curve.at(t) * c),
            _ => t + c,
        }
    }

    /// mJ/K of freedom `i` at `t`.
    pub(crate) fn capacity(&self, i: usize, t: f64) -> f64 {
        let per_volume = match self.owner(i) {
            Ok(b) => {
                let c = self.model.bodies[b].material.capacity.as_ref();
                c.map_or(0.0, |c| c.at(t))
            }
            Err(r) => self.rod_stores(r),
        };
        self.lumps[i] * per_volume + self.extra[i]
    }

    /// Notes on the bodies whose temperatures `lowest` and `highest` left
    /// the range of their material.
    pub(crate) fn outside(&self, reached: &[[f64; 2]]) -> Vec<Note> {
        let bodies = self.model.bodies.iter().zip(reached);
        let mut out: Vec<Note> = bodies
            .filter_map(|(b, reached)| outside(&b.name, &b.material, *reached))
            .collect();
        for s in &self.model.sources {
            let crate::Strength::ByTemperature(curve) = &s.strength else {
                continue;
            };
            let own = s.bodies.iter().map(|b| reached[*b]);
            let own = own.reduce(|a, b| [a[0].min(b[0]), a[1].max(b[1])]);
            let known = curve.range().zip(own);
            let beyond = known.filter(|(g, r)| r[0] < g[0] || r[1] > g[1]);
            out.extend(beyond.map(|(given, reached)| Note::OutsideTable {
                source: s.name.clone(),
                given,
                reached,
            }));
        }
        out
    }

    /// The lowest and the highest temperature of each body.
    pub(crate) fn ranges(&self, t: &[f64]) -> Vec<[f64; 2]> {
        let of = |w: &[usize]| {
            t[w[0]..w[1]]
                .iter()
                .fold([f64::MAX, f64::MIN], |r, t| [r[0].min(*t), r[1].max(*t)])
        };
        self.offsets[..=self.model.bodies.len()]
            .windows(2)
            .map(of)
            .collect()
    }
}

/// A note when the temperatures `reached` by the body `name`, the lowest and
/// the highest, left the range of its material.
pub(crate) fn outside(name: &str, m: &HeatMaterial, reached: [f64; 2]) -> Option<Note> {
    let curves = m.conductivity.curves().iter().chain(&m.capacity);
    let ranges = curves.filter_map(|c| c.range());
    let given = ranges.reduce(|a, b| [a[0].max(b[0]), a[1].min(b[1])])?;
    (reached[0] < given[0] || reached[1] > given[1]).then(|| Note::OutsideMaterial {
        body: name.to_string(),
        given,
        reached,
    })
}
