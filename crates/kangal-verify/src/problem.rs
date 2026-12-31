// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a reference problem is made of (docs/design/verification.md).

use crate::VerifyError;

/// A problem with known answers.
#[derive(Clone, Debug)]
pub struct Problem {
    /// Short and permanent: names the problem in tests and in the table.
    pub id: &'static str,
    pub title: &'static str,
    pub physics: Physics,
    /// The part, what holds it and what loads it.
    pub about: &'static str,
    pub source: Source,
    pub inputs: Vec<Input>,
    /// The reference values, in the order in which the solver gives its own.
    pub checks: Vec<Check>,
    pub status: Status,
}

/// The kind of study a problem belongs to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Physics {
    Static,
    Frequency,
    Buckling,
    Thermal,
    ThermalStress,
    Response,
    Nonlinear,
    Fatigue,
    /// Where material should be.
    Topology,
    /// Shapes that follow from forces.
    Form,
    Flow,
    /// Bodies that hit each other.
    Impact,
    /// Cracks.
    Fracture,
    /// Mechanisms over time.
    Motion,
    Sound,
    /// Charges at rest.
    Electric,
    /// Steady currents and magnets.
    Magnetic,
    /// Electromagnetic waves, and lines they run along.
    Waves,
}

impl Physics {
    pub fn name(self) -> &'static str {
        match self {
            Physics::Static => "Static",
            Physics::Frequency => "Frequency",
            Physics::Buckling => "Buckling",
            Physics::Thermal => "Thermal",
            Physics::ThermalStress => "Thermal stress",
            Physics::Response => "Response",
            Physics::Nonlinear => "Nonlinear",
            Physics::Fatigue => "Fatigue",
            Physics::Topology => "Topology",
            Physics::Form => "Form finding",
            Physics::Flow => "Flow",
            Physics::Impact => "Impact",
            Physics::Fracture => "Fracture",
            Physics::Motion => "Motion",
            Physics::Sound => "Sound",
            Physics::Electric => "Electric field",
            Physics::Magnetic => "Magnetic field",
            Physics::Waves => "Waves",
        }
    }
}

/// Where the reference values come from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    /// A formula, derived or named in the comment of the problem's file.
    ClosedForm(&'static str),
    /// A published benchmark, by its public name.
    Benchmark(&'static str),
}

/// A value the problem is stated with.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Input {
    pub name: &'static str,
    pub value: f64,
    pub unit: &'static str,
}

impl Input {
    pub const fn new(name: &'static str, value: f64, unit: &'static str) -> Input {
        Input { name, value, unit }
    }
}

/// One reference value and how far off a result may be.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Check {
    pub quantity: &'static str,
    pub unit: &'static str,
    pub reference: f64,
    pub accept: Accept,
    /// The reference is what the model tends to under refinement, not an
    /// engineering approximation of it: only then does the error itself show
    /// the order of convergence.
    pub exact: bool,
}

impl Check {
    /// A value of the exact solution, to be met within a part of it.
    pub const fn exact(
        quantity: &'static str,
        unit: &'static str,
        reference: f64,
        part: f64,
    ) -> Check {
        Check {
            quantity,
            unit,
            reference,
            accept: Accept::Relative(part),
            exact: true,
        }
    }

    /// A value of a theory that is itself an approximation.
    pub const fn theory(
        quantity: &'static str,
        unit: &'static str,
        reference: f64,
        part: f64,
    ) -> Check {
        Check {
            exact: false,
            ..Check::exact(quantity, unit, reference, part)
        }
    }

    /// A residual that must vanish at every element size: a number without
    /// unit, already divided by the size of what it belongs to.
    pub const fn zero(quantity: &'static str, limit: f64) -> Check {
        Check {
            quantity,
            unit: "",
            reference: 0.0,
            accept: Accept::Absolute(limit),
            exact: true,
        }
    }

    /// How far `value` is off, in the terms of [`Check::accept`].
    pub fn error(&self, value: f64) -> f64 {
        let off = (value - self.reference).abs();
        match self.accept {
            Accept::Relative(_) => off / self.reference.abs(),
            Accept::Absolute(_) => off,
        }
    }

    /// Whether `value` is close enough; never for a value that is no number.
    pub fn passes(&self, value: f64) -> bool {
        let (Accept::Relative(limit) | Accept::Absolute(limit)) = self.accept;
        self.error(value) <= limit
    }
}

/// The largest error taken.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Accept {
    /// A part of the reference.
    Relative(f64),
    /// In the unit of the quantity.
    Absolute(f64),
}

/// Whether the program can solve the problem today.
#[derive(Clone, Copy, Debug)]
pub enum Status {
    Solved(Method),
    /// Listed for physics or conditions to come; what is missing.
    Open(&'static str),
}

/// How a problem is solved.
#[derive(Clone, Copy, Debug)]
pub struct Method {
    /// Element sizes, mm, coarse to fine.
    pub sizes: &'static [f64],
    /// The place in `sizes` from which on the accepted errors hold. The
    /// daily tests go up to it; the finer sizes are for the table.
    pub judged_from: usize,
    pub solve: fn(f64) -> Result<Run, VerifyError>,
}

/// What one computation gave.
#[derive(Clone, Debug, PartialEq)]
pub struct Run {
    pub elements: usize,
    pub nodes: usize,
    /// One for each check, in their order.
    pub values: Vec<f64>,
}
