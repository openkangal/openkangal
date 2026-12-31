// SPDX-License-Identifier: AGPL-3.0-or-later
//! A model of equations in the time engine: its states go on with those of
//! the other blocks, its other unknowns are solved wherever it is asked.

use super::drawn;
use crate::part::{Now, Part, Turned};
use crate::BlockError;
use kangal_equations::{EquationError, Model, Seat};
use std::cell::{RefCell, RefMut};

pub struct Equations {
    model: Model,
    outputs: usize,
    begin: Seat,
    /// Where it was asked last: a good guess for the next time.
    seat: RefCell<Seat>,
    /// Why it had no numbers when it was asked last.
    why: RefCell<Option<EquationError>>,
}

impl Equations {
    /// `model` with what is shown of it already told. It begins with all its
    /// inputs at 0.
    pub fn new(model: Model) -> Result<Equations, BlockError> {
        let begin = model
            .begin(&vec![0.0; model.inputs().len()])
            .map_err(drawn)?;
        Ok(Equations {
            outputs: model.shown(&begin).len(),
            seat: RefCell::new(begin.clone()),
            why: RefCell::new(None),
            begin,
            model,
        })
    }

    /// The model at `now` with everything solved; none: no numbers fit.
    fn at(&self, now: &Now) -> Option<RefMut<'_, Seat>> {
        let mut seat = self.seat.borrow_mut();
        seat.t = now.t;
        seat.inputs.copy_from_slice(now.inputs);
        seat.states.copy_from_slice(now.states);
        seat.kept.copy_from_slice(now.memory);
        let done = self.model.solve(&mut seat);
        let is_good = done.is_ok();
        *self.why.borrow_mut() = done.err();
        is_good.then_some(seat)
    }

    fn why(&self) -> String {
        let own = self.why.borrow();
        own.as_ref()
            .map_or_else(|| "no numbers fit".to_owned(), ToString::to_string)
    }
}

impl Part for Equations {
    fn inputs(&self) -> usize {
        self.model.inputs().len()
    }

    fn outputs(&self) -> usize {
        self.outputs
    }

    fn states(&self) -> Vec<f64> {
        self.begin.states.clone()
    }

    fn memory(&self) -> Vec<f64> {
        self.begin.kept.clone()
    }

    fn give(&self, now: &Now, out: &mut [f64]) {
        match self.at(now) {
            Some(seat) => out.copy_from_slice(&self.model.shown(&seat)),
            None => out.fill(f64::NAN),
        }
    }

    fn slopes(&self, now: &Now, out: &mut [f64]) {
        match self.at(now) {
            Some(seat) => out.copy_from_slice(&self.model.slopes(&seat)),
            // The step is taken again, shorter.
            None => out.fill(f64::NAN),
        }
    }

    fn put_back(&self, now: &Now) -> Result<Option<Vec<f64>>, String> {
        let Some(mut seat) = self.at(now) else {
            return Err(self.why());
        };
        let any = self.model.put_back(&mut seat).map_err(|e| e.to_string())?;
        Ok(any.then(|| seat.states.clone()))
    }

    fn holds(&self, now: &Now, out: &mut Vec<f64>) {
        // Always as many, whatever comes of it.
        if self.at(now).is_none() {
            let mut own = Vec::new();
            self.model.margins(&self.begin, &mut own);
            out.extend(own.iter().map(|_| 0.0));
            return;
        }
        self.model.margins(&self.seat.borrow(), out);
    }

    fn turn(&mut self, now: &Now, to: &mut Turned) -> Option<&'static str> {
        let mut seat = self.at(now)?;
        match self.model.switch(&mut seat) {
            Ok(false) => None,
            Ok(true) => {
                to.states.copy_from_slice(&seat.states);
                to.memory.copy_from_slice(&seat.kept);
                Some("")
            }
            Err(e) => {
                *self.why.borrow_mut() = Some(e);
                None
            }
        }
    }

    fn next(&self, t: f64, _memory: &[f64]) -> Option<f64> {
        self.model.next(t)
    }

    fn pass(&mut self, now: &Now, settled: bool) -> Result<(), String> {
        // What went wrong in an event is told here.
        if let Some(e) = self.why.borrow_mut().take() {
            return Err(e.to_string());
        }
        let Some(seat) = self.at(now) else {
            return Err(self.why());
        };
        match settled {
            true => self.model.check(&seat).map_err(|e| e.to_string()),
            false => Ok(()),
        }
    }
}
