// SPDX-License-Identifier: AGPL-3.0-or-later
//! Creep and fatigue over a mission of several stages, each with its loads,
//! temperature and time. Creep damage is the sum of the shares of the rupture
//! time (Robinson), fatigue damage that of the cycles between the stages
//! (Miner); [`Interaction`] says what both together do.

use super::{LarsonMiller, Norton};
use crate::case::{compute, FatigueCase};
use crate::error::{positive, FatigueError};
use crate::loading::Loading;
use crate::measure::{principals, Measure};
use crate::safety::largest_factor;
use crate::strength::Strength;
use kangal_matdata::Quality;
use kangal_post::von_mises;

/// The temperature of a stage, K.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Temperature<'a> {
    Even(f64),
    /// One for each node.
    Field(&'a [f64]),
}

impl Temperature<'_> {
    pub(super) fn at(&self, node: usize) -> f64 {
        match self {
            Temperature::Even(t) => *t,
            Temperature::Field(f) => f[node],
        }
    }
}

/// A part of the mission in which nothing changes.
#[derive(Clone, Debug, PartialEq)]
pub struct Stage<'a> {
    /// How many times each static case acts: [`centrifugal`] for the speed.
    pub factors: Vec<f64>,
    pub temperature: Temperature<'a>,
    pub hours: f64,
}

/// The factor on the stresses of a static case computed at the speed
/// `reference` when the part turns with `speed`: they grow with its square.
pub fn centrifugal(speed: f64, reference: f64) -> f64 {
    (speed / reference).powi(2)
}

/// The stress that rupture follows: this part of the largest principal stress
/// and the rest of the von Mises stress. 0 suits ductile metals, 1 brittle
/// ones.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct RuptureStress(pub f64);

impl RuptureStress {
    pub(super) fn of(self, stress: &[f64; 6]) -> f64 {
        let part = match self.0 {
            0.0 => 0.0,
            a => a * principals(stress).values[0].max(0.0),
        };
        part + (1.0 - self.0) * von_mises(stress)
    }
}

/// When creep and fatigue damage together break the part.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Interaction {
    /// When their sum reaches 1.
    #[default]
    Sum,
    /// On two straight lines from 1 on either axis to this corner, whose two
    /// values add up to less than 1: 0.3 and 0.3 for the stainless steels 304
    /// and 316 in the nuclear codes.
    Corner { fatigue: f64, creep: f64 },
}

impl Interaction {
    fn check(self) -> Result<(), FatigueError> {
        match self {
            Interaction::Corner { fatigue, creep }
                if !(fatigue > 0.0 && creep > 0.0 && fatigue + creep <= 1.0) =>
            {
                Err(FatigueError::BadInput(
                    "a corner of creep and fatigue damage above 0 with a sum up to 1",
                ))
            }
            _ => Ok(()),
        }
    }

    /// How much of the life both damages use: failure at 1.
    pub fn used(self, fatigue: f64, creep: f64) -> f64 {
        match self {
            Interaction::Sum => fatigue + creep,
            Interaction::Corner {
                fatigue: f,
                creep: c,
            } => f64::min(
                creep + fatigue * (1.0 - c) / f,
                fatigue + creep * (1.0 - f) / c,
            ),
        }
    }
}

/// A mission that is repeated.
#[derive(Clone, Debug)]
pub struct Mission<'a> {
    /// The stress tensors of each static case, one for each node.
    pub fields: Vec<&'a [[f64; 6]]>,
    pub stages: Vec<Stage<'a>>,
    /// The loads go to nothing between two missions.
    pub stops: bool,
    pub rupture: LarsonMiller,
    pub rupture_stress: RuptureStress,
    /// For the creep strain; `None`: not asked for.
    pub creep: Option<Norton>,
    /// For the cycles, at the temperature of the hottest stage; `None`: creep
    /// alone.
    pub fatigue: Option<Strength>,
    pub measure: Measure,
    pub interaction: Interaction,
    /// The missions the part has to stand.
    pub wanted: f64,
}

/// Something to know about the whole result.
#[derive(Clone, Debug, PartialEq)]
pub enum MissionNote {
    /// The creep values are not from a standard or the user; their source.
    CreepValues(Quality, String),
    /// At this many nodes creep that matters lies outside the stresses or
    /// temperatures of the tests.
    OutsideTests(usize),
    /// A note of the fatigue part.
    Fatigue(crate::Note),
}

