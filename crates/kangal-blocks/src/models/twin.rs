// SPDX-License-Identifier: AGPL-3.0-or-later
//! A model of equations beside measured values: from beat to beat it goes on
//! by itself, and at each beat what is measured corrects its states.

use super::drawn;
use crate::part::{Now, Part, Turned};
use crate::signals::{beat, next_beat};
use crate::BlockError;
use kangal_base::intern;
use kangal_equations::{Model, Seat};
use kangal_twin::{Motion, Twin, Verdict};

/// Texts of events that hold names from models.
const MOST_NAMES: usize = 20_000;
/// Rounds of one event of the model.
const ROUNDS: usize = 50;

/// How far things may be off, as sizes in their own units.
#[derive(Clone, Debug, Default)]
pub struct Spread {
    /// Of each sensor.
    pub sensors: Vec<f64>,
    /// Of states at the start, and what the model misses of them in a beat;
    /// the others as usual.
    pub doubt: Vec<(String, f64)>,
    pub missing: Vec<(String, f64)>,
}

/// Of the size of a state, when nothing is told: its doubt at the start and
/// what the model misses of it in a beat.
const DOUBTED: f64 = 0.1;
const MISSED: f64 = 1e-4;

pub struct Beside {
    model: Model,
    twin: Twin,
    seat: Seat,
    /// Which of what is shown the sensors measure, and which comes out.
    measured: Vec<usize>,
    outputs: Vec<usize>,
    every: f64,
    steps: usize,
    /// The inputs since the last beat.
    inputs: Vec<f64>,
    names: Vec<String>,
    told: Told,
    first: Vec<f64>,
    why: Option<String>,
}

/// What was said already.
#[derive(Clone, Copy, Default)]
struct Told {
    changed: bool,
    unseen: bool,
    verdict: bool,
}

/// The model over one beat, for the filter.
struct Beat<'a> {
    model: &'a Model,
    seat: Seat,
    every: f64,
    steps: usize,
    measured: &'a [usize],
}

impl Motion for Beat<'_> {
    fn go(&mut self, x: &[f64]) -> Result<Vec<f64>, String> {
        let mut seat = self.seat.clone();
        seat.states.copy_from_slice(x);
        for _ in 0..self.steps {
            let done = self.model.ahead(&mut seat, self.every / self.steps as f64);
            done.map_err(|e| e.to_string())?;
        }
        Ok(seat.states)
    }

    fn seen(&mut self, x: &[f64]) -> Result<Vec<f64>, String> {
        self.seat.states.copy_from_slice(x);
        self.model
            .solve(&mut self.seat)
            .map_err(|e| e.to_string())?;
        let all = self.model.shown(&self.seat);
        Ok(self.measured.iter().map(|m| all[*m]).collect())
    }
}

impl Beside {
    /// `measured` and `outputs` are places among what `model` shows.
    pub fn new(
        model: Model,
        measured: Vec<usize>,
        outputs: Vec<usize>,
        spread: &Spread,
        every: f64,
        steps: usize,
    ) -> Result<Beside, BlockError> {
        if !(every > 0.0 && every.is_finite() && (1..=100_000).contains(&steps)) {
            return BlockError::drawn("a beat takes longer than 0 and has 1 step or more");
        }
        let seat = model
            .begin(&vec![0.0; model.inputs().len()])
            .map_err(drawn)?;
        let names: Vec<String> = model.states().map(str::to_owned).collect();
        let size = |v: &f64| if *v == 0.0 { 1.0 } else { v.abs() };
        let sizes: Vec<f64> = seat.states.iter().map(size).collect();
        let of = |given: &[(String, f64)], usual: f64| -> Result<Vec<f64>, BlockError> {
            let mut out: Vec<f64> = sizes.iter().map(|s| usual * s).collect();
            for (name, v) in given {
                match names.iter().position(|n| n == name) {
                    Some(i) => out[i] = *v,
                    None => {
                        return BlockError::drawn(format!(
                            "{name} is no state of the model: it has {}",
                            names.join(", ")
                        ));
                    }
                }
            }
            Ok(out)
        };
        let (doubt, missing) = (of(&spread.doubt, DOUBTED)?, of(&spread.missing, MISSED)?);
        let twin = Twin::new(
            seat.states.clone(),
            &doubt,
            &missing,
            &spread.sensors,
            sizes,
        );
        let mut out = Beside {
            twin: twin.map_err(drawn)?,
            inputs: seat.inputs.clone(),
            first: Vec::new(),
            told: Told::default(),
            why: None,
            model,
            seat,
            measured,
            outputs,
            every,
            steps,
            names,
        };
        out.first = out.shown();
        out.first.push(-1.0);
        Ok(out)
    }

