// SPDX-License-Identifier: AGPL-3.0-or-later
//! Walls, bars and ropes bent far: turns of any size, walls that yield through
//! their thickness, cloth that folds, ropes that hang through. The elements are
//! those of small motions, each carried along by a frame of its own
//! (docs/design/shells-and-beams.md, "Bent far").

mod bow;
mod carried;
mod cloth;
mod foils;
mod made;
mod result;
mod rope;
mod turn;
mod wall;
mod way;

pub use result::{FarPoint, FarState};
pub use rope::{Hung, Rope};
pub use wall::{Faces, Walls};

use crate::model::{Load, Model, ShellError};

/// How a model is followed.
#[derive(Clone, Debug, PartialEq)]
pub struct Far {
    /// Of each set of layers; one that is not named is elastic.
    pub walls: Vec<Walls>,
    /// For each beam the rope it is instead; shorter: the others are beams.
    pub ropes: Vec<Option<Rope>>,
    /// The first step is this part of the loads; later ones follow how hard it is
    /// to find a balance.
    pub first: f64,
    /// No step is a larger part.
    pub largest: f64,
    /// Steps at most, on the way and back.
    pub steps: usize,
    /// So many states at most are kept, with the last one.
    pub kept: usize,
}

impl Default for Far {
    fn default() -> Far {
        Far {
            walls: Vec::new(),
            ropes: Vec::new(),
            first: 0.1,
            largest: 0.2,
            steps: 400,
            kept: 20,
        }
    }
}

/// Why it was not followed to the whole loads.
#[derive(Clone, Debug, PartialEq)]
pub enum Early {
    /// The load it carries fell, and did not come back within the steps.
    GivesWay,
    /// No balance was found beyond; the last remainder over the forces.
    NoBalance(f64),
    /// It would go on by itself at the least push, and no way was found it takes.
    Loose,
    /// An element was folded or turned too far in itself.
    Folded(usize),
    /// The law of a wall gave no answer.
    Material(String),
}

impl std::fmt::Display for Early {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Early::GivesWay => write!(f, "it gives way: from there on it carries less"),
            Early::NoBalance(_) => write!(f, "no balance was found beyond"),
            Early::Loose => write!(
                f,
                "it stands no longer by itself: the least push moves it on"
            ),
            Early::Folded(n) => write!(
                f,
                "element {n} was folded or bent too far in itself: take smaller ones there"
            ),
            Early::Material(why) => write!(f, "{why}"),
        }
    }
}

/// The way of a model under growing loads.
#[derive(Clone, Debug)]
pub struct Bent {
    /// Every step, from no load on.
    pub points: Vec<FarPoint>,
    /// The kept states; the last one is the last that was reached.
    pub states: Vec<FarState>,
    pub early: Option<Early>,
    /// The largest part of the loads it carried before it gave way the first time.
    pub peak: Option<f64>,
}

impl Bent {
    /// The part of the loads that was reached at the end.
    pub fn reached(&self) -> f64 {
        self.points.last().map_or(0.0, |p| p.part)
    }

    pub fn last(&self) -> &FarState {
        self.states.last().expect("the start is a state")
    }
}

impl Model {
    /// Follows the model under `loads` that grow together with the held values.
    /// Pressure stays square to the walls; other loads keep their direction. Where
    /// the load falls, its way is followed down and up again. Solids and places
    /// that move with the mean of others are refused.
    pub fn bend_far(
        &self,
        loads: &[Load],
        far: &Far,
        progress: &mut dyn FnMut(f64) -> bool,
        stopped: &dyn Fn() -> bool,
    ) -> Result<Bent, ShellError> {
        let made = made::Made::new(self, loads, far)?;
        way::Way::new(&made, far, stopped)?.follow(progress)
    }
}

#[cfg(test)]
mod slope_tests;
#[cfg(test)]
mod tests;
