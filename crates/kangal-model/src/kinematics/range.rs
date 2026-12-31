// SPDX-License-Identifier: AGPL-3.0-or-later
//! The positions a mechanism takes while one command goes through its range
//! (docs/design/kinematics.md): what Trace, Distance in Motion and Swept
//! Volume look at.

use super::machine::Machine;
use crate::asm_flexible::AsBuilt;
use crate::product::ComponentId;
use crate::progress;
use kangal_kernel::transform::Transform;

/// The line of the progress window while positions are worked through.
const LINE: &str = "progress_kin_position";

/// The mechanism at one value of the command.
#[derive(Clone)]
pub struct Position {
    pub value: f64,
    pub machine: Machine,
}

/// The positions of `machine` while command `i` goes from its lower to its
/// upper limit in `steps`, the others held. They end where the mechanism can
/// go no further.
pub fn positions(machine: &Machine, i: usize, steps: usize) -> Vec<Position> {
    let Some(command) = machine.commands.get(i).copied() else {
        return Vec::new();
    };
    let mut machine = machine.clone();
    machine.drive(i, command.lower, None);
    let start = machine.commands[i].value;
    let mut out: Vec<Position> = Vec::new();
    for k in 0..=steps {
        let to = start + (command.upper - start) * k as f64 / steps.max(1) as f64;
        machine.drive(i, to, None);
        let value = machine.commands[i].value;
        if out.last().is_some_and(|p| p.value == value) {
            break;
        }
        out.push(Position {
            value,
            machine: machine.clone(),
        });
    }
    out
}

/// The motion that takes component `c` from where the view has it to where
/// `machine` does; none for a component the mechanism does not move.
pub fn moved(built: &AsBuilt, machine: &Machine, c: ComponentId) -> Transform {
    let (was, now) = (built.placed.world(c), machine.placement(c));
    match was.zip(now) {
        Some((was, now)) => was.inverse().then(&now),
        None => Transform::identity(),
    }
}

/// Reports position `k` of `of` to the running operation; false when its
/// Cancel was pressed.
pub(super) fn go_on(operation: Option<&progress::Progress>, k: usize, of: usize) -> bool {
    operation.is_none_or(|p| {
        p.step(LINE, "", k, of);
        !p.cancelled()
    })
}
