// SPDX-License-Identifier: AGPL-3.0-or-later
//! Sound at given frequencies in a space with walls that swallow sound,
//! mouths and sources. Design: `docs/design/sound.md`, "At given
//! frequencies".
//!
//! The pressure meets `K p - k² (1 - j n) M p + j k sum b B p = f` with the
//! wave number `k`, the loss `n` of the medium, and for every border its ratio
//! `b` ([`Wall`]) and the products `B` of the shape functions on it. In a gas
//! that rubs on narrow walls ([`Filling`]) `k²` is multiplied by its density over
//! its stiffness, and the borders and the sources by its density.

use crate::affine::{self, Affine, Combined, Factors};
use crate::filling::Filling;
use crate::walls::between;
use crate::{SoundError, Space, Wall};
use kangal_field::ElementSearch;
use kangal_linsolve::{c64, Csr};
use std::f64::consts::TAU;

/// Faces of a space, `(element, local face)`.
pub type Faces = Vec<(u32, u8)>;

/// A face that is not rigid.
#[derive(Clone, Debug)]
pub struct Border {
    pub faces: Faces,
    pub wall: Wall,
}

/// What makes the sound. All amplitudes are peak values.
#[derive(Clone, Debug)]
pub enum Moving {
    /// A small body that breathes: the volume it moves per second.
    Point { at: [f64; 3], flow: c64 },
    /// A wall that moves into the space with this velocity.
    Wall { faces: Faces, velocity: c64 },
    /// A plane wave of this pressure comes in through faces; what comes back
    /// leaves there without an echo.
    Wave { faces: Faces, pressure: c64 },
}

/// A source and its course.
#[derive(Clone, Debug)]
pub struct Source {
    pub moving: Moving,
    /// Rising frequencies with factors of the amplitude; empty: the same at
    /// all frequencies.
    pub course: Vec<(f64, f64)>,
}

impl Source {
    pub fn steady(moving: Moving) -> Source {
        Source {
            moving,
            course: Vec::new(),
        }
    }

    fn factor(&self, frequency: f64) -> f64 {
        if self.course.is_empty() {
            1.0
        } else {
            between(&self.course, frequency)
        }
    }
}

/// All that is asked. Faces no border names are rigid.
#[derive(Clone, Debug, Default)]
pub struct Room {
    pub borders: Vec<Border>,
    /// Nodes where the space is wide open: the pressure is zero.
    pub open: Vec<u32>,
    pub sources: Vec<Source>,
    /// What the gas swings in everywhere; `None`: freely.
    pub filling: Option<Filling>,
}

/// The sound at all frequencies.
pub struct Sound {
    pub frequencies: Vec<f64>,
    solution: Combined,
    volume: f64,
    /// For each border its number among the matrices and what turns the
    /// square of the pressure on it into the power it takes, by frequency.
    taken: Vec<(usize, Vec<f64>)>,
}

/// Places of the matrices of the space among those of the equations.
const STIFFNESS: usize = 0;
const MASS: usize = 1;
const FIRST_BORDER: usize = 2;

impl Room {
    pub fn solve(
        &self,
        space: &Space,
        frequencies: &[f64],
        stopped: &dyn Fn() -> bool,
    ) -> Result<Sound, SoundError> {
        self.check(space, frequencies)?;
        let medium = &space.medium;
        // A wave that comes in passes out again as at an endless pipe.
        let endless = self.sources.iter().filter_map(|s| match &s.moving {
            Moving::Wave { faces, .. } => Some((faces, &Wall::Endless)),
            _ => None,
        });
        let borders = self.borders.iter().map(|b| (&b.faces, &b.wall));
        let borders: Vec<(&Faces, &Wall)> = borders.chain(endless).collect();

        let mut held = vec![false; space.mesh.nodes.len()];
        for n in &self.open {
            held[*n as usize] = true;
        }
        let mut matrices = vec![space.stiffness.clone(), space.mass.clone()];
        let mut areas = Vec::with_capacity(borders.len());
        for (faces, _) in &borders {
            let skin = space.skin(faces);
            areas.push(skin.vals.iter().sum::<f64>());
            matrices.push(skin);
        }
        for (t, m) in matrices.iter_mut().enumerate() {
            hold(m, &held, f64::from(u8::from(t == STIFFNESS)));
        }
        let mut forces = Vec::with_capacity(self.sources.len());
        for s in &self.sources {
            let mut f = self.force(space, &s.moving)?;
            f.iter_mut().zip(&held).for_each(|(f, held)| {
                if *held {
                    *f = 0.0;
                }
            });
            forces.push(f);
        }

        let j = c64::new(0.0, 1.0);
        // An endless pipe goes on with what is inside.
        let ratio = |wall: &Wall, f: f64, area: f64| match (&self.filling, wall) {
            (Some(own), Wall::Endless) => c64::new(1.0, 0.0) / own.wave(f).1,
            _ => wall.admittance(f, area, medium),
        };
        let factors = |frequency: &f64| {
            let f = *frequency;
            let w = TAU * f;
            let k = w / medium.speed;
            let one = c64::new(1.0, 0.0);
            let [heavy, stiff] = self.filling.map_or([one; 2], |own| own.ratios(f));
            let turns = c64::new(-k * k, k * k * medium.loss) * heavy / stiff;
            let mut own = vec![one, turns];
            let walls = borders.iter().zip(&areas);
            own.extend(walls.map(|((_, wall), area)| j * k * heavy * ratio(wall, f, *area)));
            let forces = self.sources.iter().map(|s| {
                let size = match &s.moving {
                    Moving::Point { flow, .. } => j * w * medium.density * *flow,
                    Moving::Wall { velocity, .. } => j * w * medium.density * *velocity,
                    Moving::Wave { pressure, .. } => {
                        j * 2.0 * k * *pressure * ratio(&Wall::Endless, f, 0.0)
                    }
                };
                size * heavy * s.factor(f)
            });
            Factors {
                frequency: f,
                forces: forces.collect(),
                matrices: own,
            }
        };
        let at: Vec<Factors> = frequencies.iter().map(factors).collect();
        let solution = affine::solve(&Affine { matrices, forces }, &at, stopped)?;
        let taken = borders[..self.borders.len()].iter().zip(&areas).enumerate();
        let taken = taken.map(|(i, ((_, wall), area))| {
            let of = |f: &f64| 0.5 * ratio(wall, *f, *area).re / medium.impedance();
            (FIRST_BORDER + i, frequencies.iter().map(of).collect())
        });
        Ok(Sound {
            frequencies: frequencies.to_vec(),
            solution,
            volume: space.volume,
            taken: taken.collect(),
        })
    }

