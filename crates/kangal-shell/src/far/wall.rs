// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a wall answers to its strains when it is bent far: as its layers do,
//! yielding through the thickness, or as a cloth that only pulls
//! (docs/design/shells-and-beams.md, "Bent far").

use super::bow::{more, with_bows, Bow};
use super::cloth;
use crate::element::{add_product, add_row, Element, Station, UNKNOWNS};
use crate::layers::{Layers, Stiffness};
use kangal_fe::nonlinear::point::{freed, OwnLaw, PointFault, PointStep, SHEET};
use kangal_field::gauss;

/// How the walls of a set of layers answer.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Walls {
    /// As the layers say, without an end.
    #[default]
    Elastic,
    /// The law at so many points through the thickness; only for one layer.
    Yielding { law: OwnLaw, points: usize },
    /// The same where the wall is not alike through its thickness: a law for each
    /// of [`Walls::places`], all of one kind.
    Hardened { laws: Vec<OwnLaw>, points: usize },
    /// It folds where it is pressed instead of carrying that.
    Cloth,
}

impl Walls {
    /// Where the points through the thickness lie, from the lower side (0) to the
    /// upper one (1); both sides with the middle between them come last.
    pub fn places(points: usize) -> Vec<f64> {
        let inside = gauss(points).into_iter().map(|[x, _]| 0.5 + 0.5 * x);
        inside.chain([0.0, 0.5, 1.0]).collect()
    }

    pub fn yields(&self) -> bool {
        self.points().is_some()
    }

    /// Points that count, of a wall that yields.
    pub(super) fn points(&self) -> Option<usize> {
        match self {
            Walls::Yielding { points, .. } | Walls::Hardened { points, .. } => Some(*points),
            Walls::Elastic | Walls::Cloth => None,
        }
    }

    /// Has it as many laws as it needs, all with the same numbers?
    pub(super) fn is_sound(&self) -> bool {
        match self {
            Walls::Yielding { points, .. } => *points >= 2,
            Walls::Hardened { laws, points } => {
                let numbers = |l: &OwnLaw| l.about().numbers.len();
                *points >= 2
                    && laws.len() == points + 3
                    && laws.iter().all(|l| numbers(l) == numbers(&laws[0]))
            }
            Walls::Elastic | Walls::Cloth => true,
        }
    }

    /// The law at a point.
    fn law(&self, point: usize) -> Option<&OwnLaw> {
        match self {
            Walls::Yielding { law, .. } => Some(law),
            Walls::Hardened { laws, .. } => laws.get(point),
            Walls::Elastic | Walls::Cloth => None,
        }
    }
}

/// The stress of a wall at its lower side, in its middle and at its upper side, at
/// one place; `11, 22, 12` there. With the plastic strain gathered.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Faces {
    pub stress: [[f64; 3]; 3],
    pub flowed: [f64; 3],
}

/// The strain at the start of the step, with which begins what a point remembers; the
/// numbers of the law and the plastic strain gathered follow.
const STRAINS: usize = 6;

/// A set of layers made ready.
#[derive(Clone, Debug)]
pub(super) struct Ready {
    pub walls: Walls,
    pub stiffness: Stiffness,
    /// Of the free strains of the layers when nothing gives way.
    pub free: [f64; 8],
    /// The free strain itself, of the one layer that yields.
    strain: [f64; 3],
    /// Height and share of each point; both sides and the middle come last and
    /// count nothing.
    points: Vec<[f64; 2]>,
    /// Numbers of one point.
    numbers: usize,
    sides: [f64; 3],
}

/// The answer at a place.
pub(super) struct Answer {
    pub forces: [f64; 8],
    pub stiffness: Stiffness,
    /// Held, and turned to heat, per area.
    pub energy: f64,
}

impl Ready {
    pub fn new(own: &Layers, stiffness: &Stiffness, walls: &Walls) -> Ready {
        let z = own.heights();
        let (low, high) = (z[0], z[z.len() - 1]);
        let sides = [low, own.offset, high];
        let (mut points, mut numbers) = (Vec::new(), 0);
        if let (Some(count), Some(law)) = (walls.points(), walls.law(0)) {
            let half = 0.5 * (high - low);
            let inside = gauss(count).into_iter();
            points.extend(inside.map(|[x, w]| [0.5 * (low + high) + half * x, half * w]));
            points.extend(sides.map(|z| [z, 0.0]));
            numbers = STRAINS + law.about().numbers.len() + 1;
        }
        Ready {
            walls: walls.clone(),
            stiffness: stiffness.clone(),
            free: own.free_forces(),
            strain: own.layers[0].free,
            points,
            numbers,
            sides,
        }
    }

