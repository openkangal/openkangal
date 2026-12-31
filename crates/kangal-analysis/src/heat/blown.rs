// SPDX-License-Identifier: AGPL-3.0-or-later
//! The film on a face a fluid is blown over or flows through, from its speed
//! (docs/design/heat.md, "Blown faces"). The formulas are those of
//! `kangal_flow::hand`; outside what they were measured for there is no film.

use super::passing::{pipe_film, prandtl, pressed_air};
use kangal_flow::hand::{ball_nusselt, plate_nusselt, plate_tripped_nusselt, rod_nusselt};
use kangal_flow::Fluid;
use std::f64::consts::PI;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BlownShape {
    /// Along a plate whose front edge is sharp: slow and even first, then
    /// turbulent.
    Plate,
    /// Turbulent from the edge on: blunt, rough, or behind a fan.
    StirredPlate,
    /// A rod across the stream.
    Rod,
    Ball,
    /// Through a bore.
    Bore,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Blown {
    pub shape: BlownShape,
    /// m/s, far from the face; the mean one in a bore.
    pub speed: f64,
    /// mm: the plate along the stream, or the diameter.
    pub size: f64,
    /// mm from the mouth of a bore, 0: far inside.
    pub length: f64,
    /// At [`BlownShape::taken_at`].
    pub fluid: Fluid,
    /// Its viscosity at the temperature of the face, Pa·s; read for a ball.
    pub at_face: f64,
}

/// What the formula says, and its numbers.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BlownFilm {
    /// The mean one, W/(m²·K).
    pub film: f64,
    pub reynolds: f64,
    pub prandtl: f64,
}

impl BlownShape {
    /// The temperature its formula wants the fluid at: that of the stream for
    /// a ball, for all others the mean of stream and face.
    pub fn taken_at(self, stream: f64, face: f64) -> f64 {
        match self {
            BlownShape::Ball => stream,
            _ => 0.5 * (stream + face),
        }
    }
}

impl Blown {
    pub fn reynolds(&self) -> f64 {
        self.fluid.density * self.speed.abs() * 1e-3 * self.size / self.fluid.viscosity
    }

    /// Why there is no film: in words, with the numbers.
    pub fn film(&self) -> Result<BlownFilm, String> {
        let (re, pr) = (self.reynolds(), prandtl(&self.fluid));
        let (nusselt, range) = match self.shape {
            BlownShape::Plate => (
                plate_nusselt(re, pr, false).or_else(|| plate_tripped_nusselt(re, pr)),
                "1000 to 10 million, from 500 000 on for Prandtl numbers up to 60,",
            ),
            BlownShape::StirredPlate => (
                plate_nusselt(re, pr, true),
                "500 000 to 10 million, for Prandtl numbers up to 60,",
            ),
            BlownShape::Rod => (
                rod_nusselt(re, pr),
                "0.2 over the Prandtl number to 10 million",
            ),
            BlownShape::Ball => (
                ball_nusselt(re, pr, self.fluid.viscosity / self.at_face),
                "3.5 to 76 000, with a viscosity at the face from a third to twice that of the stream,",
            ),
            BlownShape::Bore => {
                let bore = 1e-3 * self.size;
                let flow = self.fluid.density * self.speed.abs() * PI / 4.0 * bore * bore;
                let (film, known) = pipe_film(&self.fluid, flow, self.size, self.length);
                let nusselt = film * bore / self.fluid.conductivity;
                (known.then_some(nusselt), "0 to 5 million")
            }
        };
        let nusselt = nusselt.filter(|n| n.is_finite() && re > 0.0);
        nusselt.map_or_else(
            || {
                Err(format!(
                    "the formula was measured for Reynolds numbers of {range} and does not know \
                     {re:.3e} (Prandtl number {pr:.2}); type a film, or compute the flow"
                ))
            },
            |n| {
                Ok(BlownFilm {
                    film: n * self.fluid.conductivity / (1e-3 * self.size),
                    reynolds: re,
                    prandtl: pr,
                })
            },
        )
    }
}

/// Pressure of the air so many metres above the sea, MPa (ISO 2533, to
/// 11 km).
pub fn pressure_above_sea(metres: f64) -> f64 {
    0.101_325 * (1.0 - 2.255_77e-5 * metres).max(0.0).powf(5.255_88)
}

/// Dry air so many metres above the sea.
pub fn air_above_sea(kelvin: f64, metres: f64) -> Fluid {
    pressed_air(kelvin, pressure_above_sea(metres))
}

