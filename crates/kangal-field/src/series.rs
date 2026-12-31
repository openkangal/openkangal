// SPDX-License-Identifier: AGPL-3.0-or-later
//! A field over steps: time, load steps, modes or cases, with unit and names,
//! kept small in memory. See docs/design/field-exchange.md.

use std::borrow::Cow;
use std::fmt;
use std::sync::Arc;

use crate::{Field, FieldKind, FieldLocation};

/// What the steps of a series are.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StepKind {
    /// Step value: time, s. Rising.
    Time,
    /// Step value: load factor or step number. Rising.
    LoadStep,
    /// Step value: frequency, Hz, or buckling factor. Any order.
    Mode,
    /// Independent cases; the step value is free.
    Case,
}

impl StepKind {
    /// Whether values rise from step to step, so that there is something
    /// between two of them.
    pub fn is_ordered(self) -> bool {
        matches!(self, StepKind::Time | StepKind::LoadStep)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Step {
    pub value: f64,
    /// Free text; may be empty.
    pub name: String,
}

impl Step {
    pub fn new(value: f64, name: &str) -> Step {
        Step {
            value,
            name: name.to_string(),
        }
    }
}

/// What a field is, apart from its values.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FieldInfo {
    pub name: String,
    /// Unit as text, `MPa`; empty for a pure number.
    pub unit: String,
    pub location: FieldLocation,
    pub kind: FieldKind,
}

/// How values are kept. `Single` halves the memory and rounds to about seven
/// digits; a step with a value outside its range is kept in `Double`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Precision {
    Single,
    Double,
}

/// Values of one step; a step equal to the one before shares its memory.
#[derive(Clone, Debug)]
enum Stored {
    /// The same item everywhere, such as the zero step.
    Constant(Arc<[f64]>),
    Single(Arc<[f32]>),
    Double(Arc<[f64]>),
}

#[derive(Clone, Debug, PartialEq)]
pub enum SeriesError {
    WrongSize {
        expected: usize,
        got: usize,
    },
    NotFinite {
        index: usize,
    },
    /// The value of a time or load step does not rise.
    NotRising {
        previous: f64,
        got: f64,
    },
    /// Modes and cases have nothing between them.
    NotOrdered,
    /// The value asked for lies outside the steps.
    OutOfRange {
        value: f64,
    },
}

impl fmt::Display for SeriesError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SeriesError::WrongSize { expected, got } => {
                write!(f, "{expected} values expected, {got} given")
            }
            SeriesError::NotFinite { index } => write!(f, "value {index} is not a finite number"),
            SeriesError::NotRising { previous, got } => {
                write!(f, "step value {got} does not rise above {previous}")
            }
            SeriesError::NotOrdered => write!(f, "there is nothing between modes or cases"),
            SeriesError::OutOfRange { value } => write!(f, "{value} lies outside the steps"),
        }
    }
}

impl std::error::Error for SeriesError {}

/// One field over steps, all on the same nodes or elements.
#[derive(Clone, Debug)]
pub struct FieldSeries {
    info: FieldInfo,
    step_kind: StepKind,
    precision: Precision,
    /// Number of nodes or elements.
    items: usize,
    steps: Vec<Step>,
    stored: Vec<Stored>,
}

impl FieldSeries {
    /// An empty series on `items` nodes or elements.
    pub fn new(
        info: FieldInfo,
        step_kind: StepKind,
        items: usize,
        precision: Precision,
    ) -> FieldSeries {
        FieldSeries {
            info,
            step_kind,
            precision,
            items,
            steps: Vec::new(),
            stored: Vec::new(),
        }
    }

    /// Add a step; `values` holds all components of each item in turn.
    pub fn push(&mut self, step: Step, values: &[f64]) -> Result<(), SeriesError> {
        let n = self.info.kind.components();
        if values.len() != n * self.items {
            return Err(SeriesError::WrongSize {
                expected: n * self.items,
                got: values.len(),
            });
        }
        if let Some(index) = values.iter().position(|v| !v.is_finite()) {
            return Err(SeriesError::NotFinite { index });
        }
        if self.step_kind.is_ordered() {
            let previous = self.steps.last().map_or(f64::NEG_INFINITY, |s| s.value);
            if !(step.value > previous && step.value.is_finite()) {
                return Err(SeriesError::NotRising {
                    previous,
                    got: step.value,
                });
            }
        }
        let stored = self.store(values, n);
        self.steps.push(step);
        self.stored.push(stored);
        Ok(())
    }