    /// Numbers a place keeps.
    pub fn keeps(&self) -> usize {
        self.numbers * self.points.len()
    }

    /// The answer to the strains of a place with `free` of the free strains.
    pub fn answer(
        &self,
        strains: &[f64; 8],
        free: f64,
        kept: &[f64],
        keeps: &mut [f64],
    ) -> Result<Answer, PointFault> {
        match &self.walls {
            Walls::Elastic => {
                let mut forces = self.stiffness.forces(strains);
                (forces.iter_mut().zip(self.free)).for_each(|(f, own)| *f -= free * own);
                Ok(Answer {
                    energy: 0.5 * dot(&forces, strains),
                    forces,
                    stiffness: self.stiffness.clone(),
                })
            }
            Walls::Cloth => {
                let c = self.stiffness.surface();
                let warm = self.of_cloth_free();
                let e = [0, 1, 2].map(|i| strains[i] - free * warm[i]);
                let own = cloth::pulled(&c, e);
                let mut stiffness = self.stiffness.clone();
                stiffness.set_surface(&own.slope);
                // What bends stays as it is; a foil has next to none of it.
                let mut bent = *strains;
                bent[..3].fill(0.0);
                let mut forces = stiffness.forces(&bent);
                forces[..3].copy_from_slice(&own.pull);
                Ok(Answer {
                    energy: 0.5 * (dot(&forces, &bent) + dot(&own.pull, &e)),
                    forces,
                    stiffness,
                })
            }
            Walls::Yielding { .. } | Walls::Hardened { .. } => {
                self.yielding(strains, free, kept, keeps)
            }
        }
    }

    /// The free strain of a cloth of any layers: what leaves no pull.
    fn of_cloth_free(&self) -> [f64; 3] {
        let own = [self.free[0], self.free[1], self.free[2]];
        match own == [0.0; 3] {
            true => own,
            false => cloth::solved(&self.stiffness.surface(), own),
        }
    }

    fn yielding(
        &self,
        strains: &[f64; 8],
        free: f64,
        kept: &[f64],
        keeps: &mut [f64],
    ) -> Result<Answer, PointFault> {
        // Shear across the wall stays elastic.
        let mut across = *strains;
        across[..6].fill(0.0);
        let mut forces = self.stiffness.forces(&across);
        let mut c = [[0.0; 6]; 6];
        let mut energy = 0.5 * dot(&forces, strains);
        let own = kept.chunks_exact(self.numbers);
        let both = own.zip(keeps.chunks_exact_mut(self.numbers));
        for (n, ([z, share], (kept, keeps))) in self.points.iter().zip(both).enumerate() {
            let Some(law) = self.walls.law(n) else {
                break;
            };
            let e = [0, 1, 2].map(|i| strains[i] + z * strains[3 + i] - free * self.strain[i]);
            let last = self.numbers - 1;
            let before: [f64; 6] = std::array::from_fn(|k| kept[k]);
            let step = PointStep {
                // Through the wall as it was: a guess.
                strain: [e[0], e[1], before[2], 0.0, 0.0, e[2]],
                before,
                seconds: 0.0,
                size: 0.0,
                mean: None,
                slope: *share > 0.0,
            };
            let own = freed(
                law,
                &step,
                &SHEET,
                &kept[STRAINS..last],
                &mut keeps[STRAINS..last],
            )?;
            keeps[..STRAINS].copy_from_slice(&own.strain);
            keeps[last] = kept[last] + own.answer.flowed;
            let s = [0, 1, 5].map(|k| own.answer.stress[k]);
            for i in 0..3 {
                forces[i] += share * s[i];
                forces[3 + i] += share * z * s[i];
            }
            energy += share * (own.answer.stored + own.answer.lost);
            let Some(slope) = own.answer.slope else {
                continue;
            };
            for (i, r) in [0, 1, 5].into_iter().enumerate() {
                for (j, k) in [0, 1, 5].into_iter().enumerate() {
                    let v = share * slope[r][k];
                    c[i][j] += v;
                    c[i][3 + j] += z * v;
                    c[3 + i][j] += z * v;
                    c[3 + i][3 + j] += z * z * v;
                }
            }
        }
        Ok(Answer {
            forces,
            stiffness: self.stiffness.with_bending(&c),
            energy,
        })
    }

