// SPDX-License-Identifier: AGPL-3.0-or-later

use crate::part::Part;

/// Blocks with what goes into them. Blocks are named by their places.
#[derive(Default)]
pub struct Diagram {
    pub parts: Vec<Placed>,
    /// Joints that are one: block and joint of it, twice.
    pub joined: Vec<[(usize, usize); 2]>,
}

pub struct Placed {
    /// For what is told about it.
    pub name: String,
    pub part: Box<dyn Part>,
    /// As many as it has inputs.
    pub inputs: Vec<Feed>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Feed {
    Value(f64),
    /// The output of a block.
    From(usize, usize),
}

impl Diagram {
    /// Adds a block and says its place.
    pub fn add(&mut self, name: &str, part: impl Part + 'static, inputs: &[Feed]) -> usize {
        self.parts.push(Placed {
            name: name.to_owned(),
            part: Box::new(part),
            inputs: inputs.to_vec(),
        });
        self.parts.len() - 1
    }

    /// Joins joint `a` to joint `b`.
    pub fn join(&mut self, a: (usize, usize), b: (usize, usize)) {
        self.joined.push([a, b]);
    }
}
