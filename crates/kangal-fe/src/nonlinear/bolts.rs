// SPDX-License-Identifier: AGPL-3.0-or-later
//! Bolts and springs between the points of a model. While a stage leads a
//! bolt its tension is given and its length free; afterwards the length it
//! came to is kept and the tension follows. Each bolt goes its own way, so
//! they can be tightened in turn. Design:
//! `docs/design/nonlinear.md`, "Bolts". With large displacements both turn with
//! the bodies (`turning/`).

use super::turning::{apart, diagonal, Answer, Maker, Turning};
use super::NonlinearError;
use crate::coupling::beam::Beam;
use crate::coupling::{BoltForces, Layout, Model, Six};

/// The stage leads some bolts to a tension.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Pulling {
    /// How far the stage has come.
    pub part: f64,
    /// For each bolt; `None`: it keeps its length.
    pub to: Vec<Option<f64>>,
}

/// The same for one bolt: how far, and where to.
type Aim = Option<(f64, f64)>;

fn aim(pulling: Option<&Pulling>, bolt: usize) -> Aim {
    let own = pulling?;
    Some((own.part, (*own.to.get(bolt)?)?))
}

/// A bolt between two points.
pub(super) struct Shank {
    pub at: [u32; 12],
    beam: Beam,
    stiffness: Vec<f64>,
    pub preload: Option<f64>,
    name: String,
    /// With large displacements.
    turning: Option<Turning>,
}

/// A spring along or about one axis, between two freedoms or to the ground.
struct Spring {
    from: u32,
    to: Option<u32>,
    stiffness: f64,
}

pub(super) struct Bolts {
    pub shanks: Vec<Shank>,
    springs: Vec<Spring>,
    /// The springs with large displacements.
    turning: Vec<(Turning, Six)>,
}

/// What a bolt remembers and does.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct Hold {
    /// The lengthening at which it would pull with nothing.
    pub slack: f64,
    /// The tension at the end of the last step.
    pub tension: f64,
}

impl Shank {
    /// How much longer the bolt is at the displacements `u`.
    fn longer(&self, u: &[f64]) -> f64 {
        if let Some(turning) = &self.turning {
            return turning.motion(u)[0];
        }
        let own = self.at.iter().zip(self.beam.stretch());
        own.map(|(&i, a)| a * u[i as usize]).sum()
    }

    /// The tension: the given part of the way from the old one to where it is
    /// led, or what the length says.
    fn tension(&self, u: &[f64], hold: &Hold, aim: Aim) -> f64 {
        self.pull(self.longer(u), hold, aim)
    }

    /// The same for a bolt so much `longer`.
    fn pull(&self, longer: f64, hold: &Hold, aim: Aim) -> f64 {
        match aim {
            Some((part, to)) => hold.tension + part * (to - hold.tension),
            None => self.beam.axial * (longer - hold.slack),
        }
    }

    /// What it does as a joint that turns, whose middle moved by `motion`.
    fn answer(&self, motion: &Six, hold: &Hold, aim: Aim) -> Answer {
        let mut stiffness = self.beam.from_middle();
        let mut force: Six = std::array::from_fn(|k| stiffness[k] * motion[k]);
        force[0] = self.pull(motion[0], hold, aim);
        if aim.is_some() {
            stiffness[0] = 0.0;
        }
        (force, diagonal(stiffness))
    }
}

impl Bolts {
    /// `turns`: with large displacements.
    pub fn new(
        model: &Model,
        layout: &Layout,
        turns: Option<&Maker>,
    ) -> Result<Bolts, NonlinearError> {
        let bad = || NonlinearError::Input("a bolt or a spring between points is not usable");
        let point = |i: usize| (i < model.points.len()).then(|| layout.of_point(i) as u32);
        let mut shanks = Vec::new();
        for bolt in &model.bolts {
            let ends = bolt.ends.map(point);
            let [Some(a), Some(b)] = ends else {
                return Err(bad());
            };
            let place = bolt.ends.map(|i| model.points[i].place);
            let beam =
                Beam::new(place[0], place[1], &bolt.section, &bolt.material).ok_or_else(bad)?;
            if bolt.preload.is_some_and(|p| !p.is_finite()) {
                return Err(bad());
            }
            let turning = turns.map(|t| t.bolt(bolt.ends, beam.axes()));
            shanks.push(Shank {
                turning: turning.transpose()?,
                at: std::array::from_fn(|i| {
                    if i < 6 {
                        a + i as u32
                    } else {
                        b + i as u32 - 6
                    }
                }),
                stiffness: beam.stiffness().concat(),
                beam,
                preload: bolt.preload,
                name: bolt.name.clone(),
            });
        }
        let (mut springs, mut turning) = (Vec::new(), Vec::new());
        for s in &model.springs {
            let from = point(s.from).ok_or_else(bad)?;
            let to = match s.to {
                Some(to) => Some(point(to).ok_or_else(bad)?),
                None => None,
            };
            if !s.stiffness.iter().all(|k| *k >= 0.0 && k.is_finite()) {
                return Err(bad());
            }
            if let Some(turns) = turns {
                turning.push((turns.spring(s.from, s.to)?, s.stiffness));
                continue;
            }
            for (k, &stiffness) in s.stiffness.iter().enumerate() {
                if stiffness > 0.0 {
                    springs.push(Spring {
                        from: from + k as u32,
                        to: to.map(|t| t + k as u32),
                        stiffness,
                    });
                }
            }
        }
        Ok(Bolts {
            shanks,
            springs,
            turning,
        })
    }

