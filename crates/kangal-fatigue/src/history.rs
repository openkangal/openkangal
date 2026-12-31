// SPDX-License-Identifier: AGPL-3.0-or-later
//! The stress tensors of a node through one repeat of the loading.

use crate::loading::Group;

/// Tensors of the steps, group by group.
pub(crate) struct Steps<'a> {
    pub groups: Vec<Vec<[f64; 6]>>,
    /// How often each group is run in a repeat.
    pub times: &'a [f64],
    /// Whether the groups meet as badly as they can.
    pub meets: bool,
}

/// The stress fields and how they come and go.
pub(crate) struct History<'a> {
    fields: &'a [&'a [[f64; 6]]],
    constant: Option<&'a [[f64; 6]]>,
    groups: Vec<Vec<Vec<f64>>>,
    times: Vec<f64>,
    meets: bool,
}

impl<'a> History<'a> {
    pub fn new(
        fields: &'a [&'a [[f64; 6]]],
        constant: Option<&'a [[f64; 6]]>,
        groups: Vec<Group>,
        meets: bool,
    ) -> History<'a> {
        History {
            meets,
            fields,
            constant,
            times: groups.iter().map(|g| g.times).collect(),
            groups: groups.into_iter().map(|g| g.steps).collect(),
        }
    }

    /// The steps at `node` with the loads taken `scale` times; the constant
    /// stress stays as it is.
    pub fn at(&self, node: usize, scale: f64) -> Steps<'_> {
        let start = self.constant.map_or([0.0; 6], |c| c[node]);
        let step = |factors: &Vec<f64>| {
            let mut out = start;
            for (field, factor) in self.fields.iter().zip(factors) {
                for (o, s) in out.iter_mut().zip(&field[node]) {
                    *o += scale * factor * s;
                }
            }
            out
        };
        Steps {
            groups: (self.groups.iter())
                .map(|g| g.iter().map(step).collect())
                .collect(),
            times: &self.times,
            meets: self.meets,
        }
    }

    /// The factors of a single field without a constant stress: every node
    /// then goes through the same history, only larger or smaller.
    pub fn single(&self) -> Option<Vec<Vec<f64>>> {
        (self.fields.len() == 1 && self.constant.is_none()).then(|| {
            let factors = |g: &Vec<Vec<f64>>| g.iter().map(|s| s[0]).collect();
            self.groups.iter().map(factors).collect()
        })
    }

    /// A repeat is one cycle that grows with the loads as a whole.
    pub fn one_cycle(&self) -> bool {
        self.constant.is_none() && matches!(self.groups.as_slice(), [one] if one.len() <= 2)
    }

    pub fn meets(&self) -> bool {
        self.meets
    }

    pub fn times(&self) -> &[f64] {
        &self.times
    }
}
