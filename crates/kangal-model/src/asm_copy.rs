// SPDX-License-Identifier: AGPL-3.0-or-later
//! Copying components with their constraints (docs/design/quick-joining.md,
//! "Copies with their constraints"): what the copies are held to is asked
//! once for each element outside them.

use crate::asm_constraint::{suits_as, Constraint, ConstraintId, ConstraintKind};
use crate::asm_constraint::{Element, ElementRef};
use crate::product::{Component, ComponentId, Placement, Product};
use kangal_kernel::transform::Transform;

/// An element outside the copied components that constraints hold them to.
#[derive(Clone, Debug, PartialEq)]
pub struct Partner {
    pub element: ElementRef,
    pub constraints: Vec<ConstraintId>,
}

/// What a copy made.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Copied {
    /// Each component copied, those below too, with its copy.
    pub components: Vec<(ComponentId, ComponentId)>,
    pub constraints: Vec<(ConstraintId, ConstraintId)>,
}

fn within(p: &Product, group: &[ComponentId], c: ComponentId) -> bool {
    let below = |g: &ComponentId| *g == c || p.child_in(Some(*g), c).is_some();
    group.iter().any(below)
}

/// The constraints that go with `group`: those on an element of it. A Fix
/// holds one component where it is, so it does not.
fn taken(p: &Product, group: &[ComponentId]) -> Vec<Constraint> {
    let goes = |k: &&Constraint| match k.kind {
        ConstraintKind::Fix { .. } => false,
        ConstraintKind::FixTogether => k.members.iter().all(|m| within(p, group, m.component)),
        _ => k.elements.iter().any(|e| within(p, group, e.component)),
    };
    p.constraints.iter().filter(goes).cloned().collect()
}

/// The elements outside `group` its constraints hold it to, each once.
pub fn partners(p: &Product, group: &[ComponentId]) -> Vec<Partner> {
    let mut out: Vec<Partner> = Vec::new();
    for k in taken(p, group) {
        for e in k.elements.iter().filter(|e| !within(p, group, e.component)) {
            match out.iter_mut().find(|o| o.element == *e) {
                Some(o) if o.constraints.contains(&k.id) => {}
                Some(o) => o.constraints.push(k.id),
                None => out.push(Partner {
                    element: e.clone(),
                    constraints: vec![k.id],
                }),
            }
        }
    }
    out
}

/// Whether `new` can take the place of partner `old` in every constraint on
/// it; `at` gives the element a reference stands for.
pub fn takes_place(
    p: &Product,
    old: &Partner,
    new: &ElementRef,
    at: &dyn Fn(&ElementRef) -> Option<Element>,
) -> Result<(), &'static str> {
    let element = at(new).ok_or("asm_broken_element")?;
    for k in old.constraints.iter().filter_map(|id| p.constraint(*id)) {
        let sides: Option<Vec<Element>> = (k.elements.iter())
            .map(|e| {
                if *e == old.element {
                    Some(element)
                } else {
                    at(e)
                }
            })
            .collect();
        // One that is broken already is copied as it is.
        let Some(sides) = sides else { continue };
        if let [a, b] = sides[..] {
            suits_as(&k.kind, k.tangent, &a, &b)?;
        } else if at(&old.element)
            .is_some_and(|was| std::mem::discriminant(&was) != std::mem::discriminant(&element))
        {
            return Err("err_asm_copy_kind");
        }
    }
    Ok(())
}

/// Copies `group` with its constraints: an element of it becomes the same
/// element of the copy, one outside what `partner` says. Each copy starts
/// where its original is, moved by `motion` in the product's frame.
pub fn copy_with(
    p: &mut Product,
    group: &[ComponentId],
    partner: &dyn Fn(&ElementRef) -> ElementRef,
    motion: &Transform,
) -> Option<Copied> {
    let asked = taken(p, group);
    let mut made = Copied::default();
    for &c in group {
        let world = p.world(c)?.then(motion);
        let holder = match p.parent_of(c) {
            Some(h) => p.world(h)?,
            None => Transform::identity(),
        };
        let place = Placement::from_transform(&world.then(&holder.inverse()));
        let new = p.copy_component(c, place)?;
        pairs(p.component(c)?, p.component(new)?, &mut made.components);
    }
    let components = made.components.clone();
    let copy_of = |c: ComponentId| components.iter().find(|(o, _)| *o == c).map(|(_, n)| *n);
    for k in asked {
        let elements: Vec<ElementRef> = (k.elements.iter())
            .map(|e| match copy_of(e.component) {
                Some(component) => ElementRef {
                    component,
                    ..e.clone()
                },
                None => partner(e),
            })
            .collect();
        let mut members = k.members.clone();
        for m in &mut members {
            m.component = copy_of(m.component)?;
            m.at = Placement::from_transform(&p.world(m.component)?);
        }
        let id = p.add_constraint(k.kind, elements);
        if let Some(new) = p.constraint_mut(id) {
            new.active = k.active;
            new.owner = k.owner.map(|o| copy_of(o).unwrap_or(o));
            new.limits = k.limits;
            new.tangent = k.tangent;
            new.members = members;
        }
        made.constraints.push((k.id, id));
    }
    Some(made)
}

/// A component and its copy, and so on below them.
fn pairs(a: &Component, b: &Component, out: &mut Vec<(ComponentId, ComponentId)>) {
    out.push((a.id, b.id));
    for (x, y) in a.children().iter().zip(b.children()) {
        pairs(x, y, out);
    }
}
