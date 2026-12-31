// SPDX-License-Identifier: AGPL-3.0-or-later
//! What counts of a component (docs/design/component-state.md): whether it
//! is there, drawn, listed and weighed. One rule every walk over a product
//! asks: the view, clash, constraints, STEP, lists, balloons and masses.

use crate::asm_constraint::{Constraint, ConstraintKind};
use crate::asm_flexible::inner_of;
use crate::product::{Component, ComponentId, Product, Source};
use std::collections::BTreeSet;

/// What the switches of a component and of all that hold it come to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct State {
    /// It is there: solved, checked and written to files.
    pub on: bool,
    /// The view draws it.
    pub drawn: bool,
    /// Lists, balloons and costs count it.
    pub listed: bool,
    /// Masses count it.
    pub weighs: bool,
}

impl Default for State {
    fn default() -> State {
        State::TOP
    }
}

impl State {
    /// The product at the top.
    pub const TOP: State = State {
        on: true,
        drawn: true,
        listed: true,
        weighs: true,
    };

    /// The state of `c`, held by something of state `self`.
    pub fn below(self, c: &Component) -> State {
        let on = self.on && !c.off;
        State {
            on,
            drawn: on && self.drawn && !c.hidden,
            listed: on && self.listed && !c.not_listed,
            weighs: on && self.weighs && !c.weightless,
        }
    }
}

/// How the parts a product shows weigh, where it is not by their material:
/// as the last sync found it. Parts by `product::part_id`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Weights {
    /// Those that weigh nothing.
    pub none: BTreeSet<u64>,
    /// Those with a mass typed for all of them together, kg.
    pub typed: Vec<(Vec<u64>, f64)>,
}

impl Component {
    /// The mass typed for it, kg.
    pub fn typed_mass(&self) -> Option<f64> {
        self.mass.filter(|m| m.is_finite() && *m >= 0.0)
    }
}

/// The components a list of `list` has rows for: a lifted one gives those
/// below it in its place. An instance of a product document that is lifted
/// stays itself here; whoever has its document goes on.
pub fn listed(list: &[Component]) -> Vec<&Component> {
    let mut out = Vec::new();
    for c in list.iter().filter(|c| State::TOP.below(c).listed) {
        match &c.source {
            Source::Component { components, .. } if c.lifted => out.extend(listed(components)),
            _ => out.push(c),
        }
    }
    out
}

impl Product {
    /// The components from the top of the product down to `id`.
    fn way_to(&self, id: ComponentId) -> Vec<ComponentId> {
        let id = inner_of(id).map_or(id, |(holder, _)| holder);
        let mut out = vec![id];
        while let Some(parent) = self.parent_of(out[out.len() - 1]) {
            out.push(parent);
        }
        out.reverse();
        out
    }

    /// The state of component `id`, with that of all that hold it.
    pub fn state_of(&self, id: ComponentId) -> State {
        let way = self.way_to(id).into_iter();
        way.filter_map(|c| self.component(c))
            .fold(State::TOP, State::below)
    }

    /// Does constraint `k` rest, because a component it needs is switched
    /// off, or not loaded and so without the faces it goes to? It is neither
    /// solved nor told as failed.
    pub fn rests(&self, k: &Constraint) -> bool {
        let on = |c: &ComponentId| self.component(*c).is_none() || self.state_of(*c).on;
        let all = k.components();
        match k.kind {
            // The others go on holding together.
            ConstraintKind::FixTogether => {
                all.len() >= 2 && all.iter().filter(|c| on(c)).count() < 2
            }
            ConstraintKind::Fix { .. } => !all.iter().all(on),
            _ => {
                let here = |c: &ComponentId| self.component(*c).is_none_or(|c| !c.unloaded);
                !all.iter().all(|c| on(c) && here(c))
            }
        }
    }
}

// ---- another holder ----------------------------------------------------------------------

impl Product {
    /// Puts component `id` below `to` (the product itself for `None`)
    /// without moving it in space. Its constraints go to the product that
    /// holds both sides; the names of those that changed are returned.
    pub fn move_below(
        &mut self,
        id: ComponentId,
        to: Option<ComponentId>,
    ) -> Result<Vec<String>, &'static str> {
        let world = self.world(id).ok_or("err_asm_move_what")?;
        if inner_of(id).is_some() {
            return Err("err_asm_move_what");
        }
        if to.is_some_and(|t| t == id || self.child_in(Some(id), t).is_some()) {
            return Err("err_asm_move_below");
        }
        if self.parent_of(id) == to {
            return Err("err_asm_move_there");
        }
        self.children(to).ok_or("err_asm_target_part")?;
        let jointed = |m: &crate::kinematics::Mechanism| m.parts().contains(&id);
        if self.mechanisms.iter().any(jointed) {
            return Err("err_asm_move_joint");
        }

        let mut moved = self.take_component(id).ok_or("err_asm_move_what")?;
        let taken = |s: &Component| s.instance == moved.instance;
        if self.children(to).unwrap_or_default().iter().any(taken) {
            let name = crate::instance_name::numbered(&moved.instance)
                .map_or(moved.instance.as_str(), |(stem, _)| stem)
                .to_owned();
            moved.instance = self.next_instance(to, &name);
        }
        moved.number = self.held_number(to, &moved).map(str::to_owned);
        self.children_mut(to)
            .ok_or("err_asm_target_part")?
            .push(moved);
        self.set_world(id, &world);

        let mut changed = Vec::new();
        for i in 0..self.constraints.len() {
            let parts = self.constraints[i].components();
            if !parts
                .iter()
                .any(|c| *c == id || self.child_in(Some(id), *c).is_some())
            {
                continue;
            }
            let owner = self.common_holder(&parts);
            let k = &mut self.constraints[i];
            if k.owner != owner {
                k.owner = owner;
                changed.push(k.name.clone());
            }
        }
        Ok(changed)
    }

    /// The deepest product that holds all of `parts`.
    fn common_holder(&self, parts: &[ComponentId]) -> Option<ComponentId> {
        let holders = |c: &ComponentId| {
            let mut way = self.way_to(*c);
            way.pop();
            way
        };
        let mut ways = parts.iter().map(holders);
        let first = ways.next()?;
        let common = ways.fold(first, |a, b| {
            let same = a.iter().zip(&b).take_while(|(x, y)| x == y).count();
            a[..same].to_vec()
        });
        common.last().copied()
    }
}

#[cfg(test)]
#[path = "component_state_tests.rs"]
mod tests;
