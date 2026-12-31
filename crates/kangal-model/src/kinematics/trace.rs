// SPDX-License-Identifier: AGPL-3.0-or-later
//! The path a point of a part takes while a command goes through its range
//! (docs/design/kinematics.md "Trace").

use super::machine::Machine;
use super::range::{positions, Position};
use crate::product::ComponentId;
use glam::DVec3;

/// Where the point is at one value of the command.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct At {
    pub value: f64,
    pub point: DVec3,
}

/// The path of a point.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Path {
    pub points: Vec<At>,
    /// The way along it, mm.
    pub length: f64,
}

impl Path {
    /// The least and the greatest coordinates it reaches.
    pub fn extent(&self) -> Option<[DVec3; 2]> {
        let mut points = self.points.iter().map(|a| a.point);
        let first = points.next()?;
        Some(points.fold([first; 2], |[lo, hi], p| [lo.min(p), hi.max(p)]))
    }
}

/// The path of `point` of part `part`, given where the parts of `machine`
/// are now, while command `i` goes from its lower to its upper limit in
/// `steps`. It is seen from part `from` (as if that one stood where it is
/// now), or from the product. It ends where the mechanism can go no further.
pub fn trace(
    machine: &Machine,
    i: usize,
    (part, point): (ComponentId, DVec3),
    from: Option<ComponentId>,
    steps: usize,
) -> Option<Path> {
    let own = machine.placement(part)?.inverse().point(point);
    let seat = match from {
        Some(c) => Some((c, machine.placement(c)?)),
        None => None,
    };
    machine.commands.get(i)?;
    let mut out = Path::default();
    for Position { value, machine } in positions(machine, i, steps) {
        let mut at = machine.placement(part)?.point(own);
        if let Some((c, now)) = &seat {
            at = now.point(machine.placement(*c)?.inverse().point(at));
        }
        if let Some(last) = out.points.last() {
            out.length += last.point.distance(at);
        }
        out.points.push(At { value, point: at });
    }
    Some(out)
}
