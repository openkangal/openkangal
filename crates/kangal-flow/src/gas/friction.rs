// SPDX-License-Identifier: AGPL-3.0-or-later
//! What rubs and conducts: between two cells, and at the walls.

use super::edges::Heated;
use super::point::{Five, Point};
use super::slopes::Slope;
use super::Gas;
use crate::scheme::{BoundShape, Cells};
use crate::solve::friction::slip;
use crate::turbulence::temperature_law;
use glam::{DMat3, DVec3};

/// Heat spreads by turbulence nearly as momentum does.
const TURBULENT_PRANDTL: f64 = 0.85;

/// Viscosity of the gas itself and the one added by turbulence.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Thick {
    pub own: f64,
    pub added: f64,
}

impl Thick {
    pub fn sum(&self) -> f64 {
        self.own + self.added
    }

    /// W/(m K), at Pa and K. The gas itself conducts as when it is thin; what eddies carry is
    /// what it holds.
    fn conducts(&self, gas: &Gas, pressure: f64, temperature: f64) -> f64 {
        let thin = gas.heat_capacity_at(temperature);
        let holds = match gas.dense {
            None => thin,
            Some(_) => gas.capacity_at(pressure, temperature),
        };
        thin * (self.own / gas.prandtl) + holds * (self.added / TURBULENT_PRANDTL)
    }
}

/// Passes from the first cell of a face to the second by friction and conduction.
pub(super) fn between(
    gas: &Gas,
    cells: &Cells,
    face: usize,
    (a, b): (&Point, &Point),
    (sa, sb): (&Slope, &Slope),
    thick: Thick,
) -> Five {
    let (f, shape) = (&cells.faces[face], &cells.face[face]);
    let step = f.step();
    let square = f.area / shape.size;
    let part = square / step.dot(square).max(0.2 * step.length());
    // The mean of both cells, with the change along the way between them as it is.
    let mean = |x: DVec3, y: DVec3, change: f64| {
        let m = shape.mean(x, y);
        m + part * (change - m.dot(step))
    };
    let warm = mean(
        sa.temperature,
        cells.to_first(face, sb.temperature),
        b.temperature - a.temperature,
    );
    let there = cells.to_first(face, b.velocity);
    let both = shape.mean(sa.velocity, cells.slope_to_first(face, sb.velocity));
    let miss = (there - a.velocity) - both * step;
    let turn = both + DMat3::from_cols(miss * part.x, miss * part.y, miss * part.z);
    let grows = turn.x_axis.x + turn.y_axis.y + turn.z_axis.z;
    let pull =
        (turn * f.area + turn.transpose() * f.area - f.area * (2.0 / 3.0 * grows)) * thick.sum();
    let velocity = shape.mean(a.velocity, there);
    Five {
        mass: 0.0,
        momentum: -pull,
        energy: -pull.dot(velocity)
            - warm.dot(f.area)
                * thick.conducts(
                    gas,
                    shape.mean(a.pressure, b.pressure),
                    shape.mean(a.temperature, b.temperature),
                ),
    }
}

/// The gas beside a piece of a wall.
pub(super) struct Beside<'a> {
    pub shape: &'a BoundShape,
    pub q: &'a Point,
    pub slope: &'a Slope,
    /// The velocity of the wall, and how fast it turns, rad/s.
    pub moves: DVec3,
    pub spin: DVec3,
    pub own: f64,
    /// The viscosity that gives the friction over the distance of the cell.
    pub rubs: f64,
    /// Velocity that measures a turbulent layer, m/s; `None`: laminar.
    pub friction: Option<f64>,
}

/// What a wall does to the gas.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Touch {
    /// The pull of the gas on the wall, Pa.
    pub shear: DVec3,
    /// Into the gas, W/m².
    pub heat: f64,
    /// W/(m² K), and the temperature of the gas it counts from: that an insulated
    /// wall would take.
    pub film: f64,
    pub around: f64,
}

impl Beside<'_> {
    pub fn touch(&self, gas: &Gas, heat: Heated) -> Touch {
        let (s, q) = (self.shape, self.q);
        let law = self.friction.is_some();
        let past = slip(s, q.velocity, &self.slope.velocity, self.moves, law);
        let capacity = gas.capacity_at(q.pressure, q.temperature);
        let prandtl = match gas.dense {
            None => gas.prandtl,
            Some(_) => gas.prandtl * capacity / gas.heat_capacity_at(q.temperature),
        };
        let ratio = self.friction.map_or(1.0, |star| {
            let y = q.density(gas) * star * s.apart / self.own;
            if y > 1e-6 {
                (prandtl * y / temperature_law(y, prandtl)).max(1.0)
            } else {
                1.0
            }
        });
        let film = self.own * capacity / prandtl * ratio / s.apart;
        // Friction warms the layer.
        let keeps = if law { prandtl.cbrt() } else { prandtl };
        let speed = q.velocity - self.moves;
        let along = speed - s.unit * speed.dot(s.unit);
        let near = q.temperature + self.slope.temperature.dot(s.shift);
        let around = near + keeps * along.length_squared() / (2.0 * capacity);
        let heat = match heat {
            Heated::Flux(q) => q,
            Heated::Temperature(t) => film * (t - around),
            Heated::Film(h, behind) => film * h / (film + h) * (behind - around),
        };
        Touch {
            // What turns with the wall changes its velocity, but is not sheared.
            shear: past * (self.rubs / s.apart) - s.unit.cross(self.spin) * self.own,
            heat,
            film,
            around,
        }
    }
}

impl Touch {
    /// Leaves the gas through a piece of this size.
    pub fn passes(&self, size: f64, moves: DVec3) -> Five {
        Five {
            mass: 0.0,
            momentum: self.shear * size,
            energy: (self.shear.dot(moves) - self.heat) * size,
        }
    }
}