    /// What comes out: the outputs, the surprise and how many values were
    /// left out.
    fn shown(&self) -> Vec<f64> {
        let all = self.model.shown(&self.seat);
        let mut out: Vec<f64> = self.outputs.iter().map(|o| all[*o]).collect();
        out.push(self.twin.surprise().unwrap_or(1.0));
        out.push(self.twin.left_out as f64);
        out
    }

    fn beat(&self) -> Beat<'_> {
        Beat {
            model: &self.model,
            seat: self.seat.clone(),
            every: self.every,
            steps: self.steps,
            measured: &self.measured,
        }
    }

    /// The seat at the hidden values, and what the model does at an event.
    fn take(&mut self) -> Result<(), String> {
        let told = |e: kangal_equations::EquationError| e.to_string();
        self.seat.states.copy_from_slice(&self.twin.x);
        for _ in 0..ROUNDS {
            self.model.put_back(&mut self.seat).map_err(told)?;
            self.model.solve(&mut self.seat).map_err(told)?;
            if !self.model.switch(&mut self.seat).map_err(told)? {
                self.twin.x.copy_from_slice(&self.seat.states);
                return Ok(());
            }
        }
        Err("the model switches to and fro without end".into())
    }

    fn go(&mut self, now: &Now, is_first: bool) -> Result<(), String> {
        let inputs = self.model.inputs().len();
        if !is_first {
            self.seat.inputs.copy_from_slice(&self.inputs);
            let mut twin = self.twin.clone();
            twin.go(&mut self.beat())?;
            self.twin = twin;
        }
        self.seat.t = now.t;
        self.inputs.copy_from_slice(&now.inputs[..inputs]);
        self.seat.inputs.copy_from_slice(&self.inputs);
        self.take()?;
        let values: Vec<Option<f64>> = now.inputs[inputs..].iter().map(|v| Some(*v)).collect();
        let mut twin = self.twin.clone();
        twin.correct(&mut self.beat(), &values)?;
        self.twin = twin;
        self.take()
    }

    /// Says once what there is to say.
    fn news(&mut self) -> &'static str {
        let verdict = self.twin.verdict();
        if verdict == Verdict::Changed && !self.told.changed {
            self.told.changed = true;
            return "many values in a row do not fit: the sensor or the machine has changed, nothing is corrected any more";
        }
        if let Some(i) = self.twin.unseen().filter(|_| !self.told.unseen) {
            self.told.unseen = true;
            let text = format!("{} cannot be told from these sensors", self.names[i]);
            return intern::text_within(&text, MOST_NAMES)
                .unwrap_or("a hidden value cannot be told from these sensors");
        }
        if self.told.verdict {
            return "";
        }
        let own = match verdict {
            Verdict::Worse => "the model or a sensor is worse than told",
            Verdict::Better => "the model and the sensors are better than told",
            _ => return "",
        };
        self.told.verdict = true;
        own
    }
}

impl Part for Beside {
    fn inputs(&self) -> usize {
        self.model.inputs().len() + self.measured.len()
    }

    fn outputs(&self) -> usize {
        self.outputs.len() + 2
    }

    /// What comes out, and the beat it is of.
    fn memory(&self) -> Vec<f64> {
        self.first.clone()
    }

    fn is_direct(&self) -> bool {
        false
    }

    fn give(&self, now: &Now, out: &mut [f64]) {
        out.copy_from_slice(&now.memory[..out.len()]);
    }

    fn turn(&mut self, now: &Now, to: &mut Turned) -> Option<&'static str> {
        let own = beat(now.t, self.every);
        let last = now.memory[now.memory.len() - 1];
        if own <= last || self.why.is_some() {
            return None;
        }
        if let Err(why) = self.go(now, last < 0.0) {
            self.why = Some(why);
            return None;
        }
        let mut out = self.shown();
        out.push(own);
        to.memory.copy_from_slice(&out);
        Some(self.news())
    }

    fn next(&self, t: f64, _memory: &[f64]) -> Option<f64> {
        Some(next_beat(t, self.every))
    }

    fn pass(&mut self, now: &Now, settled: bool) -> Result<(), String> {
        // Until the next beat the inputs count as they are once all has
        // settled at this one.
        let last = now.memory[now.memory.len() - 1] * self.every;
        if settled && (now.t - last).abs() <= 1e-6 * self.every {
            let inputs = self.inputs.len();
            self.inputs.copy_from_slice(&now.inputs[..inputs]);
        }
        match self.why.take() {
            Some(why) => Err(why),
            None => Ok(()),
        }
    }

    fn jumps(&self) -> bool {
        true
    }
}
