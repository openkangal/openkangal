// SPDX-License-Identifier: AGPL-3.0-or-later
//! A whole field for new inputs, at once, from finished runs on one mesh
//! (docs/design/fast-models.md, "Fields"): the mean, a few main shapes of the
//! runs, and how much of each shape over the inputs.

use crate::dense::{dot, least_one};
use crate::{largest, main_shapes};
use kangal_optimize::{Trust, Variable};

/// The shapes left out may take this part of the error allowed.
const OF_SHAPES: f64 = 1.0 / 3.0;

/// Why there is no model.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NoField {
    /// So many runs are needed at least.
    TooFew(usize),
    /// The inputs change together, or one not at all, also when a single run
    /// is left out.
    Unclear,
    /// The fields are not of the same places.
    Unlike,
}

/// How much of a shape there is over the inputs.
enum Course {
    /// A constant, then a slope for each input.
    Plane(Vec<f64>),
    Laid(Box<Trust>),
}

pub struct Field {
    mean: Vec<f64>,
    shapes: Vec<Vec<f64>>,
    courses: Vec<Course>,
    /// The taught range of each input.
    pub ranges: Vec<[f64; 2]>,
}

fn row(at: &[f64]) -> Vec<f64> {
    std::iter::once(1.0).chain(at.iter().copied()).collect()
}

impl Field {
    /// From the inputs `at` and the field of each run; `is_bent`: the shapes
    /// follow the course that foretells best, else a plane, which is exact
    /// for what is linear.
    pub fn teach(
        at: &[Vec<f64>],
        fields: &[Vec<f64>],
        wished: f64,
        is_bent: bool,
    ) -> Result<Field, NoField> {
        let inputs = at.first().map_or(0, Vec::len);
        if at.len() < inputs + 1 || inputs == 0 {
            return Err(NoField::TooFew(inputs.max(1) + 2));
        }
        let places = fields.first().map_or(0, Vec::len);
        if fields.len() != at.len() || fields.iter().any(|f| f.len() != places) {
            return Err(NoField::Unlike);
        }
        let count = at.len() as f64;
        let mean: Vec<f64> = (0..places)
            .map(|n| fields.iter().map(|f| f[n]).sum::<f64>() / count)
            .collect();
        let apart = |f: &Vec<f64>| f.iter().zip(&mean).map(|(v, m)| v - m).collect();
        let apart: Vec<Vec<f64>> = fields.iter().map(apart).collect();
        let shapes = main_shapes(&apart, OF_SHAPES * wished, at.len() - 1);
        let end = |n: usize, start: f64, pick: fn(f64, f64) -> f64| {
            at.iter().map(|a| a[n]).fold(start, pick)
        };
        let ranges: Vec<[f64; 2]> = (0..inputs)
            .map(|n| {
                [
                    end(n, f64::INFINITY, f64::min),
                    end(n, f64::NEG_INFINITY, f64::max),
                ]
            })
            .collect();
        // In parts of the ranges: inputs of any size count alike.
        let part = |a: &Vec<f64>| -> Vec<f64> {
            let one = |(v, [low, high]): (&f64, &[f64; 2])| (v - low) / (high - low);
            a.iter().zip(&ranges).map(one).collect()
        };
        let variables: Vec<Variable> = (ranges.iter())
            .map(|r| Variable::new("", r[0], r[1]))
            .collect();
        let rows: Vec<Vec<f64>> = at.iter().map(|a| row(&part(a))).collect();
        let course = |shape: &Vec<f64>| {
            let parts: Vec<f64> = apart.iter().map(|f| dot(f, shape)).collect();
            if is_bent {
                // A shape without a course that foretells still has a plane.
                if let Ok((_, trust)) = Trust::best(&variables, at, &parts, 1) {
                    return Some(Course::Laid(Box::new(trust)));
                }
            }
            least_one(&rows, &parts).map(Course::Plane)
        };
        let courses: Option<Vec<Course>> = shapes.iter().map(course).collect();
        Ok(Field {
            courses: courses.ok_or(NoField::Unclear)?,
            mean,
            shapes,
            ranges,
        })
    }

    pub fn shapes(&self) -> usize {
        self.shapes.len()
    }

    /// Is every input inside what was taught?
    pub fn is_within(&self, at: &[f64]) -> bool {
        let one = |(v, [low, high]): (&f64, &[f64; 2])| {
            let slack = 1e-9 * (high - low);
            (low - slack..=high + slack).contains(v)
        };
        at.iter().zip(&self.ranges).all(one)
    }

    pub fn foretell(&self, at: &[f64]) -> Vec<f64> {
        let one = |(v, [low, high]): (&f64, &[f64; 2])| (v - low) / (high - low);
        let own = row(&at.iter().zip(&self.ranges).map(one).collect::<Vec<f64>>());
        let mut out = self.mean.clone();
        for (shape, course) in self.shapes.iter().zip(&self.courses) {
            let much = match course {
                Course::Plane(of) => dot(of, &own),
                Course::Laid(trust) => trust.value(at),
            };
            out.iter_mut().zip(shape).for_each(|(v, s)| *v += much * s);
        }
        out
    }

