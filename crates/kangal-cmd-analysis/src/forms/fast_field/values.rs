// SPDX-License-Identifier: AGPL-3.0-or-later
//! The values a Fast Field study foretells, each by itself: what a run has of
//! them, the model that foretells best, and its told error.

use crate::analysis_fields::Step;
use glam::DVec3;
use kangal_fast::{Field, NoField};

/// A kind of value of the nodes, as one row of numbers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Of {
    /// All six components: the equivalent stress has kinks and is made of
    /// them afterwards.
    Stress,
    Moved,
    Temperature,
    Pressure,
    Film,
}

impl Of {
    pub(super) const ALL: [Of; 5] = [
        Of::Stress,
        Of::Moved,
        Of::Temperature,
        Of::Pressure,
        Of::Film,
    ];

    pub(super) fn name(self) -> &'static str {
        match self {
            Of::Stress => "Stress",
            Of::Moved => "Displacement",
            Of::Temperature => "Temperature",
            Of::Pressure => "Pressure",
            Of::Film => "Film",
        }
    }

    /// Those of `step` with `nodes` nodes; none: it has none.
    pub(super) fn read(self, step: &Step, nodes: usize) -> Option<Vec<f64>> {
        let (out, each): (Vec<f64>, usize) = match self {
            Of::Stress => (step.stress.iter().flatten().copied().collect(), 6),
            Of::Moved => {
                let all = step.displacement.iter().flat_map(|d| d.to_array());
                (all.collect(), 3)
            }
            Of::Temperature => (step.temperature.clone(), 1),
            Of::Pressure => (step.pressure.clone(), 1),
            Of::Film => (step.film.clone(), 1),
        };
        (nodes > 0 && out.len() == each * nodes).then_some(out)
    }

    pub(super) fn write(self, values: Vec<f64>, step: &mut Step) {
        match self {
            Of::Stress => {
                let all = values.chunks_exact(6);
                step.stress = all.map(|s| [s[0], s[1], s[2], s[3], s[4], s[5]]).collect();
                let size = crate::analysis_stress::von_mises;
                step.von_mises = step.stress.iter().map(size).collect();
            }
            Of::Moved => {
                let all = values.chunks_exact(3);
                step.displacement = all.map(DVec3::from_slice).collect();
            }
            Of::Temperature => step.temperature = values,
            Of::Pressure => step.pressure = values,
            Of::Film => step.film = values,
        }
    }
}

/// A value with its model.
pub(super) struct Value {
    pub(super) of: Of,
    pub(super) model: Field,
    pub(super) is_bent: bool,
    /// What each run misses when it is left out or only tests, as a part of
    /// the range of all; none: it lies outside the others.
    pub(super) misses: Vec<Option<f64>>,
}

impl Value {
    /// The worst single one.
    pub(super) fn told(&self) -> f64 {
        let all = self.misses.iter().flatten().copied();
        all.fold(0.0, kangal_field::larger)
    }

    /// Learned from all runs but the last `testing`.
    pub(super) fn learned(
        of: Of,
        at: &[Vec<f64>],
        fields: &[Vec<f64>],
        testing: usize,
        wished: f64,
        may_bend: bool,
    ) -> Result<Value, NoField> {
        let count = at.len() - testing.min(at.len());
        let (own, own_fields) = (&at[..count], &fields[..count]);
        let made = |is_bent: bool| -> Result<Value, NoField> {
            let mut misses = Field::left_out(own, own_fields, wished, is_bent)?;
            let model = Field::teach(own, own_fields, wished, is_bent)?;
            for (at, field) in at.iter().zip(fields).skip(count) {
                misses.push(Some(kangal_fast::miss(&model.foretell(at), field, fields)));
            }
            Ok(Value {
                of,
                model,
                is_bent,
                misses,
            })
        };
        let plane = made(false)?;
        if !may_bend || plane.told() <= wished {
            return Ok(plane);
        }
        // Something has to test it, else nothing says that it is better.
        let bent = made(true)
            .ok()
            .filter(|v| v.misses.iter().any(Option::is_some));
        Ok(match bent {
            Some(bent) if bent.told() < plane.told() => bent,
            _ => plane,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_go_into_a_step_and_come_back() {
        let mut step = Step::default();
        Of::Stress.write(vec![30.0, 0.0, 0.0, 0.0, 0.0, 0.0], &mut step);
        Of::Moved.write(vec![1.0, 2.0, 2.0], &mut step);
        assert_eq!(step.von_mises, [30.0]);
        assert_eq!(step.displacement[0].length(), 3.0);
        assert_eq!(Of::Moved.read(&step, 1).unwrap(), [1.0, 2.0, 2.0]);
        assert_eq!(Of::Film.read(&step, 1), None);
        assert_eq!(Of::Stress.read(&step, 2), None);
    }

    /// What goes evenly with the input keeps the plane; a square needs more.
    #[test]
    fn a_plane_stays_as_long_as_it_is_good_enough() {
        let at: Vec<Vec<f64>> = (0..7).map(|i| vec![f64::from(i)]).collect();
        let of = |f: fn(f64) -> f64| -> Vec<Vec<f64>> {
            let one = |a: &Vec<f64>| (1..9).map(|n| f64::from(n) * f(a[0])).collect();
            at.iter().map(one).collect()
        };
        let made = |fields: &[Vec<f64>]| {
            Value::learned(Of::Temperature, &at, fields, 1, 0.01, true).unwrap()
        };
        let even = made(&of(|x| 3.0 + x));
        assert!(!even.is_bent && even.told() < 1e-9 && even.misses.len() == 7);
        let square = made(&of(|x| x * x));
        assert!(square.is_bent && square.told() < 0.01, "{}", square.told());
    }
}