    pub fn groups(&self) -> impl Iterator<Item = Vec<u32>> + '_ {
        let shanks = self.shanks.iter().map(|s| match &s.turning {
            Some(turning) => turning.freedoms(),
            None => s.at.to_vec(),
        });
        let turning = self.turning.iter().map(|t| t.0.freedoms());
        let springs = self.springs.iter();
        let springs = springs.map(|s| std::iter::once(s.from).chain(s.to).collect());
        shanks.chain(turning).chain(springs)
    }

    /// Adds the forces of bolts and springs on the points to `out` and hands
    /// their stiffness to `add`. `pulling`: the stage leads some of them;
    /// `stressed` counts where they turn.
    pub fn push(
        &self,
        u: &[f64],
        holds: &[Hold],
        (pulling, stressed): (Option<&Pulling>, bool),
        out: &mut [f64],
        add: &mut dyn FnMut(&[u32], &[f64]),
    ) {
        for (turning, stiffness) in &self.turning {
            turning.push(u, apart(*stiffness), stressed, out, add);
        }
        for (i, (shank, hold)) in self.shanks.iter().zip(holds).enumerate() {
            let aim = aim(pulling, i);
            if let Some(turning) = &shank.turning {
                let law = |motion: &Six| shank.answer(motion, hold, aim);
                turning.push(u, law, stressed, out, add);
                continue;
            }
            let stretch = shank.beam.stretch();
            let tension = shank.tension(u, hold, aim);
            // The beam without its tension, and the tension as said.
            let along = shank.beam.axial * shank.longer(u);
            for (r, row) in shank.stiffness.chunks_exact(12).enumerate() {
                let own = row.iter().zip(&shank.at);
                let pull: f64 = own.map(|(k, &i)| k * u[i as usize]).sum();
                out[shank.at[r] as usize] -= pull + (tension - along) * stretch[r];
            }
            if aim.is_some() {
                let mut k = shank.stiffness.clone();
                for (r, a) in stretch.iter().enumerate() {
                    for (c, b) in stretch.iter().enumerate() {
                        k[12 * r + c] -= shank.beam.axial * a * b;
                    }
                }
                add(&shank.at, &k);
            } else {
                add(&shank.at, &shank.stiffness);
            }
        }
        for s in &self.springs {
            let k = s.stiffness;
            let there = s.to.map_or(0.0, |t| u[t as usize]);
            let pull = k * (u[s.from as usize] - there);
            out[s.from as usize] -= pull;
            match s.to {
                Some(to) => {
                    out[to as usize] += pull;
                    add(&[s.from, to], &[k, -k, -k, k]);
                }
                None => add(&[s.from], &[k]),
            }
        }
    }

    /// What the bolts keep after a balanced step: where the stage that leads
    /// them ends, the length they came to.
    pub fn keep(&self, u: &[f64], holds: &mut [Hold], pulling: Option<&Pulling>) {
        for (i, (shank, hold)) in self.shanks.iter().zip(holds).enumerate() {
            match aim(pulling, i) {
                Some((part, tension)) if part == 1.0 => {
                    hold.tension = tension;
                    hold.slack = shank.longer(u) - tension / shank.beam.axial;
                }
                Some(_) => {}
                None => hold.tension = shank.tension(u, hold, None),
            }
        }
    }

    /// Everything the bolts carry.
    pub fn carried(&self, u: &[f64], holds: &[Hold], pulling: Option<&Pulling>) -> Vec<BoltForces> {
        let of = |(i, (s, hold)): (usize, (&Shank, &Hold))| {
            let aim = aim(pulling, i);
            let q = match &s.turning {
                Some(turning) => {
                    let on = s.answer(&turning.motion(u), hold, aim).0;
                    s.beam.carried(&on)
                }
                None => {
                    // What the free length takes off the tension.
                    let off = s.beam.axial * s.longer(u) - s.tension(u, hold, aim);
                    (s.beam).end_forces(&s.at.map(|i| u[i as usize]), off)
                }
            };
            BoltForces {
                name: s.name.clone(),
                preload: s.preload,
                tension: q.tension,
                shear: q.shear,
                torque: q.torque,
                bending: q.bending,
            }
        };
        self.shanks.iter().zip(holds).enumerate().map(of).collect()
    }

    pub fn tensions(&self, u: &[f64], holds: &[Hold], pulling: Option<&Pulling>) -> Vec<f64> {
        let all = self.shanks.iter().zip(holds).enumerate();
        all.map(|(i, (s, h))| s.tension(u, h, aim(pulling, i)))
            .collect()
    }
}
