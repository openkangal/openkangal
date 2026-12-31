// SPDX-License-Identifier: AGPL-3.0-or-later
//! Design graphs (docs/design/design-loop.md): a graph of blocks changes a
//! design, has it analysed and goes on from what came out, round by round.
//!
//! A [`DesignGraph`] is a graph of `kangal-artisan` with feedback wires, which
//! carry a value of the round before. A [`Runner`] runs its rounds and keeps
//! them in a [`History`]. The design and its analysis are behind the trait
//! [`World`]; blocks that ask it for results are registered in [`Blocks`].
//!
//! [`Agreement`] is for computations that answer each other: it says what goes
//! into the next round and when all agree (docs/design/study-loops.md).

mod agree;
mod blocks;
mod chain;
mod check;
mod choice;
mod designs;
mod follow;
mod goal;
mod graph;
mod history;
mod open;
mod order;
mod plan;
mod requirement;
mod round;
mod run;
mod slopes;
mod stamps;
mod task;
mod world;

pub use agree::{Agreement, Verdict, Way, Wire};
pub use blocks::{give_found, Blocks, Role, REPEAT, ROUND, SEARCH, VARIABLE};
pub use choice::{CHOICE, ITEM};
pub use designs::Designs;
pub use goal::FOLLOW;
pub use graph::{ConnectError, DesignGraph, Feedback};
pub use history::{Best, End, History, Round, Told, Trouble};
pub use kangal_artisan::Evaluation as Evaluated;
pub use open::{least_designs, searched};
pub use order::Circle;
pub use requirement::{is_only_within, REQUIREMENT};
pub use run::{How, Runner, Step};
pub use slopes::RoundSlopes;
pub use stamps::Stamps;
pub use task::{give_outputs, Outputs, Refusal, Task, Tasks};
pub use world::{Answers, Ask, Setting, Slopes, World};