/// One value for each node.
#[derive(Clone, Debug, PartialEq)]
pub struct MissionResult {
    /// Missions until failure; infinite: endless.
    pub life: Vec<f64>,
    /// The share of the life used after the wanted missions.
    pub used: Vec<f64>,
    /// The damage of creep and of fatigue after the wanted missions.
    pub creep: Vec<f64>,
    pub fatigue: Vec<f64>,
    /// Creep strain after the wanted missions, when a creep law is given.
    /// The stresses do not relax, so it is on the safe side.
    pub strain: Option<Vec<f64>>,
    /// The stage that does the most creep damage.
    pub stage: Vec<usize>,
    /// How much hotter, in K, all stages could be for the wanted missions;
    /// 0 when the life is too short already, infinite without stress.
    pub reserve: Vec<f64>,
    /// The node with the shortest life.
    pub worst: usize,
    pub notes: Vec<MissionNote>,
}

/// Damage per wanted life below which creep does not matter.
const SMALL: f64 = 1e-3;

/// Computes a mission. `progress` as in [`compute`].
pub fn compute_mission(
    mission: &Mission,
    progress: &mut dyn FnMut(f64) -> bool,
) -> Result<MissionResult, FatigueError> {
    let count = check(mission)?;
    // The search of planes takes nearly all the time.
    let cycles = fatigue(mission, &mut |share| progress(0.8 * share))?;
    if !progress(0.8) {
        return Err(FatigueError::Stopped);
    }
    let fatigue = cycles.as_ref().map(|c| c.damage.as_slice());
    let nodes = kangal_geom::parallel::map(count, |node| {
        let of_node = Hot::new(mission, node);
        of_node.judge(fatigue.map_or(0.0, |f| f[node]))
    });
    progress(1.0);
    let used: Vec<f64> = nodes.iter().map(|n| n.used).collect();
    let worst = (0..count)
        .reduce(|a, b| if used[b] > used[a] { b } else { a })
        .unwrap_or(0);
    let mut notes: Vec<MissionNote> = (cycles.into_iter())
        .flat_map(|c| c.notes)
        .map(MissionNote::Fatigue)
        .collect();
    let mut origins: Vec<_> = vec![&mission.rupture.origin];
    origins.extend(mission.creep.iter().map(|c| &c.origin));
    for o in origins {
        if matches!(
            o.quality,
            Quality::Typical | Quality::Estimated | Quality::Example
        ) {
            notes.push(MissionNote::CreepValues(o.quality, o.source.clone()));
        }
    }
    let outside = nodes.iter().filter(|n| n.outside).count();
    if outside > 0 {
        notes.push(MissionNote::OutsideTests(outside));
    }
    Ok(MissionResult {
        life: used.iter().map(|u| mission.wanted / u).collect(),
        used,
        creep: nodes.iter().map(|n| n.creep).collect(),
        fatigue: fatigue_of(&nodes),
        strain: (mission.creep.is_some()).then(|| nodes.iter().map(|n| n.strain).collect()),
        stage: nodes.iter().map(|n| n.stage).collect(),
        reserve: nodes.iter().map(|n| n.reserve).collect(),
        worst,
        notes,
    })
}

fn fatigue_of(nodes: &[HotNode]) -> Vec<f64> {
    nodes.iter().map(|n| n.fatigue).collect()
}

fn check(m: &Mission) -> Result<usize, FatigueError> {
    let count = m.fields.first().map_or(0, |f| f.len());
    if count == 0 {
        return Err(FatigueError::BadInput("a static case on a mesh with nodes"));
    }
    let same = |got: usize| {
        (got == count).then_some(()).ok_or(FatigueError::Sizes {
            expected: count,
            got,
        })
    };
    m.fields.iter().try_for_each(|f| same(f.len()))?;
    if m.fields
        .iter()
        .flat_map(|f| f.iter())
        .flatten()
        .any(|s| !s.is_finite())
    {
        return Err(FatigueError::BadInput("a stress that is no number"));
    }
    if m.stages.is_empty() {
        return Err(FatigueError::BadInput("a mission with a stage"));
    }
    for s in &m.stages {
        if s.factors.len() != m.fields.len() {
            return Err(FatigueError::Factors {
                cases: m.fields.len(),
                given: s.factors.len(),
            });
        }
        if !(s.hours.is_finite() && s.hours >= 0.0) || s.factors.iter().any(|f| !f.is_finite()) {
            return Err(FatigueError::BadInput("the time or a factor of a stage"));
        }
        match s.temperature {
            Temperature::Even(t) => {
                positive(t, "the temperature of a stage, in kelvin").map(drop)?
            }
            Temperature::Field(f) => {
                same(f.len())?;
                f.iter()
                    .try_for_each(|&t| positive(t, "a temperature, in kelvin").map(drop))?;
            }
        }
    }
    if !(0.0..=1.0).contains(&m.rupture_stress.0) {
        return Err(FatigueError::BadInput(
            "a part of the principal stress from 0 to 1",
        ));
    }
    positive(m.wanted, "the wanted missions")?;
    m.rupture.check()?;
    m.creep.as_ref().map_or(Ok(()), Norton::check)?;
    m.interaction.check()?;
    Ok(count)
}

