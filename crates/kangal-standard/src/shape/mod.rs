// SPDX-License-Identifier: AGPL-3.0-or-later
//! The solid of a standard part, built from turned and drawn pieces by the
//! kernel, every face with a number that stays the same from size to size.

mod body;
mod helix;
mod outline;
mod pieces;
mod threads;
mod wire;

pub use body::Body;
pub use helix::swept_along;
pub use outline::{circle, Outline};
pub use pieces::{hexagon, hexagon_prism, regular_polygon, six_lobes};
pub use wire::{bent, curve};

use crate::family::Refusal;
use crate::part::ThreadRun;
use kangal_kernel::brep::Solid;

/// The piece of the first modelled thread; families use lower numbers.
const THREADS: u32 = 90;

/// A finished part.
#[derive(Clone, Debug)]
pub struct Shape {
    pub solid: Solid,
    /// For every face of the solid its number, each once.
    pub faces: Vec<u32>,
    pub threads: Vec<ThreadRun>,
}

impl Shape {
    pub fn new(body: Body, threads: Vec<ThreadRun>) -> Shape {
        let faces = body.face_numbers();
        Shape {
            solid: body.solid,
            faces,
            threads,
        }
    }

    /// The grooves of the threads cut into the solid.
    pub fn with_modelled_threads(self) -> Result<Shape, Refusal> {
        let mut body = Body::numbered(self.solid, self.faces);
        for (k, run) in self.threads.iter().enumerate() {
            body = body.without(&threads::groove(THREADS + k as u32, run)?)?;
        }
        Ok(Shape::new(body, self.threads))
    }
}
