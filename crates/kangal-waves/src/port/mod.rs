// SPDX-License-Identifier: AGPL-3.0-or-later
//! Ports: faces on which the field along them has a known shape and an
//! unknown strength. The end of a wave guide has the shapes of its modes
//! ([`guide`]), a gap between two conductors that of a voltage ([`gap`]).
//! Design: `docs/design/waves.md`, "Ports".

mod arnoldi;
mod face;
mod gap;
mod guide;

use crate::matrices::System;
use crate::model::{PortKind, WaveModel, WaveOptions};
use crate::surfaces::Surfaces;
use crate::vector::ONE;
use crate::{WaveError, Z0};
use face::PortFace;
use faer::c64;
use guide::Family;

/// The shape of the field on a port, for a strength of 1.
#[derive(Clone, Debug)]
pub(crate) struct Shape {
    /// Unknowns of the port and their values.
    pub field: Vec<(u32, c64)>,
    pub mode: PortMode,
}

/// A mode of a port. Where a port has two conductors, a strength of 1 is a
/// voltage of 1 V between them.
#[derive(Clone, Debug, PartialEq)]
pub struct PortMode {
    /// A place in [`crate::WaveModel::ports`].
    pub port: usize,
    /// From 0 on, in the order in which they start to go through.
    pub number: usize,
    /// What a wave in it goes by, `exp(-j β z)`, 1/mm: at the wave number it
    /// was asked for. `None` of a gap.
    pub propagation: Option<c64>,
    /// The wave number in empty space from which on it goes through; 0 for a
    /// line. `None` where the port is filled with several materials, or of a
    /// gap.
    pub cut_off: Option<f64>,
    /// The current for a strength of 1, A or, with two conductors, A/V.
    pub admittance: c64,
    /// The one scattering parameters refer to.
    pub refer: c64,
    /// Is there a voltage between two conductors?
    pub is_line: bool,
}

impl PortMode {
    /// Does a wave in it carry power?
    pub fn goes_through(&self) -> bool {
        self.refer.re > 1e-6 * self.refer.norm()
    }

    /// The resistance of a line, ohm: its power against its voltage.
    pub fn impedance(&self) -> Option<c64> {
        (self.is_line && self.propagation.is_some()).then(|| ONE / self.admittance)
    }
}

/// How the shapes of a port follow the frequency.
enum Known {
    /// Not at all; the guide's modes with their families.
    Fixed(Vec<(Shape, Option<Family>)>),
    /// They are found anew.
    Each { modes: usize },
}

pub(crate) struct PreparedPort {
    face: PortFace,
    kind: PortKind,
    known: Known,
}

/// Below this part of a propagation its imaginary part is rounding, not a wave
/// that grows or dies out.
const ROUNDING: f64 = 1e-8;

/// `√` of the square of a propagation: the wave that goes out or dies out.
pub(crate) fn going(square: c64) -> c64 {
    let r = square.sqrt();
    let back = match r.im.abs() <= ROUNDING * r.norm() {
        true => r.re < 0.0,
        false => r.im > 0.0,
    };
    if back {
        -r
    } else {
        r
    }
}

impl PreparedPort {
    pub fn all(
        model: &WaveModel,
        surfaces: &Surfaces,
        system: &System,
        options: &WaveOptions,
    ) -> Result<Vec<PreparedPort>, WaveError> {
        let one = |i: usize| PreparedPort::new(model, surfaces, system, options, i);
        (0..model.ports.len()).map(one).collect()
    }

    fn new(
        model: &WaveModel,
        surfaces: &Surfaces,
        system: &System,
        options: &WaveOptions,
        i: usize,
    ) -> Result<PreparedPort, WaveError> {
        let port = &model.ports[i];
        let refused = |why: &str| WaveError::Port(port.name.clone(), why.to_owned());
        let face = PortFace::new(model, surfaces, system, i)?;
        if face.fields.is_empty() {
            return Err(refused("metal covers it"));
        }
        let known = match port.kind {
            PortKind::Gap { resistance } => {
                let shape = gap::shape(&face, i, resistance).map_err(|why| refused(&why))?;
                Known::Fixed(vec![(shape, None)])
            }
            PortKind::Guide { modes, .. } => {
                if !face.is_at_the_end {
                    return Err(refused(
                        "a wave guide ends at the outside of the bodies; between bodies use a gap",
                    ));
                }
                if face.triangles.iter().any(|t| !t.medium.is_even()) {
                    return Err(refused(
                        "a material with other values along other directions reaches it: let that \
                         end before the port",
                    ));
                }
                if face.meets_a_sheet(surfaces) {
                    return Err(refused(
                        "a thin sheet reaches it: let the sheet end before the port",
                    ));
                }
                match face.filling {
                    Some(_) => {
                        let found = guide::fixed(&face, i, modes, options)?;
                        if found.is_empty() {
                            return Err(refused("no wave goes through it"));
                        }
                        Known::Fixed(found)
                    }
                    None => Known::Each { modes },
                }
            }
        };
        Ok(PreparedPort {
            face,
            kind: port.kind,
            known,
        })
    }

    /// How many shapes it has at every wave number.
    pub fn modes(&self) -> usize {
        match &self.known {
            Known::Fixed(all) => all.len(),
            Known::Each { modes } => *modes,
        }
    }

    /// Its shapes at a wave number, by their numbers; one that is missing is
    /// `None`.
    pub fn shapes(&self, k: f64, options: &WaveOptions) -> Result<Vec<Option<Shape>>, WaveError> {
        let mut out: Vec<Option<Shape>> = match &self.known {
            Known::Fixed(all) => {
                let at = |(s, family): &(Shape, Option<Family>)| {
                    let mut s = s.clone();
                    if let (Some(f), Some(m)) = (family, &self.face.filling) {
                        f.set(&mut s.mode, m, k);
                    }
                    Some(s)
                };
                all.iter().map(at).collect()
            }
            Known::Each { modes } => {
                let found = guide::modes(&self.face, self.face.port, *modes, k, options)?;
                let mut all: Vec<Option<Shape>> = found.into_iter().map(Some).collect();
                all.resize(*modes, None);
                all
            }
        };
        if let PortKind::Guide { refer, .. } = self.kind {
            for s in out.iter_mut().flatten() {
                s.mode.refer = match refer {
                    Some(r) if s.mode.is_line => ONE / r,
                    _ => s.mode.admittance,
                };
            }
        }
        Ok(out)
    }
}

/// `β / (k Z0)`: what the current of a mode is over the integral of its shape.
pub(crate) fn over_impedance(beta: c64, k: f64) -> c64 {
    beta / (k * Z0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::vector::J;

    #[test]
    fn a_wave_dies_out_on_its_way() {
        // exp(-jβz) falls when β has a negative imaginary part.
        assert_eq!(going(ONE * 4.0), ONE * 2.0);
        assert!((going(ONE * -4.0) + J * 2.0).norm() < 1e-15);
        assert!(going(c64::new(4.0, -0.1)).im < 0.0);
        assert!(going(c64::new(4.0, -0.1)).re > 0.0);
        // Rounding does not turn a wave round.
        assert!(going(c64::new(4.0, 1e-15)).re > 0.0);
    }
}