    fn check(&self, space: &Space, frequencies: &[f64]) -> Result<(), SoundError> {
        let bad = |what: &str| Err(SoundError::BadValue(what.into()));
        if frequencies.iter().any(|f| !(*f > 0.0 && f.is_finite())) {
            return bad("a frequency");
        }
        if frequencies.windows(2).any(|w| w[0] >= w[1]) {
            return bad("a list of frequencies that does not rise");
        }
        if let Some(own) = &self.filling {
            own.check()?;
        }
        let count = space.mesh.nodes.len();
        if let Some(n) = self.open.iter().find(|n| **n as usize >= count) {
            return Err(SoundError::BadReference(format!("node {n}")));
        }
        let elements = space.mesh.blocks[0].len();
        let there = |faces: &Faces| {
            !faces.is_empty() && (faces.iter()).all(|(e, f)| (*e as usize) < elements && *f < 4)
        };
        for b in &self.borders {
            b.wall.check()?;
            if !there(&b.faces) {
                return Err(SoundError::BadReference("a face of a wall".into()));
            }
        }
        for s in &self.sources {
            let size = match &s.moving {
                Moving::Point { flow, at } => {
                    if at.iter().any(|x| !x.is_finite()) {
                        return bad("the place of a source");
                    }
                    flow
                }
                Moving::Wall { faces, velocity } if there(faces) => velocity,
                Moving::Wave { faces, pressure } if there(faces) => pressure,
                _ => return Err(SoundError::BadReference("a face of a source".into())),
            };
            let rising = s.course.windows(2).all(|w| w[0].0 < w[1].0);
            let finite = s.course.iter().all(|c| c.0.is_finite() && c.1.is_finite());
            if !(size.is_finite() && rising && finite) {
                return bad("the size of a source");
            }
        }
        Ok(())
    }

    /// The right side for a source of size one.
    fn force(&self, space: &Space, moving: &Moving) -> Result<Vec<f64>, SoundError> {
        match moving {
            Moving::Wall { faces, .. } | Moving::Wave { faces, .. } => Ok(space.weights(faces)),
            Moving::Point { at, .. } => {
                let mut out = vec![0.0; space.mesh.nodes.len()];
                for (n, w) in space.at(*at)? {
                    out[n as usize] = w;
                }
                Ok(out)
            }
        }
    }
}

impl Space<'_> {
    /// The nodes around a point and their weights in the pressure there. A
    /// point outside, up to the size of an element, is taken to the wall.
    pub fn at(&self, point: [f64; 3]) -> Result<Vec<(u32, f64)>, SoundError> {
        let outside = || SoundError::BadReference(format!("the point {point:.4?} in the space"));
        let search = ElementSearch::new(self.mesh).map_err(|_| SoundError::BadMesh)?;
        let place = search.locate(point).ok_or_else(outside)?;
        if !(place.distance <= self.fineness.longest) {
            return Err(outside());
        }
        Ok(search.weights(&place).collect())
    }
}

/// Rows and columns of held nodes are emptied, with `diagonal` in the middle.
pub(crate) fn hold(a: &mut Csr, held: &[bool], diagonal: f64) {
    for r in 0..a.nrows {
        for k in a.indptr[r]..a.indptr[r + 1] {
            let c = a.indices[k] as usize;
            if held[r] || held[c] {
                a.vals[k] = if r == c { diagonal } else { 0.0 };
            }
        }
    }
}

impl Sound {
    /// The pressure at all nodes at frequency number `i`.
    pub fn pressure(&self, i: usize) -> Vec<c64> {
        self.solution.at(i)
    }

    /// The pressure at a place ([`Space::at`]) or a mean, over all
    /// frequencies.
    pub fn read(&self, weights: &[(u32, f64)]) -> Vec<c64> {
        self.solution.read(weights)
    }

    /// The mean over the space of the size of the pressure, squared; a peak
    /// value as all pressures. Over all frequencies.
    pub fn mean_square(&self) -> Vec<f64> {
        let all = self.solution.square(MASS);
        all.into_iter().map(|s| s.max(0.0) / self.volume).collect()
    }

    /// The power border number `i` takes, over all frequencies.
    pub fn taken(&self, i: usize) -> Vec<f64> {
        let (matrix, by) = &self.taken[i];
        let square = self.solution.square(*matrix);
        square.iter().zip(by).map(|(s, b)| s * b).collect()
    }

    /// Full solutions that were needed for all frequencies.
    pub fn solutions(&self) -> usize {
        self.solution.solutions()
    }

    /// The largest remainder of the equations, as a part of what moves.
    pub fn remainder(&self) -> f64 {
        self.solution.remainder
    }
}

#[cfg(test)]
#[path = "room_tests.rs"]
mod tests;
