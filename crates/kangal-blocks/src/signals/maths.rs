// SPDX-License-Identifier: AGPL-3.0-or-later
//! What is worked out from the inputs at once.

use crate::part::{Now, Part};

/// The sum of the inputs, each with its weight, and a number.
pub struct Weighted {
    pub weights: Vec<f64>,
    pub plus: f64,
}

impl Weighted {
    pub fn of(weights: &[f64]) -> Weighted {
        Weighted {
            weights: weights.to_vec(),
            plus: 0.0,
        }
    }
}

impl Part for Weighted {
    fn inputs(&self) -> usize {
        self.weights.len()
    }

    fn outputs(&self) -> usize {
        1
    }

    fn give(&self, now: &Now, out: &mut [f64]) {
        let all = now.inputs.iter().zip(&self.weights);
        out[0] = self.plus + all.map(|(v, w)| v * w).sum::<f64>();
    }
}

/// So many inputs with each other.
pub struct Product(pub usize);

impl Part for Product {
    fn inputs(&self) -> usize {
        self.0
    }

    fn outputs(&self) -> usize {
        1
    }

    fn give(&self, now: &Now, out: &mut [f64]) {
        out[0] = now.inputs.iter().product();
    }
}

/// A smooth function of one or two inputs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Function {
    Divide,
    Power,
    Root,
    Exponential,
    Logarithm,
    Sine,
    Cosine,
    Tangent,
    ArcTangent,
}

impl Part for Function {
    fn inputs(&self) -> usize {
        match self {
            Function::Divide | Function::Power => 2,
            _ => 1,
        }
    }

    fn outputs(&self) -> usize {
        1
    }

    fn give(&self, now: &Now, out: &mut [f64]) {
        let u = now.inputs[0];
        out[0] = match self {
            Function::Divide => u / now.inputs[1],
            Function::Power => u.powf(now.inputs[1]),
            Function::Root => u.sqrt(),
            Function::Exponential => u.exp(),
            Function::Logarithm => u.ln(),
            Function::Sine => u.sin(),
            Function::Cosine => u.cos(),
            Function::Tangent => u.tan(),
            Function::ArcTangent => u.atan(),
        };
    }
}

/// Gives what it gets. At a `mark` a loop is opened to look at its gain.
pub struct Through {
    pub mark: bool,
}

impl Part for Through {
    fn inputs(&self) -> usize {
        1
    }

    fn outputs(&self) -> usize {
        1
    }

    fn give(&self, now: &Now, out: &mut [f64]) {
        out[0] = now.inputs[0];
    }

    fn is_mark(&self) -> bool {
        self.mark
    }
}
