// SPDX-License-Identifier: AGPL-3.0-or-later
//! Conjugate gradients on the card, with the levels as preconditioner, in
//! short pieces of work so that the window goes on drawing.
//! Design: `docs/design/card.md`, "Short pieces of work".

mod pace;
mod plan;

use crate::card::{state, Card};
use crate::levels::Levels;
use kangal_linsolve::place::{Aim, Backend, Declined, Kind, Near, Prepared, System};
use pace::Pace;
use plan::Plan;
use std::sync::{Arc, Mutex, PoisonError};

/// Rounds of one approximate solution; the correction in double precision
/// makes use of one that stopped early.
const ROUNDS: usize = 400;
/// Rounds sent ahead without a look at the result.
const AHEAD: usize = 24;

/// Unknowns of a solid from which the card is taken without being asked for.
const PAYS: usize = 400_000;

/// The card of this computer, opened when it is needed first.
#[derive(Default)]
pub struct Cards(Mutex<Found>);

#[derive(Default)]
enum Found {
    #[default]
    NotLooked,
    None,
    Card(Arc<Card>),
}

impl Cards {
    /// The card; one that was lost is opened anew.
    pub(crate) fn card(&self) -> Result<Arc<Card>, Declined> {
        let mut found = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        if let Found::Card(card) = &*found {
            if card.check().is_ok() {
                return Ok(card.clone());
            }
        }
        if !matches!(*found, Found::None) {
            *found = Card::open().map_or(Found::None, |c| Found::Card(Arc::new(c)));
        }
        match &*found {
            Found::Card(card) => Ok(card.clone()),
            _ => Err(Declined::NoCard),
        }
    }
}

/// About what a system takes on the card, before anything is made: the finest
/// matrix, a third more for what fills its slices and for the levels below,
/// and the vectors.
fn about(system: &System) -> usize {
    let (blocks, size) = match system {
        System::Solid { matrix, .. } => (matrix.indices.len(), 9),
        System::Single(matrix) | System::Cells(matrix) => (matrix.nnz(), 1),
    };
    let matrix = 4 * blocks * (size + 1);
    matrix + matrix / 3 + plan::VECTORS * 4 * system.unknowns()
}

impl Backend for Cards {
    fn prepare(
        &self,
        system: &System,
        stopped: &dyn Fn() -> bool,
    ) -> Result<Box<dyn Prepared>, Declined> {
        let card = self.card()?;
        let width = match system {
            System::Solid { .. } => 3,
            System::Single(_) | System::Cells(_) => 1,
        };
        if !plan::fits(&card, system.unknowns() / width, width) {
            return Err(Declined::Matrix);
        }
        card.has_room(about(system))?;
        let mut levels = Levels::of(system, stopped)?;
        let plan = Plan::new(&card, &mut levels, stopped)?;
        Ok(Box::new(OnCard {
            card,
            levels,
            work: Mutex::new((plan, Pace::default())),
        }))
    }

    /// As measured (design note, "Times"): solids, on a card of its own.
    fn pays(&self, kind: Kind, unknowns: usize) -> bool {
        // The size first: smaller systems do not open a card.
        kind == Kind::Solid && unknowns >= PAYS && self.card().is_ok_and(|c| c.own)
    }

    /// Work that runs keeps the card to its end. Never waits: where the card
    /// is being opened there is nothing to give back.
    fn let_go(&self) {
        if let Ok(mut found) = self.0.try_lock() {
            if matches!(*found, Found::Card(_)) {
                *found = Found::NotLooked;
            }
        }
    }
}

/// A system on the card.
pub(crate) struct OnCard {
    card: Arc<Card>,
    /// Without the matrices, which are on the card now.
    levels: Levels,
    work: Mutex<(Plan, Pace)>,
}

impl Prepared for OnCard {
    fn near(
        &self,
        r: &[f64],
        z: &mut [f64],
        aim: Aim,
        stopped: &dyn Fn() -> bool,
    ) -> Result<Near, Declined> {
        let mut work = self.work.lock().unwrap_or_else(PoisonError::into_inner);
        let (plan, pace) = &mut *work;
        let size = r.iter().fold(0.0, |m: f64, x| m.max(x.abs()));
        if size == 0.0 {
            z.fill(0.0);
            return Ok(Near {
                energy: 0.0,
                rounds: 0,
            });
        }
        let card = &*self.card;
        let part = aim.part;
        let energy_of = |now: &[f32]| (self.levels).energy(f64::from(now[state::FIRST]), size);
        let write = |to: &wgpu::Buffer, at: usize, values: &[f32]| {
            (card.queue).write_buffer(to, 4 * at as u64, bytemuck::cast_slice(values));
        };
        write(&plan.right, 0, &self.levels.right(r, size));
        write(&plan.state, state::GOAL, &[(part * part) as f32]);
        pace.run(card, &plan.begin, stopped)?;
        if aim.enough > 0.0 {
            let energy = energy_of(&pace.read(card, &plan.state, state::GOAL + 1)?);
            if energy >= 0.0 && energy <= aim.enough {
                return Ok(Near { energy, rounds: 0 });
            }
        }
        let mut ahead = 3;
        let mut done = 0;
        let now = loop {
            for _ in 0..ahead {
                pace.run(card, &plan.round, stopped)?;
            }
            done += ahead;
            let now = pace.read(card, &plan.state, state::GOAL + 1)?;
            if now[state::ENDED] != 0.0 || done >= ROUNDS {
                break now;
            }
            // As many as it takes if it goes on like this.
            let gained = f64::from(now[state::RZ] / now[state::FIRST]).ln();
            let left = 2.0 * part.ln() - gained;
            let more = (left / gained * done as f64).ceil();
            ahead = if more.is_finite() {
                more.clamp(1.0, AHEAD as f64) as usize
            } else {
                AHEAD
            };
        };
        let found = pace.read(card, &plan.solution, r.len())?;
        let energy = energy_of(&now);
        // A step that broke at once is no solution.
        let some = now[state::ENDED] < 2.0 || now[state::ROUNDS] > 0.0;
        if !(some && energy > 0.0 && energy.is_finite() && self.levels.solution(&found, size, z)) {
            return Err(Declined::Slow);
        }
        Ok(Near {
            energy,
            rounds: now[state::ROUNDS] as usize,
        })
    }

    fn renew(&self, system: &System) -> bool {
        let mut work = self.work.lock().unwrap_or_else(PoisonError::into_inner);
        let (plan, _) = &mut *work;
        // The levels were scaled to the old numbers; they go on as they are.
        let Some(level) = self.levels.renewed(system) else {
            return false;
        };
        plan.renew(&self.card, &level) && self.card.check().is_ok()
    }

    fn name(&self) -> &str {
        &self.card.name
    }
}

#[cfg(test)]
#[path = "../run_tests.rs"]
mod tests;
