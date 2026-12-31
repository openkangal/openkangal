// SPDX-License-Identifier: AGPL-3.0-or-later
//! How many ways a mechanism can move, and which joints hold the same motion
//! twice.

use crate::equation::Owner;
use crate::state::State;
use crate::system::System;

/// The freedom of a mechanism; bodies that bend count as stiff ones.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Freedom {
    /// Independent motions the joints leave.
    pub free: usize,
    /// Those the followed drives do not decide.
    pub left: usize,
    /// How many equations of the joints say what others say already.
    pub doubled: usize,
    /// The joints among which they are: the forces of these are not
    /// determined, except for the components a [`crate::JointNow`] does not
    /// mark.
    pub joints: Vec<usize>,
    /// The gears, racks and cables among which they are.
    pub couplings: Vec<usize>,
}

/// Parts of an equation smaller than this take no part.
const PART: f64 = 1e-6;

impl Freedom {
    pub(crate) fn of(sys: &System, s: &State) -> Freedom {
        let s = &State {
            stiff: true,
            ..s.clone()
        };
        let lasting = &sys.equations[..sys.lasting];
        let held = sys.hold(s, lasting);
        let all = sys.hold(s, &sys.equations);
        let mut out = Freedom {
            free: sys.motions() - held.rank(),
            left: sys.motions() - all.rank(),
            doubled: lasting.len() - held.rank(),
            ..Freedom::default()
        };
        for forces in held.undecided() {
            // Lengths against angles by the size of the mechanism.
            let size = |i: usize| match lasting[i].is_length() {
                true => forces[i].abs(),
                false => forces[i].abs() / sys.size,
            };
            let largest = (0..lasting.len()).map(size).fold(0.0, f64::max);
            for (i, e) in lasting.iter().enumerate() {
                if size(i) <= PART * largest {
                    continue;
                }
                match e.owner {
                    Owner::Joint(j) => out.joints.push(j),
                    Owner::Coupling(c) => out.couplings.push(c),
                    Owner::Cam(_) | Owner::Drive(_) | Owner::Start => {}
                }
            }
        }
        for list in [&mut out.joints, &mut out.couplings] {
            list.sort_unstable();
            list.dedup();
        }
        out
    }
}
