// SPDX-License-Identifier: AGPL-3.0-or-later
//! Bolts and welds that break in a blow (docs/design/impact-cases.md,
//! "Yielding and breaking"): the values of the connections for the engine.

use crate::analysis::{Analysis, Behaviour, BreakValues, ItemId, WeldForm};
use kangal_analysis::structure::impact::{JointBreak, LinkBreak};

/// N mm in N m, and in J.
const MILLI: f64 = 1e3;

/// By the number of the joint; `connections` are those behind the joints.
pub(super) fn breaks(a: &Analysis, connections: &[ItemId]) -> Vec<(usize, JointBreak)> {
    let of = |id: ItemId| match a.connection(id)?.behaviour {
        Behaviour::Bolt(b) => b.breaks.map(each),
        Behaviour::Weld(w) => w.breaks.map(|v| match w.form {
            WeldForm::Spots { .. } => each(v),
            // 1 J/m is 1 N mm on each mm.
            WeldForm::Fillet { .. } | WeldForm::Butt { .. } => JointBreak::Seam {
                force: v.pull,
                energy: v.energy,
            },
        }),
        _ => None,
    };
    let all = connections.iter().enumerate();
    all.filter_map(|(j, id)| Some((j, of(*id)?))).collect()
}

fn each(v: BreakValues) -> JointBreak {
    // 0: not by this.
    let limit = |v: f64| if v > 0.0 { v } else { f64::INFINITY };
    JointBreak::Each(LinkBreak {
        pull: limit(v.pull),
        across: limit(v.across),
        bending: MILLI * limit(v.bending),
        twisting: MILLI * limit(v.twisting),
        energy: MILLI * v.energy,
        either_way: false,
    })
}
