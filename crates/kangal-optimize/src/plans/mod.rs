// SPDX-License-Identifier: AGPL-3.0-or-later
//! Plans of runs over several inputs (docs/design/parameter-study.md,
//! "Plans"): which designs tell most for so many runs.
//!
//! A run is computed and not measured: the same one twice gives the same, so
//! no plan repeats one.

mod part;

use crate::random::Random;
use crate::sampling::spread;
use part::Part;

/// What an input may be.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Input {
    /// Anything between two ends.
    Range,
    /// One of so many without an order.
    Choice(usize),
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Kind {
    /// The middle, and from there each input alone to both its ends.
    #[default]
    Star,
    /// Every end of one with every end of the others.
    Corners,
    /// A chosen part of the corners.
    PartCorners,
    /// Corners, the middles of the sides and the middle (Box and Wilson
    /// 1951): enough for a square law. From five inputs on the corners are
    /// the smallest part that still tells pairs apart.
    CornersStar,
    /// The middles of the edges and the middle (Box and Behnken 1960): a
    /// square law without a run where all are at their ends. For three to
    /// seven inputs.
    EdgeMiddles,
    /// Spread evenly through the ranges (McKay, Beckman and Conover 1979).
    Even,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Plan {
    pub kind: Kind,
    /// How many runs: of an even cover, and at least of a part of the
    /// corners. The other plans have their own number.
    pub runs: usize,
    /// Another one gives another even cover.
    pub seed: u64,
    /// Corners and an even cover get the middle as one more run.
    pub middle: bool,
}

/// The runs of a plan.
#[derive(Clone, Debug, PartialEq)]
pub struct Laid {
    /// For each run a value of every input: a part of its range, 0 to 1, or
    /// the number of the choice.
    pub runs: Vec<Vec<f64>>,
    /// Only a part of the corners is in it. 3: an input cannot be told from
    /// what two others do together; 4: only pairs from other pairs; 5 or
    /// more: inputs and pairs are clear.
    pub resolution: Option<usize>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlanError {
    NoInput,
    /// It would have more runs than are allowed.
    TooMany,
    /// Middles of edges are known for three to seven ranges.
    EdgesFor,
    /// An even cover needs a run at least.
    NoRuns,
}

/// The groups of inputs that go to their ends together, of the plans of Box
/// and Behnken for six and seven inputs (NIST/SEMATECH e-Handbook, 5.3.3.6.2,
/// and their paper).
const SIX: [[usize; 3]; 6] = [
    [0, 1, 3],
    [1, 2, 4],
    [2, 3, 5],
    [0, 3, 4],
    [1, 4, 5],
    [0, 2, 5],
];
const SEVEN: [[usize; 3]; 7] = [
    [3, 4, 5],
    [0, 5, 6],
    [1, 4, 6],
    [0, 1, 3],
    [2, 3, 6],
    [0, 2, 4],
    [1, 2, 5],
];

/// Inputs a part of the corners is looked for: more would take long to search.
const INPUTS: usize = 16;

/// The corners of `inputs`, 2 to the power of `free` of them at least and of
/// `most_free` at the most: the smallest part of `resolution` or more, else
/// all.
fn part_from(
    inputs: usize,
    free: usize,
    resolution: usize,
    most_free: usize,
) -> Result<Part, PlanError> {
    if inputs > INPUTS {
        return Err(PlanError::TooMany);
    }
    let fits = |p: &Part| p.resolution.is_none_or(|r| r >= resolution);
    let mut all = (free..=most_free).filter_map(|free| Part::of(inputs, free));
    all.find(fits).ok_or(PlanError::TooMany)
}

fn edges(inputs: usize) -> Option<Vec<Vec<f64>>> {
    let groups: Vec<Vec<usize>> = match inputs {
        3..=5 => (0..inputs)
            .flat_map(|a| (a + 1..inputs).map(move |b| vec![a, b]))
            .collect(),
        6 => SIX.iter().map(|g| g.to_vec()).collect(),
        7 => SEVEN.iter().map(|g| g.to_vec()).collect(),
        _ => return None,
    };
    let mut out = Vec::new();
    for group in groups {
        for n in 0..1usize << group.len() {
            let mut run = vec![0.5; inputs];
            for (bit, i) in group.iter().enumerate() {
                run[*i] = f64::from((n >> bit) & 1 == 1);
            }
            out.push(run);
        }
    }
    Some(out)
}

/// The middle, and each of `inputs` alone at both ends.
fn star(inputs: usize) -> Vec<Vec<f64>> {
    let mut out = vec![vec![0.5; inputs]];
    for i in 0..inputs {
        for end in [0.0, 1.0] {
            let mut run = vec![0.5; inputs];
            run[i] = end;
            out.push(run);
        }
    }
    out
}

/// Every choice with every other.
fn choices(counts: &[usize], most: usize) -> Result<Vec<Vec<f64>>, PlanError> {
    let count = counts.iter().try_fold(1usize, |n, c| n.checked_mul(*c));
    if count.is_none_or(|c| c > most) {
        return Err(PlanError::TooMany);
    }
    let mut out = vec![Vec::new()];
    for count in counts {
        let longer = |run: &Vec<f64>| {
            let with = |c: usize| run.iter().copied().chain([c as f64]).collect();
            (0..*count).map(with).collect::<Vec<Vec<f64>>>()
        };
        out = out.iter().flat_map(longer).collect();
    }
    Ok(out)
}

/// The inputs in their order again: `ranges` and `chosen` have those of each
/// sort one after the other.
fn merged(inputs: &[Input], ranges: &[f64], chosen: &[f64]) -> Vec<f64> {
    let (mut ranges, mut chosen) = (ranges.iter(), chosen.iter());
    let one = |i: &Input| match i {
        Input::Range => ranges.next(),
        Input::Choice(_) => chosen.next(),
    };
    inputs.iter().map(one).map(|v| *v.unwrap_or(&0.0)).collect()
}

impl Plan {
    /// The runs over `inputs`, `most` at the most. A plan of corners is made
    /// for each combination of the choices; a star changes one choice at a
    /// time from the first.
    pub fn laid(&self, inputs: &[Input], most: usize) -> Result<Laid, PlanError> {
        if inputs.is_empty() {
            return Err(PlanError::NoInput);
        }
        let counts: Vec<usize> = (inputs.iter())
            .filter_map(|i| match i {
                Input::Range => None,
                Input::Choice(count) => Some((*count).max(1)),
            })
            .collect();
        let count = inputs.len() - counts.len();
        if matches!(self.kind, Kind::Even) {
            return self.even(inputs, most);
        }
        let first = vec![0.0; counts.len()];
        if matches!(self.kind, Kind::Star) {
            let mut runs: Vec<Vec<f64>> = (star(count).iter())
                .map(|r| merged(inputs, r, &first))
                .collect();
            for (i, own) in counts.iter().enumerate() {
                for c in 1..*own {
                    let mut chosen = first.clone();
                    chosen[i] = c as f64;
                    runs.push(merged(inputs, &vec![0.5; count], &chosen));
                }
            }
            return checked(runs, None, most);
        }
        // More corners than this are never wanted, and would not fit.
        let most_free = most.max(1).ilog2() as usize;
        let mut resolution = None;
        let mut corners = |free: usize, least: usize| {
            let part = part_from(count, free, least, most_free)?;
            resolution = part.resolution;
            Ok::<_, PlanError>(part.runs())
        };
        let mut ranges = match self.kind {
            _ if count == 0 => vec![Vec::new()],
            Kind::Corners => corners(count, 0)?,
            Kind::PartCorners => {
                let free = self.runs.clamp(2, most.max(2)).next_power_of_two().ilog2();
                corners((free as usize).min(most_free), 3)?
            }
            Kind::CornersStar => {
                let mut out = corners(count.min(4), 5)?;
                // Of one input the star is the corners and the middle.
                match count {
                    1 => out.push(vec![0.5]),
                    _ => out.extend(star(count)),
                }
                out
            }
            Kind::EdgeMiddles => edges(count).ok_or(PlanError::EdgesFor)?,
            Kind::Star | Kind::Even => unreachable!("laid above"),
        };
        if self.middle && count > 0 && !matches!(self.kind, Kind::CornersStar) {
            ranges.push(vec![0.5; count]);
        }
        let all = choices(&counts, most)?;
        if ranges.len().saturating_mul(all.len()) > most {
            return Err(PlanError::TooMany);
        }
        let runs = (all.iter())
            .flat_map(|c| ranges.iter().map(move |r| merged(inputs, r, c)))
            .collect();
        checked(runs, resolution, most)
    }

    fn even(&self, inputs: &[Input], most: usize) -> Result<Laid, PlanError> {
        if self.runs == 0 {
            return Err(PlanError::NoRuns);
        }
        if self.runs > most {
            return Err(PlanError::TooMany);
        }
        let mut random = Random::new(self.seed);
        let mut runs = spread(self.runs, inputs.len(), &[], &mut random);
        if self.middle {
            runs.push(vec![0.5; inputs.len()]);
        }
        for (i, own) in inputs.iter().enumerate() {
            if let Input::Choice(count) = own {
                let count = (*count).max(1);
                for run in &mut runs {
                    // Each choice has as much of the range as the others.
                    let c = (run[i] * count as f64) as usize;
                    run[i] = c.min(count - 1) as f64;
                }
            }
        }
        checked(runs, None, most)
    }
}

fn checked(runs: Vec<Vec<f64>>, resolution: Option<usize>, most: usize) -> Result<Laid, PlanError> {
    match runs.len() > most {
        true => Err(PlanError::TooMany),
        false => Ok(Laid { runs, resolution }),
    }
}

#[cfg(test)]
mod tests;