    /// The stresses at a place for strains whose answer was kept in `kept`.
    pub fn faces(&self, strains: &[f64; 8], free: f64, kept: &[f64], own: &Layers) -> Faces {
        let mut out = Faces::default();
        match &self.walls {
            Walls::Elastic => {
                let last = own.layers.len() - 1;
                let z = own.heights();
                let mut middle = (0..last).find(|n| self.sides[1] < z[n + 1]).unwrap_or(last);
                middle = middle.min(last);
                for (k, n) in [0, middle, last].into_iter().enumerate() {
                    out.stress[k] = own.stress_at(n, self.sides[k], strains, free);
                }
            }
            Walls::Cloth => {
                let warm = self.of_cloth_free();
                let e = [0, 1, 2].map(|i| strains[i] - free * warm[i]);
                let pull = cloth::pulled(&self.stiffness.surface(), e).pull;
                out.stress = [pull.map(|n| n / own.thickness()); 3];
            }
            Walls::Yielding { .. } | Walls::Hardened { .. } => {
                let all = kept.chunks_exact(self.numbers);
                let first = self.points.len() - 3;
                for (k, own) in all.skip(first).enumerate() {
                    // The same strain again: nothing flows any more.
                    let strain = std::array::from_fn(|k| own[k]);
                    let step = PointStep {
                        strain,
                        before: strain,
                        seconds: 0.0,
                        size: 0.0,
                        mean: None,
                        slope: false,
                    };
                    let last = self.numbers - 1;
                    let mut keeps = own[STRAINS..last].to_vec();
                    let law = self.walls.law(first + k);
                    let answer = law.map(|l| l.answer(&step, &own[STRAINS..last], &mut keeps));
                    out.stress[k] = match answer {
                        Some(Ok(a)) => [0, 1, 5].map(|i| a.stress[i]),
                        _ => [f64::NAN; 3],
                    };
                    out.flowed[k] = own[last];
                }
            }
        }
        out
    }
}

pub(super) fn dot(a: &[f64], b: &[f64]) -> f64 {
    a.iter().zip(b).map(|(a, b)| a * b).sum()
}

/// The strains of a place for the motion `d` seen from the frame.
pub(super) fn strains(s: &Station, bows: &[Bow], d: &[f64]) -> [f64; 8] {
    let mut out = s.strains.map(|row| dot(&row, d));
    (out.iter_mut().zip(more(bows, d))).for_each(|(e, m)| *e += m);
    out
}

/// Force and stiffness of an element for the motion `d` seen from its frame, what
/// one more of the free strains pushes with, and the energy.
pub(super) struct Whole {
    pub force: Vec<f64>,
    pub stiffness: Vec<f64>,
    pub free: Vec<f64>,
    pub energy: f64,
}

pub(super) fn whole(
    (element, bows): (&Element, &[Bow]),
    ready: &Ready,
    d: &[f64],
    free: f64,
    kept: &[f64],
    keeps: &mut [f64],
) -> Result<Whole, PointFault> {
    let n = element.unknowns();
    let mut force = [0.0; UNKNOWNS];
    let mut stiffness = vec![0.0; n * n];
    let mut energy = 0.0;
    let mut pull = [0.0; 3];
    let mut warm = [0.0; UNKNOWNS];
    let each = ready.keeps();
    for (k, s) in element.stations.iter().enumerate() {
        let own = k * each..(k + 1) * each;
        let answer = ready.answer(
            &strains(s, bows, d),
            free,
            &kept[own.clone()],
            &mut keeps[own],
        )?;
        let rows = with_bows(&s.strains, bows, d);
        for (row, f) in rows.iter().zip(answer.forces) {
            add_row(&mut force, row, s.weight * f);
        }
        for (row, f) in rows.iter().zip(ready.free) {
            add_row(&mut warm, row, s.weight * f);
        }
        (pull.iter_mut().zip(answer.forces)).for_each(|(p, f)| *p += s.weight * f);
        let forces = answer.stiffness.times(&rows);
        for (strain, force) in rows.iter().zip(&forces) {
            add_product(&mut stiffness, n, strain, force, s.weight);
        }
        energy += s.weight * answer.energy;
    }
    for bow in bows {
        bow.turned(pull, n, &mut stiffness);
    }
    for (row, k) in &element.ties {
        let own = dot(row, d);
        add_row(&mut force, row, k * own);
        add_product(&mut stiffness, n, row, row, *k);
        energy += 0.5 * k * own * own;
    }
    Ok(Whole {
        force: force[..n].to_vec(),
        stiffness,
        free: warm[..n].to_vec(),
        energy,
    })
}