    /// What each run misses at its worst place when the model is made anew
    /// from the others, shapes included; as a part of the range of all runs.
    /// None for a run outside the range of the others: it can say nothing.
    pub fn left_out(
        at: &[Vec<f64>],
        fields: &[Vec<f64>],
        wished: f64,
        is_bent: bool,
    ) -> Result<Vec<Option<f64>>, NoField> {
        let without = |n: usize, all: &[Vec<f64>]| -> Vec<Vec<f64>> {
            let kept = all.iter().enumerate().filter(|(i, _)| *i != n);
            kept.map(|(_, v)| v.clone()).collect()
        };
        let one = |n: usize| {
            let own = Field::teach(&without(n, at), &without(n, fields), wished, is_bent)?;
            // A plane may be asked beyond its runs: there it is tested hardest.
            let is_fair = !is_bent || own.is_within(&at[n]);
            Ok(is_fair.then(|| miss(&own.foretell(&at[n]), &fields[n], fields)))
        };
        (0..at.len()).map(one).collect()
    }
}

/// The largest difference of two fields as a part of the range of `all`.
pub fn miss(a: &[f64], b: &[f64], all: &[Vec<f64>]) -> f64 {
    let every = || all.iter().flatten().copied();
    let whole = every().fold(f64::NEG_INFINITY, f64::max) - every().fold(f64::INFINITY, f64::min);
    let off = largest(a.iter().zip(b).map(|(a, b)| a - b));
    match off > 0.0 {
        true => off / whole.max(f64::MIN_POSITIVE),
        false => off,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 50 places, made of three loads that have nothing to do with each other.
    fn linear(at: &[f64]) -> Vec<f64> {
        let one = |n: usize| {
            let n = n as f64;
            2.0 + at[0] * (0.3 * n).sin() + at[1] * (0.05 * n).exp() + at[2] * (0.7 * n).cos()
        };
        (0..50).map(one).collect()
    }

    #[test]
    fn a_linear_study_is_foretold_exactly_far_outside() {
        let at: Vec<Vec<f64>> = [
            [0.0, 0.0, 0.0],
            [1.0, 0.0, 0.0],
            [0.0, 1.0, 0.0],
            [0.0, 0.0, 1.0],
            [1.0, 1.0, 1.0],
        ]
        .map(|a| a.to_vec())
        .to_vec();
        let fields: Vec<Vec<f64>> = at.iter().map(|a| linear(a)).collect();
        let own = Field::teach(&at, &fields, 1e-9, false).unwrap();
        assert_eq!(own.shapes(), 3);
        let new = [2.5, -1.0, 0.7];
        assert!(!own.is_within(&new));
        assert!(miss(&own.foretell(&new), &linear(&new), &fields) < 1e-11);
        let left = Field::left_out(&at, &fields, 1e-9, false).unwrap();
        assert!(left.iter().all(|m| m.unwrap() < 1e-10), "{left:?}");
    }

    #[test]
    fn a_bent_study_needs_a_bent_course() {
        // Two shapes, one by the square of the input.
        let field = |x: f64| -> Vec<f64> {
            (0..40)
                .map(|n| x * f64::from(n) + 10.0 * x * x * (0.2 * f64::from(n)).sin())
                .collect()
        };
        let at: Vec<Vec<f64>> = (0..7).map(|i| vec![0.5 * f64::from(i)]).collect();
        let fields: Vec<Vec<f64>> = at.iter().map(|a| field(a[0])).collect();
        let error = |is_bent| {
            let own = Field::teach(&at, &fields, 1e-3, is_bent).unwrap();
            miss(&own.foretell(&[1.75]), &field(1.75), &fields)
        };
        assert!(error(false) > 0.02 && error(true) < 5e-3, "{}", error(true));
        let left = Field::left_out(&at, &fields, 1e-3, true).unwrap();
        // The first and the last lie outside the others.
        assert!(left[0].is_none() && left[6].is_none() && left[3].unwrap() < 0.02);
    }

    #[test]
    fn inputs_that_change_together_are_refused() {
        let at: Vec<Vec<f64>> = (0..5)
            .map(|i| vec![f64::from(i), 2.0 * f64::from(i)])
            .collect();
        let fields: Vec<Vec<f64>> = at.iter().map(|a| vec![a[0], 1.0, a[1] * a[0]]).collect();
        let own = Field::teach(&at, &fields, 0.01, false);
        assert_eq!(own.err(), Some(NoField::Unclear));
        let own = Field::teach(&at[..1], &fields[..1], 0.01, false);
        assert_eq!(own.err(), Some(NoField::TooFew(4)));
    }
}
