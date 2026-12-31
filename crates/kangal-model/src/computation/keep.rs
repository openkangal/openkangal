// SPDX-License-Identifier: AGPL-3.0-or-later
//! Keeping a computation in the part, in the place of an older one or as a
//! new one, with a parameter for each of its results if that is wanted.

use super::{Computation, Computed};
use crate::doc::Document;
use crate::params::readers::Readers;
use crate::params::{ParamError, ParamId, ParamKind, ParamRef};
use crate::units::Quantity;

/// The kind of the parameter that holds a value of `q`; what the parameters
/// have no kind for is a plain number, with its unit in the comment.
fn kind_of(q: Quantity) -> ParamKind {
    match q {
        Quantity::Length => ParamKind::Length,
        Quantity::Angle => ParamKind::Angle,
        Quantity::Area => ParamKind::Area,
        Quantity::Volume => ParamKind::Volume,
        Quantity::Mass => ParamKind::Mass,
        Quantity::Force => ParamKind::Force,
        _ => ParamKind::Real,
    }
}

/// `name` without what a parameter's name may not have.
fn plain(name: &str) -> String {
    let name: String = name
        .chars()
        .map(|c| if "\\`{}".contains(c) { ' ' } else { c })
        .collect();
    name.trim().trim_start_matches('#').trim_start().to_owned()
}

impl Document {
    pub fn computation(&self, id: u64) -> Option<&Computation> {
        self.state.computations.iter().find(|c| c.id == id)
    }

    /// `name`, or with a number behind it when another computation than
    /// `except` has it.
    pub fn free_computation_name(&self, name: &str, except: u64) -> String {
        let others = self.state.computations.iter().filter(|c| c.id != except);
        let names: Vec<&str> = others.map(|c| c.name.as_str()).collect();
        let mut made = name.to_owned();
        let mut n = 1;
        while names.contains(&made.as_str()) {
            n += 1;
            made = format!("{name} ({n})");
        }
        made
    }

    /// Keeps `c`: in the place of the one with its id, or as a new one. The
    /// parameters of its results keep their ids by the names of the results,
    /// so what reads them stays. Gives its id.
    pub fn keep_computation(&mut self, mut c: Computation) -> Result<u64, ParamError> {
        let old = self.computation(c.id).cloned();
        if old.is_none() {
            let last = self.state.computations.iter().map(|c| c.id).max();
            c.id = self.state.last_computation.max(last.unwrap_or(0)) + 1;
            self.state.last_computation = c.id;
        }
        c.name = self.free_computation_name(c.name.trim(), c.id);
        let olds = old.map_or_else(Vec::new, |o| o.shown.results);
        let mut held: Vec<ParamId> = Vec::new();
        for r in &mut c.shown.results {
            r.parameter = None;
            if !c.as_parameters {
                continue;
            }
            let twin = olds.iter().find(|o| o.head == r.head);
            let twin = twin.and_then(|o| o.parameter).filter(|p| !held.contains(p));
            let id = self.hold_result(&c.name, r, twin)?;
            held.push(id);
            r.parameter = Some(id);
        }
        for id in olds.iter().filter_map(|o| o.parameter) {
            if !held.contains(&id) {
                self.drop_result(id)?;
            }
        }
        let id = c.id;
        let all = &mut self.state.computations;
        match all.iter_mut().find(|o| o.id == id) {
            Some(own) => *own = c,
            None => all.push(c),
        }
        Ok(id)
    }

    /// Takes computation `id` out of the part, its parameters too: what read
    /// them keeps the values. False: there is none.
    pub fn forget_computation(&mut self, id: u64) -> Result<bool, ParamError> {
        let Some(own) = self.computation(id).cloned() else {
            return Ok(false);
        };
        for id in own.shown.results.iter().filter_map(|r| r.parameter) {
            self.drop_result(id)?;
        }
        self.state.computations.retain(|c| c.id != id);
        Ok(true)
    }

    /// The parameter with the value of `r`: `own` when it is still there, or
    /// a new one in a folder called `folder`.
    fn hold_result(
        &mut self,
        folder: &str,
        r: &Computed,
        own: Option<ParamId>,
    ) -> Result<ParamId, ParamError> {
        let there = own.filter(|&id| self.state.parameters.user(id).is_some());
        if let Some(id) = there {
            let target = ParamRef::User(id);
            // One the user drives by a formula stays the user's.
            if self.state.parameters.relation_of(&target).is_none() {
                self.set_param_value(&target, r.value)?;
            }
            return Ok(id);
        }
        let q = r.head.quantity();
        let base = plain(&format!("{folder} {}", r.head.name));
        let kind = kind_of(q);
        let mut name = base.clone();
        let mut n = 1;
        let id = loop {
            match self.add_user_param(kind, Some(&name), r.value) {
                Err(ParamError::NameTaken(_)) => {
                    n += 1;
                    name = format!("{base} ({n})");
                }
                made => break made?,
            }
        };
        let own = self.state.parameters.user.iter_mut().find(|p| p.id == id);
        if let Some(p) = own {
            p.folder = folder.to_owned();
            if kind == ParamKind::Real {
                p.comment = q.held_in().to_owned();
            }
        }
        Ok(id)
    }

    fn drop_result(&mut self, id: ParamId) -> Result<(), ParamError> {
        match self.state.parameters.user(id) {
            Some(_) => self.delete_param_as(id, Readers::KeepValue),
            // The user deleted it.
            None => Ok(()),
        }
    }
}