/// Liquid water at 1 bar from 0 to 100 °C, after the tables of the
/// International Association for the Properties of Water and Steam; none
/// outside.
pub fn water(kelvin: f64) -> Option<Fluid> {
    /// °C, kg/m³, mPa·s, W/(m·K), J/(kg·K).
    const TABLE: [[f64; 5]; 6] = [
        [0.0, 999.8, 1.792, 0.561, 4218.0],
        [20.0, 998.2, 1.002, 0.598, 4184.0],
        [40.0, 992.2, 0.653, 0.631, 4179.0],
        [60.0, 983.2, 0.466, 0.654, 4185.0],
        [80.0, 971.8, 0.354, 0.670, 4197.0],
        [100.0, 958.4, 0.282, 0.679, 4216.0],
    ];
    let celsius = kelvin - 273.15;
    if !(0.0..=100.0).contains(&celsius) {
        return None;
    }
    let i = ((celsius / 20.0) as usize).min(4);
    let (a, b) = (TABLE[i], TABLE[i + 1]);
    let part = (celsius - a[0]) / 20.0;
    let at = |k: usize| a[k] + part * (b[k] - a[k]);
    Some(Fluid {
        density: at(1),
        // It falls by parts, not by steps.
        viscosity: 1e-3 * a[2] * (b[2] / a[2]).powf(part),
        conductivity: at(3),
        heat_capacity: at(4),
        expansion: 0.0,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn blown(shape: BlownShape, speed: f64, size: f64, fluid: Fluid) -> Blown {
        Blown {
            shape,
            speed,
            size,
            length: 0.0,
            fluid,
            at_face: fluid.viscosity,
        }
    }

    /// Air at 300 K: a plate of 0.5 m at 2 m/s, laws worked out by hand with
    /// the values of the tables, Re = 63 000 and Pr = 0.71.
    #[test]
    fn a_plate_in_a_breeze() {
        let air = air_above_sea(300.0, 0.0);
        let f = blown(BlownShape::Plate, 2.0, 500.0, air).film().unwrap();
        let nusselt = 0.664 * f.reynolds.sqrt() * f.prandtl.cbrt();
        assert!((f.film - nusselt * air.conductivity / 0.5).abs() < 1e-9);
        assert!((f.film / 7.8 - 1.0).abs() < 0.03, "{f:?}");
        // The two laws of a sharp edge meet.
        let at = |re: f64| {
            let speed = re * air.viscosity / (air.density * 0.5);
            let plate = blown(BlownShape::Plate, speed, 500.0, air);
            plate.film().unwrap().film
        };
        assert!((at(5.02e5) / at(4.98e5) - 1.0).abs() < 0.03);
    }

    /// Air at 300 K, 5 m/s, a ball of 20 mm: 47.747 with one viscosity; oil
    /// on a long plate is not known.
    #[test]
    fn a_ball_and_an_oily_plate() {
        let air = air_above_sea(300.0, 0.0);
        let ball = blown(BlownShape::Ball, 5.0, 20.0, air);
        let nusselt = |b: Blown| b.film().unwrap().film * 0.02 / air.conductivity;
        assert!((nusselt(ball) / 47.747 - 1.0).abs() < 0.02);
        let thins = Blown {
            at_face: air.viscosity / 2.0,
            ..ball
        };
        let more = (nusselt(thins) - 2.0) / (nusselt(ball) - 2.0);
        assert!((more - 2f64.powf(0.25)).abs() < 1e-9);
        assert_eq!(BlownShape::Ball.taken_at(300.0, 400.0), 300.0);
        assert_eq!(BlownShape::Rod.taken_at(300.0, 400.0), 350.0);
        let oil = Fluid {
            density: 880.0,
            viscosity: 0.01,
            conductivity: 0.13,
            heat_capacity: 2000.0,
            expansion: 0.0,
        };
        let long = blown(BlownShape::StirredPlate, 10.0, 1000.0, oil);
        assert!(long.film().unwrap_err().contains("up to 60"));
    }

    #[test]
    fn thinner_air_cools_less() {
        assert!((pressure_above_sea(0.0) - 0.101_325).abs() < 1e-12);
        // The standard air has 0.054 MPa at 5000 m.
        assert!((pressure_above_sea(5000.0) - 0.054_02).abs() < 1e-4);
        let film = |metres: f64| {
            let air = air_above_sea(300.0, metres);
            let rod = blown(BlownShape::Rod, 5.0, 20.0, air);
            rod.film().unwrap().film
        };
        assert!(film(5000.0) < 0.8 * film(0.0));
    }

    #[test]
    fn water_cools_far_better_and_ends_when_it_boils() {
        let water = water(293.15).unwrap();
        assert!((water.viscosity - 1.002e-3).abs() < 1e-9);
        let bore = |fluid| blown(BlownShape::Bore, 1.0, 20.0, fluid);
        let wet = bore(water).film().unwrap();
        assert!((3000.0..5500.0).contains(&wet.film), "{wet:?}");
        let dry = bore(air_above_sea(293.15, 0.0)).film().unwrap();
        assert!(wet.film > 100.0 * dry.film);
        assert!(super::water(380.0).is_none());
    }

    #[test]
    fn outside_its_range_a_formula_is_silent() {
        let air = air_above_sea(300.0, 0.0);
        let why = |shape, speed| blown(shape, speed, 100.0, air).film().unwrap_err();
        assert!(why(BlownShape::Ball, 40.0).contains("76 000"));
        assert!(why(BlownShape::StirredPlate, 1.0).contains("500 000"));
        assert!(blown(BlownShape::Rod, 0.0, 100.0, air).film().is_err());
    }
}
