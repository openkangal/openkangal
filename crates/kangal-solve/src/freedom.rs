// SPDX-License-Identifier: AGPL-3.0-or-later
//! The motions a solved system still allows, to first order
//! (docs/design/solver.md §6, "What is still free").

use crate::linalg::Qrcp;
use crate::system::{sync, Options, System};
use crate::ParamId;

/// The motions of one connected group of unknowns.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Freedom {
    /// The unknowns of the group, those merged by equalities too, sorted.
    pub params: Vec<ParamId>,
    /// Independent motions that leave every hard equation as it is: a rate for
    /// each of `params`. They span the null space of the equations; which ones
    /// span it is by chance, so they are not for reading.
    pub motions: Vec<Vec<f64>>,
}

impl System {
    /// What the equations leave free at the values of now (a solved system).
    /// Groups without freedom are left out.
    pub fn freedoms(&self, options: &Options) -> Vec<Freedom> {
        let all: Vec<usize> = (0..self.equations.len()).collect();
        let plan = self.plan(&all, options);
        let mut x = self.values().to_vec();
        sync(&plan.rep, &mut x);
        let mut out = Vec::new();
        for group in &plan.groups {
            let hard: Vec<usize> = group
                .equations
                .iter()
                .copied()
                .filter(|&i| !self.equations[i].is_soft())
                .collect();
            let n = group.unknowns.len();
            let (cols, _) = self.jacobian(&group.unknowns, &plan.rep, &hard, &x);
            let qr = Qrcp::new(n, &cols);
            if qr.rank == n {
                continue;
            }
            // The columns of Q after the rank are square to every gradient.
            let motions = (qr.rank..n)
                .map(|k| {
                    let mut e = vec![0.0; n];
                    e[k] = 1.0;
                    qr.apply_q(&mut e);
                    let rate = |m: &ParamId| {
                        let r = ParamId(plan.rep[m.0]);
                        group.unknowns.binary_search(&r).map_or(0.0, |k| e[k])
                    };
                    group.members.iter().map(rate).collect()
                })
                .collect();
            out.push(Freedom {
                params: group.members.clone(),
                motions,
            });
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Affine, Equation, Kind};

    /// A bar of fixed length: three motions, none of which changes it.
    #[test]
    fn a_bar_can_shift_and_turn() {
        let mut s = System::new();
        let p = [0.0, 0.0, 3.0, 4.0].map(|v| s.param(v));
        let (a, b) = ((p[0], p[1]), (p[2], p[3]));
        let d = Affine::value(5.0);
        s.add(Equation::new(Kind::Distance { p: a, q: b, d }, 1));
        let free = s.freedoms(&Options::default());
        assert_eq!(free.len(), 1);
        assert_eq!(free[0].params, p.to_vec());
        assert_eq!(free[0].motions.len(), 3);
        for m in &free[0].motions {
            let stretch = (m[2] - m[0]) * 0.6 + (m[3] - m[1]) * 0.8;
            assert!(stretch.abs() < 1e-12, "{m:?}");
        }
    }

    #[test]
    fn a_held_point_has_none() {
        let mut s = System::new();
        let p = s.param(2.0);
        let two = Affine {
            terms: vec![(p, 1.0)],
            constant: -2.0,
        };
        s.add(Equation::new(Kind::Linear(two), 1));
        assert!(s.freedoms(&Options::default()).is_empty());
    }
}
