// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the borders of a space do with the sound that meets them, as the
//! ratio `b = rho c / Z` of the medium's impedance to that of the border: 0
//! for a rigid wall, 1 where a plane wave passes without an echo. Design:
//! `docs/design/sound.md`, "Walls and mouths".

use crate::filling::{Filling, Perforated};
use crate::piston::{flanged, unflanged};
use crate::{Medium, SoundError};
use kangal_linsolve::c64;
use std::f64::consts::{PI, TAU};

/// What a face of the space is.
#[derive(Clone, Debug, PartialEq)]
pub enum Wall {
    /// Swallows this part of the energy of a wave that meets it at right
    /// angles; 0 to 1.
    Share(f64),
    /// The same over the frequency: rising frequencies with their shares.
    Shares(Vec<(f64, f64)>),
    /// Impedance over that of the medium.
    Impedance { re: f64, im: f64 },
    /// A layer of fibres or open foam on a rigid wall, after Y. Miki, J.
    /// Acoust. Soc. Japan (E) 11 (1990) 19. `resistivity`: against a steady
    /// flow, always in Pa s/m²; `thickness` in the length of the mesh.
    Porous { resistivity: f64, thickness: f64 },
    /// A thin sheet with many small holes and a hard wall behind.
    Perforated(Perforated),
    /// A layer on a rigid wall, `depth` m thick, of what the gas cannot swing
    /// freely in, such as wool by its five numbers.
    Wool { filling: Filling, depth: f64 },
    /// The end of a pipe in a large wall, or without one, with free space
    /// behind it.
    Mouth { flanged: bool },
    /// Goes on for ever: a plane wave leaves without an echo.
    Endless,
}

impl Wall {
    pub(crate) fn check(&self) -> Result<(), SoundError> {
        let bad = |what: &str| Err(SoundError::BadValue(what.into()));
        let share = |s: &f64| (0.0..=1.0).contains(s);
        match self {
            Wall::Share(s) if !share(s) => bad("the part of the sound a wall swallows"),
            Wall::Shares(all) => {
                let rising = all.windows(2).all(|w| w[0].0 < w[1].0);
                let sound = all
                    .iter()
                    .all(|(f, s)| *f > 0.0 && f.is_finite() && share(s));
                if all.is_empty() || !rising || !sound {
                    return bad("the table of the sound a wall swallows");
                }
                Ok(())
            }
            Wall::Impedance { re, im } if !(*re >= 0.0 && re.is_finite() && im.is_finite()) => {
                bad("the impedance of a wall")
            }
            Wall::Impedance { re, im } if re.hypot(*im) == 0.0 => bad("the impedance of a wall"),
            Wall::Porous {
                resistivity,
                thickness,
            } if !(*resistivity > 0.0
                && *thickness > 0.0
                && resistivity.is_finite()
                && thickness.is_finite()) =>
            {
                bad("the resistance or the thickness of a layer")
            }
            Wall::Perforated(sheet) => sheet.check(),
            Wall::Wool { filling, depth } => match *depth > 0.0 && depth.is_finite() {
                true => filling.check(),
                false => bad("the thickness of a layer"),
            },
            _ => Ok(()),
        }
    }

    /// `rho c / Z` at `frequency`, on a face of `area`.
    pub fn admittance(&self, frequency: f64, area: f64, medium: &Medium) -> c64 {
        let one = c64::new(1.0, 0.0);
        let wave = TAU * frequency / medium.speed;
        match self {
            Wall::Share(s) => of_share(*s),
            Wall::Shares(all) => of_share(between(all, frequency)),
            Wall::Impedance { re, im } => one / c64::new(*re, *im),
            Wall::Porous {
                resistivity,
                thickness,
            } => {
                let x = frequency / resistivity;
                let (z, k) = (x.powf(-0.632), x.powf(-0.618));
                let impedance = c64::new(1.0 + 0.070 * z, -0.107 * z);
                let inside = c64::new(1.0 + 0.109 * k, -0.160 * k) * (wave * thickness);
                // Z = -j Zc cot(k d), so 1/Z = j tan(k d) / Zc.
                // Nothing comes back through a layer this thick.
                let turn = if inside.im < -20.0 {
                    c64::new(0.0, -1.0)
                } else {
                    inside.tan()
                };
                c64::new(0.0, 1.0) * turn / impedance
            }
            Wall::Perforated(sheet) => sheet.admittance(frequency),
            Wall::Wool { filling, depth } => filling.before_wall(frequency, *depth),
            Wall::Mouth { flanged: wall } => {
                let ka = wave * (area / PI).sqrt();
                let z = if *wall { flanged(ka) } else { unflanged(ka) };
                one / z
            }
            Wall::Endless => one,
        }
    }

    /// Whether the law behind the wall was measured at this frequency: a
    /// porous layer between 0.01 and 1 of frequency over resistivity.
    pub fn is_known(&self, frequency: f64) -> bool {
        match self {
            Wall::Porous { resistivity, .. } => (0.01..=1.0).contains(&(frequency / resistivity)),
            Wall::Perforated(sheet) => sheet.is_known(frequency),
            Wall::Shares(all) => {
                let ends = all.first().zip(all.last());
                ends.is_some_and(|(a, b)| (a.0..=b.0).contains(&frequency))
            }
            _ => true,
        }
    }

    /// The part of a wave's energy, at right angles, that does not come back.
    pub fn swallowed(&self, frequency: f64, area: f64, medium: &Medium) -> f64 {
        let b = self.admittance(frequency, area, medium);
        let one = c64::new(1.0, 0.0);
        1.0 - ((one - b) / (one + b)).norm_sqr()
    }
}

/// The wall is harder than the medium and turns no phase: of the two real
/// impedances that swallow this share the larger one.
fn of_share(share: f64) -> c64 {
    let echo = (1.0 - share).sqrt();
    c64::new((1.0 - echo) / (1.0 + echo), 0.0)
}

/// Straight between the points of a table, even beyond its ends.
pub(crate) fn between(points: &[(f64, f64)], at: f64) -> f64 {
    let next = points.partition_point(|p| p.0 < at);
    match (next.checked_sub(1).map(|i| points[i]), points.get(next)) {
        (Some(a), Some(b)) => a.1 + (b.1 - a.1) * (at - a.0) / (b.0 - a.0),
        (Some(a), None) => a.1,
        (None, Some(b)) => b.1,
        (None, None) => 0.0,
    }
}

#[cfg(test)]
#[path = "walls_tests.rs"]
mod tests;