/// The cycles of the mission; `None` when nothing changes or no strength is
/// given.
fn fatigue(
    m: &Mission,
    progress: &mut dyn FnMut(f64) -> bool,
) -> Result<Option<crate::FatigueResult>, FatigueError> {
    let Some(strength) = &m.fatigue else {
        return Ok(None);
    };
    let mut steps: Vec<Vec<f64>> = m.stages.iter().map(|s| s.factors.clone()).collect();
    if m.stops {
        steps.push(vec![0.0; m.fields.len()]);
    }
    if steps.len() < 2 {
        return Ok(None);
    }
    let mut case =
        FatigueCase::combined(m.fields.clone(), Loading::Combined(steps), strength.clone());
    case.measure = m.measure;
    case.wanted = m.wanted;
    compute(&case, progress).map(Some)
}

/// The stages at one node: rupture stress, temperature, hours of all wanted
/// missions.
struct Hot<'a> {
    mission: &'a Mission<'a>,
    stages: Vec<[f64; 3]>,
}

struct HotNode {
    used: f64,
    creep: f64,
    fatigue: f64,
    strain: f64,
    stage: usize,
    reserve: f64,
    outside: bool,
}

/// The highest reserve looked for, K.
const RESERVE: f64 = 2000.0;

impl<'a> Hot<'a> {
    fn new(mission: &'a Mission<'a>, node: usize) -> Hot<'a> {
        let stage = |s: &Stage| {
            let mut stress = [0.0; 6];
            for (field, factor) in mission.fields.iter().zip(&s.factors) {
                for (o, v) in stress.iter_mut().zip(&field[node]) {
                    *o += factor * v;
                }
            }
            [
                mission.rupture_stress.of(&stress),
                s.temperature.at(node),
                s.hours * mission.wanted,
            ]
        };
        Hot {
            stages: mission.stages.iter().map(stage).collect(),
            mission,
        }
    }

    /// The creep damage of a stage that is `hotter` K hotter.
    fn damage(&self, [stress, temperature, hours]: [f64; 3], hotter: f64) -> f64 {
        if hours == 0.0 {
            return 0.0;
        }
        hours / self.mission.rupture.hours(stress, temperature + hotter)
    }

    fn judge(&self, fatigue: f64) -> HotNode {
        let shares: Vec<f64> = self.stages.iter().map(|&s| self.damage(s, 0.0)).collect();
        let creep: f64 = shares.iter().sum();
        let stage = (0..shares.len())
            .reduce(|a, b| if shares[b] > shares[a] { b } else { a })
            .unwrap_or(0);
        let outside = (self.stages.iter().zip(&shares))
            .any(|(s, share)| *share > SMALL && !self.mission.rupture.covers(s[0], s[1]));
        HotNode {
            used: self.mission.interaction.used(fatigue, creep),
            creep,
            fatigue,
            strain: self.strain(),
            stage,
            reserve: self.reserve(fatigue),
            outside,
        }
    }

    /// All missions as one after the other: with a constant rate the order
    /// does not matter, else the stages are run whole, first to last.
    fn strain(&self) -> f64 {
        let Some(law) = &self.mission.creep else {
            return 0.0;
        };
        (self.stages.iter()).fold(0.0, |strain, &[stress, t, hours]| {
            law.after(strain, stress, t, hours)
        })
    }

    fn reserve(&self, fatigue: f64) -> f64 {
        let used = |hotter: f64| {
            let creep = self.stages.iter().map(|&s| self.damage(s, hotter)).sum();
            self.mission.interaction.used(fatigue, creep)
        };
        if used(0.0) > 1.0 {
            return 0.0;
        }
        let found = largest_factor(1.0, |k| used(k.min(RESERVE)));
        if found >= RESERVE {
            f64::INFINITY
        } else {
            found
        }
    }
}