    fn store(&self, values: &[f64], n: usize) -> Stored {
        if self.items > 1 && values.chunks_exact(n).all(|item| item == &values[..n]) {
            return Stored::Constant(values[..n].into());
        }
        let fits = |v: f64| {
            v == 0.0 || (v.abs() <= f64::from(f32::MAX) && v.abs() >= f64::from(f32::MIN_POSITIVE))
        };
        if self.precision == Precision::Single && values.iter().all(|&v| fits(v)) {
            if let Some(Stored::Single(last)) = self.stored.last() {
                if last.iter().zip(values).all(|(a, &b)| *a == b as f32) {
                    return Stored::Single(last.clone());
                }
            }
            return Stored::Single(values.iter().map(|&v| v as f32).collect());
        }
        if let Some(Stored::Double(last)) = self.stored.last() {
            if **last == *values {
                return Stored::Double(last.clone());
            }
        }
        Stored::Double(values.into())
    }

    pub fn info(&self) -> &FieldInfo {
        &self.info
    }

    pub fn step_kind(&self) -> StepKind {
        self.step_kind
    }

    pub fn precision(&self) -> Precision {
        self.precision
    }

    pub fn steps(&self) -> &[Step] {
        &self.steps
    }

    /// Number of steps.
    pub fn len(&self) -> usize {
        self.steps.len()
    }

    pub fn is_empty(&self) -> bool {
        self.steps.is_empty()
    }

    /// Number of nodes or elements.
    pub fn items(&self) -> usize {
        self.items
    }

    /// One component of one item at a step. Panics outside the range, like an
    /// index.
    pub fn value(&self, step: usize, item: usize, component: usize) -> f64 {
        let n = self.info.kind.components();
        assert!(
            item < self.items && component < n,
            "item {item}, component {component} is outside the field"
        );
        match &self.stored[step] {
            Stored::Constant(v) => v[component],
            Stored::Single(v) => f64::from(v[n * item + component]),
            Stored::Double(v) => v[n * item + component],
        }
    }

    /// All values of a step. Panics when there is no such step.
    pub fn values(&self, step: usize) -> Cow<'_, [f64]> {
        match &self.stored[step] {
            Stored::Constant(v) => Cow::Owned(v.repeat(self.items)),
            Stored::Single(v) => Cow::Owned(v.iter().map(|&x| f64::from(x)).collect()),
            Stored::Double(v) => Cow::Borrowed(v),
        }
    }

    /// A step as a plain field of a mesh.
    pub fn field(&self, step: usize) -> Field {
        Field {
            location: self.info.location,
            kind: self.info.kind,
            data: self.values(step).into_owned(),
        }
    }

    /// Values at a time or load factor, linear between two steps. Never
    /// extended beyond the first and the last step.
    pub fn at(&self, value: f64) -> Result<Vec<f64>, SeriesError> {
        if !self.step_kind.is_ordered() {
            return Err(SeriesError::NotOrdered);
        }
        let after = self.steps.partition_point(|s| s.value < value);
        if after == self.steps.len() || value.is_nan() {
            return Err(SeriesError::OutOfRange { value });
        }
        if self.steps[after].value == value {
            return Ok(self.values(after).into_owned());
        }
        if after == 0 {
            return Err(SeriesError::OutOfRange { value });
        }
        let (a, b) = (self.steps[after - 1].value, self.steps[after].value);
        let t = (value - a) / (b - a);
        Ok(self
            .values(after - 1)
            .iter()
            .zip(self.values(after).iter())
            .map(|(p, q)| p + t * (q - p))
            .collect())
    }

    /// Bytes the values take; shared steps count once.
    pub fn value_bytes(&self) -> usize {
        let mut total = 0;
        let mut previous = std::ptr::null();
        for s in &self.stored {
            let (at, size): (*const u8, usize) = match s {
                Stored::Constant(v) | Stored::Double(v) => (v.as_ptr().cast(), 8 * v.len()),
                Stored::Single(v) => (v.as_ptr().cast(), 4 * v.len()),
            };
            if at != previous {
                total += size;
            }
            previous = at;
        }
        total
    }
}
