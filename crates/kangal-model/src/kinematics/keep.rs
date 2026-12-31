// SPDX-License-Identifier: AGPL-3.0-or-later
//! The position of a mechanism written into its product (docs/design/
//! kinematics.md "Keep Position"): while it is simulated only placements
//! change; keeping the position also counts the turns of the joints and
//! brings the constraints outside the joints that hold a value along.

use super::machine::Machine;
use super::MechanismId;
use crate::asm_constraint::{measure, shown_in, AngleMode, ConstraintId, ConstraintKind};
use crate::asm_flexible::AsBuilt;
use crate::product::{Placement, Product};

/// Puts the components of `p` where `machine` has them.
pub fn place(p: &mut Product, built: &AsBuilt, id: MechanismId, machine: &Machine) {
    let Some(owner) = p.mechanism(id).map(|m| m.owner) else {
        return;
    };
    let moved = p.with_copies(machine.placements());
    p.place_solved(owner, built.inner, &moved);
}

/// The values the constraint `kind` between the elements would need for
/// where they are now; `None` when it still holds or has no value.
fn value_now(p: &Product, built: &AsBuilt, id: ConstraintId) -> Option<f64> {
    let k = p.constraint(id)?;
    let element = |i: usize| {
        let e = k.elements.get(i)?;
        let seat = p.seat(e);
        let moved = built.placed.world(seat)?.inverse().then(&p.world(seat)?);
        Some(built.element(e)?.moved(&moved))
    };
    let now = measure(&k.kind, &element(0)?, &element(1)?)?;
    match k.kind {
        ConstraintKind::Offset { distance, .. } => ((now - distance).abs() > 1e-6).then_some(now),
        ConstraintKind::Angle {
            mode: AngleMode::Angle,
            angle,
            sector,
        } => {
            // The same angle in another way of saying it still holds.
            let held = crate::asm_constraint::geometric(angle, sector);
            ((now.cos() - held.cos()).abs() > 1e-9).then(|| shown_in(now, sector))
        }
        _ => None,
    }
}

/// Keeps the position `p` has: the joints of mechanism `id` have made the
/// turns `machine` counted; an Offset or Angle outside every joint that
/// the motion broke takes the value of now, a Fix in space the place.
/// (Without that the next Update would undo the motion.)
pub fn keep(p: &mut Product, built: &AsBuilt, id: MechanismId, machine: &Machine) {
    let Some(m) = p.mechanism_mut(id) else { return };
    for (joint, angle) in machine.turned() {
        if let Some(j) = m.joints.iter_mut().find(|j| j.id == joint) {
            j.turned = angle;
        }
    }
    let owner = m.owner;
    let moved: Vec<_> = machine.placements().into_iter().map(|(c, _)| c).collect();
    let of_joint = |id| {
        p.mechanisms
            .iter()
            .flat_map(|m| &m.joints)
            .any(|j| j.constraints.contains(&id))
    };
    let mut values = Vec::new();
    let mut places = Vec::new();
    for k in p
        .constraints
        .iter()
        .filter(|k| k.active && k.owner == owner && !p.rests(k))
    {
        if of_joint(k.id) {
            continue;
        }
        if let ConstraintKind::Fix {
            component,
            at: Some(_),
        } = k.kind
        {
            if let Some(t) = p.world(component).filter(|_| moved.contains(&component)) {
                places.push((k.id, component, Placement::from_transform(&t)));
            }
        } else if let Some(v) = value_now(p, built, k.id) {
            values.push((k.id, v));
        }
    }
    for (id, v) in values {
        match p.constraint_mut(id).map(|k| &mut k.kind) {
            Some(ConstraintKind::Offset { distance, .. }) => *distance = v,
            Some(ConstraintKind::Angle { angle, .. }) => *angle = v,
            _ => {}
        }
    }
    for (id, component, at) in places {
        if let Some(k) = p.constraint_mut(id) {
            k.kind = ConstraintKind::Fix {
                component,
                at: Some(at),
            };
        }
    }
}
