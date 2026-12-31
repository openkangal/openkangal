// SPDX-License-Identifier: AGPL-3.0-or-later
//! Computations of plugins in the open part (docs/design/
//! plugin-computations.md): kept, computed again and taken out, each as one
//! undo step. What they are is in the step, so a journal needs no plugin.

use crate::computation::Computation;
use crate::doc::Document;
use crate::journal::Step;
use crate::params::ParamError;
use crate::session::Session;

impl Session {
    /// Keeps `c` in the part, in the place of the one with its id or as a
    /// new one. The error says why not; the part is then as it was.
    pub fn keep_computation(&mut self, c: Computation) -> Result<u64, String> {
        let step = Step::KeepComputation {
            computation: Box::new(c.clone()),
        };
        self.computations_change(step, |doc| doc.keep_computation(c))
    }

    /// Takes computation `id` and its parameters out of the part; formulas
    /// that read them keep the values.
    pub fn forget_computation(&mut self, id: u64) -> Result<(), String> {
        let step = Step::ForgetComputation { id };
        let there = self.computations_change(step, |doc| doc.forget_computation(id))?;
        match there {
            true => Ok(()),
            false => Err("the part has no such computation".into()),
        }
    }

    fn computations_change<T>(
        &mut self,
        step: Step,
        change: impl FnOnce(&mut Document) -> Result<T, ParamError>,
    ) -> Result<T, String> {
        if self.refuses_edit() {
            return Err("this document is read-only".into());
        }
        if !self.cx.doc.is_part() {
            return Err("only a part keeps computations".into());
        }
        let rec = self.rec(|_| Some(step));
        let mut trial = self.cx.doc.without_history();
        let made = match change(&mut trial) {
            Ok(made) => made,
            Err(why) => {
                rec.discard();
                return Err(why.text(self.lang));
            }
        };
        if trial.state == self.cx.doc.state {
            rec.discard();
        } else {
            self.cx.doc.checkpoint();
            self.cx.doc.state = trial.state;
        }
        self.refresh();
        Ok(made)
    }
}
