// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the constraints of a product and the joints of a mechanism hold
//! twice (docs/design/assembly.md "Held twice"), over
//! `kangal_solve::rigid_doubled`.

use crate::asm_constraint::{model_of, options, ConstraintId};
use crate::asm_flexible::{inner_of, AsBuilt};
use crate::kinematics::machine::Machine;
use crate::kinematics::{JointId, Mechanism};
use crate::product::Product;

/// What is held twice, by the ids of constraints or joints.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Doubled {
    /// Each of these may be left out, all together too, with those that
    /// hold the same.
    pub spare: Vec<(u64, Vec<u64>)>,
    /// These hold something twice between them, and each is needed.
    pub partly: Vec<u64>,
    /// How many directions that is.
    pub directions: usize,
}

impl Doubled {
    pub fn is_empty(&self) -> bool {
        self.spare.is_empty() && self.partly.is_empty()
    }

    fn named(found: kangal_solve::rigid_doubled::Doubled, id: impl Fn(u32) -> u64) -> Doubled {
        let ids = |v: Vec<u32>| v.into_iter().map(&id).collect();
        Doubled {
            spare: found
                .spare
                .into_iter()
                .map(|(g, w)| (id(g), ids(w)))
                .collect(),
            partly: ids(found.partly),
            directions: found.directions,
        }
    }
}

/// The constraints of `p` that hold again what others hold, where the
/// components are now. Of two that hold the same the newer one is spare.
pub fn of_constraints(p: &Product, built: &AsBuilt) -> Doubled {
    let mut out = Doubled::default();
    for owner in p.owners() {
        let m = model_of(p, built, owner, &|_| true);
        let own = |tag: u32| -> Option<ConstraintId> {
            let id = *m.tagged.get(tag as usize)?;
            inner_of(id).is_none().then_some(id)
        };
        let group = |k: usize| {
            let tag = m.rigid.relations[k].1;
            own(tag).map(|_| tag)
        };
        let found = m.rigid.doubled(group, &options());
        let found = Doubled::named(found, |tag| m.tagged[tag as usize]);
        out.spare.extend(found.spare);
        // A group whose others belong to a sub-product's document is told
        // there.
        if !found.partly.is_empty() {
            out.partly.extend(found.partly);
            out.directions += found.directions;
        }
    }
    out
}

/// The joints of `m` that hold again what others hold. The commands and the
/// couplings count as they are.
pub fn of_joints(m: &Mechanism, machine: &Machine) -> Doubled {
    // Every joint constraint keeps the number of its joint.
    let group = |k: usize| {
        let joint = machine.joint_of.get(k).copied().flatten()?;
        let at = m.joints.iter().position(|j| j.id == joint)?;
        u32::try_from(at).ok()
    };
    let found = machine.held().doubled(group, &options());
    let id = |at: u32| -> JointId { m.joints[at as usize].id };
    Doubled::named(found, id)
}
