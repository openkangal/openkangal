// SPDX-License-Identifier: AGPL-3.0-or-later
//! Giving values to variables and to parts of them.

use crate::ast::{BinaryOp, Expr, Place};
use crate::code::Op;
use crate::compile::Compiler;
use crate::error::{Pos, ScriptError};
use crate::mutate;
use crate::parse::place_of;

/// Indexes after a variable (`a[1][2]`).
const MAX_PATH: usize = 60;

impl Compiler<'_> {
    /// The slot of the variable a place is in; an error for a constant and
    /// for a name that is not there.
    fn slot_of(&self, place: &Place) -> Result<u16, ScriptError> {
        if place.path.len() > MAX_PATH {
            return Err(ScriptError::at(place.pos, "too many indexes"));
        }
        match self.variable(&place.name) {
            Some(v) if v.constant => {
                let message = format!("{} is a constant and keeps its value", v.name);
                Err(ScriptError::at(place.pos, message))
            }
            Some(v) => Ok(v.slot),
            None => Err(self.unknown(place.pos, "variable", &place.name)),
        }
    }

    pub fn assign(
        &mut self,
        place: &Place,
        op: Option<BinaryOp>,
        value: &Expr,
    ) -> Result<(), ScriptError> {
        let slot = self.slot_of(place)?;
        let pos = place.pos;
        if place.path.is_empty() {
            if op.is_some() {
                self.emit(pos, Op::Load(slot));
            }
            self.expression(value)?;
            if let Some(op) = op {
                self.emit(pos, Op::Binary(op));
            }
            self.emit(pos, Op::Store(slot));
            return Ok(());
        }
        self.expressions(&place.path)?;
        self.expression(value)?;
        let depth = place.path.len() as u8;
        self.emit(pos, Op::StorePart { slot, depth, op });
        Ok(())
    }

    /// `of.name(arguments)` when `name` changes a list or map in place:
    /// whether it is such a call.
    pub fn change(
        &mut self,
        pos: Pos,
        of: &Expr,
        name: &str,
        arguments: &[Expr],
    ) -> Result<bool, ScriptError> {
        let own = self.out.functions.iter().any(|f| f.name == name);
        let Some((f, least, most)) = mutate::find(name).filter(|_| !own) else {
            return Ok(false);
        };
        let Some(place) = place_of(of.clone()) else {
            let message = format!("{name} changes a list or map: it needs a variable before it");
            return Err(ScriptError::at(pos, message));
        };
        if !(least..=most).contains(&arguments.len()) {
            let message = format!("{name} takes {most} values, here are {}", arguments.len());
            return Err(ScriptError::at(pos, message));
        }
        let slot = self.slot_of(&place)?;
        self.expressions(&place.path)?;
        self.expressions(arguments)?;
        let depth = place.path.len() as u8;
        let arguments = arguments.len() as u8;
        self.emit(
            pos,
            Op::Change {
                f,
                slot,
                depth,
                arguments,
            },
        );
        Ok(true)
    }
}
