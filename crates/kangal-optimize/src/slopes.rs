// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the points of a search say, with the slopes that came with them.

use crate::foretold::Foretold;
use crate::place::distance2;
use crate::point::{Answer, Values};
use crate::search::{Search, LARGE};
use crate::surface::Column;

/// A value of each point with its slopes over the whole ranges.
pub(crate) type Read = (Vec<f64>, Vec<Option<Vec<f64>>>);

/// So many slopes go into a surface at most.
const MOST_SLOPES: usize = 120;

impl Search {
    /// Slopes nothing can be calculated with are none.
    pub(crate) fn with_sound_slopes(&self, answer: Answer) -> Answer {
        let Answer::Values(mut v) = answer else {
            return answer;
        };
        let variables = &self.study.variables;
        let is_sound = |s: &Vec<f64>| {
            let mut whole = s.iter().zip(variables).map(|(s, v)| s * (v.high - v.low));
            s.len() == variables.len() && whole.all(|w| w.abs() <= LARGE)
        };
        for own in &mut v.slopes {
            *own = own.take().filter(is_sound);
        }
        Answer::Values(v)
    }

    /// The places of the points with values, and these.
    pub(crate) fn good(&self) -> (Vec<Vec<f64>>, Vec<&Values>) {
        let own = self.points.iter().zip(&self.parts);
        own.filter_map(|(p, at)| Some((at.clone(), p.values()?)))
            .unzip()
    }

    /// Value `n` of `good`, goals first, then limits, with its slopes over the
    /// whole ranges.
    pub(crate) fn column(&self, good: &[&Values], n: usize) -> Read {
        let pick = |v: &&Values| v.goals.iter().chain(&v.limits).nth(n).copied();
        let slopes = |v: &&Values| {
            let own = v.slopes.get(n)?.as_ref()?;
            let all = own.iter().zip(&self.study.variables);
            Some(all.map(|(s, v)| s * (v.high - v.low)).collect())
        };
        (
            good.iter().filter_map(pick).collect(),
            good.iter().map(slopes).collect(),
        )
    }

    /// How well the slopes foretold the values so far, goals first, then
    /// limits. Those that do not help are not used.
    pub fn foretold(&self) -> Vec<Foretold> {
        let (at, good) = self.good();
        let of = |n: usize| {
            let (values, slopes) = self.column(&good, n);
            let column = Column {
                values: &values,
                slopes: &slopes,
            };
            Foretold::of(&at, column)
        };
        let count = self.study.goals.len() + self.study.limits.len();
        (0..count).map(of).collect()
    }

    /// Leaves slopes only to the points nearest to the best one: each counts
    /// as a value for every variable, and the work goes with the third power
    /// of them all.
    pub(crate) fn keep_some(&self, at: &[Vec<f64>], slopes: &mut [Option<Vec<f64>>]) {
        let most = (MOST_SLOPES / self.study.variables.len()).max(1);
        let Some(best) = self.leader(0).map(|n| &self.parts[n]) else {
            return;
        };
        let mut own: Vec<usize> = (0..slopes.len()).filter(|n| slopes[*n].is_some()).collect();
        let far = |n: &usize| distance2(&at[*n], best);
        own.sort_by(|a, b| far(a).total_cmp(&far(b)));
        for n in own.into_iter().skip(most) {
            slopes[n] = None;
        }
    }
}
