// SPDX-License-Identifier: AGPL-3.0-or-later
//! From the numbers the optimisation changes to the densities of the part,
//! and the derivatives back: symmetry, member size, the way the part is
//! made, and what is kept or empty.

mod cut;
mod draw;
mod member;
mod print;
mod same;
mod samples;
mod turned;
mod widest;

#[cfg(test)]
mod shape_tests;

use crate::problem::{Cell, Process, Repeat, Shape};
use cut::Cut;
use draw::Draw;
use kangal_voxel::Frame;
use member::Member;
use print::Print;
use same::Same;
use turned::Turned;

pub(crate) use member::{Edge, DILATED, ERODED, MIDDLE};
pub(crate) use widest::Widest;

enum Made {
    Any,
    Printed(Print),
    Drawn(Draw),
    Cut(Cut),
}

/// The way from the changed numbers to the densities.
pub(crate) struct Way {
    cells: Vec<Cell>,
    same: Vec<Same>,
    turned: Vec<Turned>,
    member: Member,
    made: Made,
}

/// The densities of a part and what is needed to go back.
pub(crate) struct Walked {
    pub density: Vec<f32>,
    /// Before the process.
    clear: Vec<f32>,
    edge: Option<Edge>,
}

impl Way {
    pub fn new(frame: &Frame, cells: &[Cell], shape: &Shape) -> Way {
        let mut same: Vec<Same> = shape
            .mirrors
            .iter()
            .map(|(axis, at)| Same::mirrored(frame, cells, *axis, *at))
            .collect();
        let mut made = Made::Any;
        match shape.process {
            Process::Any => {}
            Process::Printed(d) => made = Made::Printed(Print::new(frame.dims, cells, d)),
            Process::Drawn { pull, parting } => {
                made = Made::Drawn(Draw::new(frame, pull, parting));
            }
            Process::Extruded { axis } => same.push(Same::extruded(frame, cells, axis)),
            Process::Cut(tools) => made = Made::Cut(Cut::new(frame, tools)),
        }
        let mut turned = Vec::new();
        for r in &shape.repeats {
            match *r {
                Repeat::Along { axis, count } => {
                    same.push(Same::repeated(frame, cells, axis, count));
                }
                Repeat::About {
                    axis,
                    through,
                    count,
                    folded,
                } => turned.push(Turned::new(frame, cells, (axis, through), count, folded)),
            }
        }
        Way {
            cells: cells.to_vec(),
            same,
            turned,
            member: Member::new(frame, cells, shape),
            made,
        }
    }

    /// The means over the neighbourhoods for the numbers `x`.
    pub fn averages(&self, x: &[f32]) -> Vec<f32> {
        let mut own = x.to_vec();
        for s in &self.same {
            s.level(&mut own);
        }
        for t in &self.turned {
            own = t.copied(&own);
        }
        self.fix(&mut own);
        self.member.average(&own)
    }

    /// The densities for these means. `edge`: how clear the edges are and at
    /// which level, `None` for soft ones.
    pub fn densities(&self, averages: &[f32], edge: Option<Edge>) -> Walked {
        let mut clear = averages.to_vec();
        if let Some(edge) = edge {
            edge.sharpen(&mut clear);
        }
        self.fix(&mut clear);
        let mut density = match &self.made {
            Made::Any => clear.clone(),
            Made::Printed(p) => p.printed(&clear),
            Made::Drawn(d) => d.drawn(&clear),
            Made::Cut(c) => c.left(&clear),
        };
        self.fix(&mut density);
        Walked {
            density,
            clear,
            edge,
        }
    }

    /// Turns derivatives by the densities into derivatives by the numbers.
    pub fn back(&self, averages: &[f32], walked: &Walked, mut slope: Vec<f32>) -> Vec<f32> {
        self.only_free(&mut slope);
        let mut slope = match &self.made {
            Made::Any => slope,
            Made::Printed(p) => p.back(&walked.clear, &walked.density, slope),
            Made::Drawn(d) => d.back(&walked.clear, slope),
            Made::Cut(c) => c.back(&walked.clear, &slope),
        };
        self.only_free(&mut slope);
        if let Some(edge) = walked.edge {
            edge.slopes(averages, &mut slope);
        }
        let mut slope = self.member.back(&slope);
        self.only_free(&mut slope);
        for t in self.turned.iter().rev() {
            slope = t.back(&slope);
        }
        for s in self.same.iter().rev() {
            s.level(&mut slope);
        }
        slope
    }

    fn fix(&self, density: &mut [f32]) {
        for (d, c) in density.iter_mut().zip(&self.cells) {
            match c {
                Cell::Free => {}
                Cell::Kept => *d = 1.0,
                Cell::Empty => *d = 0.0,
            }
        }
    }

    fn only_free(&self, slope: &mut [f32]) {
        for (s, c) in slope.iter_mut().zip(&self.cells) {
            if *c != Cell::Free {
                *s = 0.0;
            }
        }
    }
}
