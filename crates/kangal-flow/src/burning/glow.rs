// SPDX-License-Identifier: AGPL-3.0-or-later
//! What walls and openings are to the light of a flame ([`Light`]).

use super::Behind;
use crate::scheme::{Cells, Edge};
use crate::shine::light::{beside, film, Light};

pub(super) struct Glow {
    light: Light,
    /// What the walls take up.
    shine: f64,
}

impl Glow {
    pub fn new(cells: &Cells, behind: &[Behind], shine: f64, t: f64) -> Glow {
        let edges: Vec<Edge> = behind.iter().map(|b| edge(*b, shine, t)).collect();
        Glow {
            light: Light::new(cells, &edges, t),
            shine,
        }
    }

    /// W/m² into the gas at piece `i`.
    pub fn entering(&self, i: usize) -> f64 {
        self.light.entering[i]
    }

    /// One round for gas of these temperatures, `takes_up` 1/m; gives what light brings
    /// to each cell, W/m³, and by how much less for each K the cell is warmer.
    pub fn round(
        &mut self,
        cells: &Cells,
        behind: &[Behind],
        takes_up: &[f64],
        [t, t_at]: [&[f64]; 2],
    ) -> Vec<[f64; 2]> {
        let edges: Vec<Edge> = (behind.iter().zip(t_at))
            .map(|(b, t)| edge(*b, self.shine, *t))
            .collect();
        self.light.round(cells, &edges, takes_up, t)
    }

    /// By how much more a wall of this temperature gives off when it is a K warmer,
    /// W/(m² K).
    pub fn film(&self, t: f64) -> f64 {
        film(self.shine, t)
    }
}

/// Walls of no known temperature throw all light back; openings look into a black room
/// as warm as what would enter.
fn edge(behind: Behind, shine: f64, t: f64) -> Edge {
    match behind {
        Behind::Holds(_) | Behind::Loses { .. } => beside(shine, t),
        Behind::Open(t) => beside(1.0, t),
        Behind::Gives(_) => Edge::Enters(0.0),
    }
}
