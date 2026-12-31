// SPDX-License-Identifier: AGPL-3.0-or-later
//! The commands of mechanisms (docs/design/kinematics.md "Commands"): the
//! joints, the fixed part, Mechanism Analysis and the simulation.

mod analysis;
mod belt;
mod clashes;
mod couple;
mod distance;
mod edit;
mod graph;
mod joint;
mod law_table;
mod limits;
mod on_curve;
mod range;
mod simulation;
mod swept;
mod tools;
mod trace;

pub use analysis::MechanismAnalysis;
pub use belt::BeltDialog;
pub use clashes::ClashesInMotion;
pub use couple::{Couple, CoupleDialog};
pub use distance::DistanceInMotion;
pub use edit::EditJoint;
pub use graph::Graph;
pub use joint::JointDialog;
pub use on_curve::CurveDialog;
pub use simulation::Simulation;
pub use swept::SweptVolume;
pub use tools::{FixedPart, JointsFromConstraints, NewMechanism};
pub use trace::Trace;

use crate::asm_flexible::AsBuilt;
use crate::command::{Cx, ListRow, SelItem};
use crate::kinematics::analysis::part_name;
use crate::kinematics::{Joint, Mechanism, MechanismId, Motion};
use crate::product::{constraint_item, constraint_of, Product};

/// `v` of `motion` in words, in the user's units.
fn motion_text(cx: &Cx, motion: Motion, v: f64) -> String {
    let quantity = match motion {
        Motion::Angle => crate::units::Quantity::Angle,
        Motion::Length => crate::units::Quantity::Length,
    };
    cx.options.reading_format().text(quantity, v)
}

/// The mechanism the commands work on: the one selected in the tree (or
/// the one of a selected joint), else the newest of the active product.
fn mechanism_in_use(cx: &Cx) -> Option<MechanismId> {
    let p = cx.doc.product()?;
    let selected = cx.selection.iter().find_map(|item| match item {
        SelItem::Feature(f) => p.mechanism_of(constraint_of(*f)?),
        _ => None,
    });
    selected.or_else(|| {
        p.mechanisms
            .iter()
            .rev()
            .find(|m| m.owner == cx.constraints.active)
            .map(|m| m.id)
    })
}

/// The joint selected in the tree.
fn joint_in_use(cx: &Cx, m: &Mechanism) -> Option<crate::kinematics::JointId> {
    cx.selection.iter().find_map(|item| match item {
        SelItem::Feature(f) => constraint_of(*f).filter(|id| m.joint(*id).is_some()),
        _ => None,
    })
}

/// The row of a dialog list for `joint`: its sort, its name and its parts.
fn joint_row(p: &Product, built: &AsBuilt, joint: &Joint, more: &str) -> ListRow {
    let parts: Vec<String> = joint
        .parts
        .iter()
        .map(|c| part_name(p, built, *c))
        .collect();
    let parts = if parts.is_empty() {
        String::new()
    } else {
        format!(" ({})", parts.join(", "))
    };
    ListRow {
        key: joint.kind.command(),
        items: Vec::new(),
        text: Some(format!("{}{parts}{more}", joint.name)),
    }
}

/// Selects mechanism or joint `id` in the tree.
fn select(cx: &mut Cx, id: u64) {
    cx.selection = vec![SelItem::Feature(constraint_item(id))];
}
