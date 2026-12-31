// SPDX-License-Identifier: AGPL-3.0-or-later
//! A drawn diagram from its blocks to its lines.

use crate::gain::Bode;
use crate::palette::{self, Open};
use crate::run::{run, Ran, Times};
use crate::BlockError;
use kangal_artisan::GraphDoc;
use kangal_twin::{find, Found};
use serde::{Deserialize, Serialize};

/// What is asked of a diagram.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Task {
    pub times: Times,
}

/// What came out of it.
#[derive(Debug, Default)]
pub struct Looked {
    /// Of the lines in `ran`.
    pub names: Vec<String>,
    pub ran: Ran,
    /// The gain of each loop that is cut, at the state the run ended in.
    pub loops: Vec<(String, Bode)>,
    /// Systems found from two signals, with the time of a beat, or why none
    /// was found.
    pub found: Vec<(String, f64, Result<Found, String>)>,
}

pub fn look(
    drawn: &GraphDoc,
    task: &Task,
    open: Open,
    go_on: &mut dyn FnMut(f64) -> bool,
) -> Result<Looked, BlockError> {
    // Blocks count their beats from 0 on.
    if task.times.start != 0.0 {
        return BlockError::drawn("a diagram begins at 0 s");
    }
    let seen = palette::read(drawn, open)?;
    if seen.looks.is_empty() && seen.marks.is_empty() && seen.pairs.is_empty() {
        return BlockError::drawn("nothing is looked at: put in a Look At block");
    }
    let (names, mut watched): (Vec<_>, Vec<_>) = seen.looks.into_iter().unzip();
    // Behind the lines that are shown: input, output and beat of each pair.
    for (_, part, _) in &seen.pairs {
        watched.extend([(*part, 0), (*part, 1), (*part, 2)]);
    }
    let (mut ran, mut end) = run(seen.diagram, &watched, task.times, go_on)?;
    let mut loops = Vec::new();
    for (name, part) in seen.marks {
        loops.push((name, end.bode(part, task.times.stop)?));
    }
    let pairs = ran.lines.split_off(names.len());
    let mut found = Vec::new();
    for ((name, _, asked), lines) in seen.pairs.into_iter().zip(pairs.chunks_exact(3)) {
        let [u, y] = [&lines[0], &lines[1]].map(|line| at_beats(line, &lines[2]));
        let own = find(&u, &y, asked.order, asked.late);
        found.push((name, asked.every, own));
    }
    Ok(Looked {
        names,
        ran,
        loops,
        found,
    })
}

/// The value of `line` at each beat, as it stood when all was settled there.
fn at_beats(line: &[f64], beats: &[f64]) -> Vec<f64> {
    let mut out: Vec<f64> = Vec::new();
    for (v, beat) in line.iter().zip(beats).filter(|(_, b)| **b >= 0.0) {
        // Beats come one after the other from 0 on.
        match *beat as usize {
            at if at < out.len() => out[at] = *v,
            at if at == out.len() => out.push(*v),
            _ => {}
        }
    }
    out
}
