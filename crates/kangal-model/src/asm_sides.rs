// SPDX-License-Identifier: AGPL-3.0-or-later
//! From an element of a product to a body of the solver and back
//! (docs/design/assembly.md "Constraints").

use crate::asm_constraint::ElementRef;
use crate::asm_flexible::{inner_of, AsBuilt};
use crate::product::{ComponentId, Product};
use kangal_kernel::transform::Transform;

/// Which of `bodies`, the components just below `owner` without the copies of a
/// row, component `c` belongs to.
pub(crate) fn body_of(
    p: &Product,
    owner: Option<ComponentId>,
    bodies: &[ComponentId],
    c: ComponentId,
) -> Option<usize> {
    let child = p.child_in(owner, c)?;
    // A copy is one body with its original.
    let leader = p.leader(child);
    let child = if bodies.contains(&leader) {
        leader
    } else {
        child
    };
    // A flexible instance as a whole goes with its first component.
    let is = |b: &ComponentId| *b == child || inner_of(*b).is_some_and(|(h, _)| h == child);
    bodies.iter().position(is)
}

/// The body an element is of.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Side {
    pub body: usize,
    /// From the space of the view into the body's own.
    pub to_body: Transform,
}

impl Side {
    pub(crate) fn of(
        p: &Product,
        built: &AsBuilt,
        owner: Option<ComponentId>,
        bodies: &[ComponentId],
        e: &ElementRef,
    ) -> Option<Side> {
        let seat = p.seat(e);
        let body = body_of(p, owner, bodies, seat)?;
        // Into the component's own coordinates, with the placement the view was
        // made with, then into the body's with the placements now (a component
        // inside the body may have moved since: an Update of a sub-product's
        // constraints goes first).
        let built_at = built.placed.world(seat).unwrap_or_default();
        let (now, body_now) = (p.world(seat)?, p.world(bodies[body])?);
        let to_body = built_at.inverse().then(&now).then(&body_now.inverse());
        Some(Side { body, to_body })
    }
}
