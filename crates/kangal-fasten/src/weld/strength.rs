// SPDX-License-Identifier: AGPL-3.0-or-later
//! The utilisation of a seam by formula.
//!
//! Factors and limits were compared with the text of EN 1993-1-8:2005 (table
//! 2.1, 4.1, 4.5.1 to 4.5.3, table 4.1, 4.7) and EN 1993-1-12:2007 (2.8). The
//! edition of 2024 has other correlation factors for S420 and S460; they are
//! not here.

use super::seam::{Forces, Frame, Seam, SeamKind, Throat};
use crate::error::{positive, FastenError};
use crate::verdict::Verdict;

/// What a seam is held against.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum SeamRule {
    /// EN 1993-1-8, 4.5.3.2: the stresses in the plane of the throat.
    Directional {
        /// Tensile strength of the weaker of the joined parts, MPa.
        tensile: f64,
        /// `beta_w`: see [`SeamRule::correlation`].
        correlation: f64,
        /// `gamma_M2`: 1.25 is recommended, a country may set its own.
        safety: f64,
    },
    /// EN 1993-1-8, 4.5.3.3: the size of the force for each mm, whatever its
    /// direction.
    Simple {
        tensile: f64,
        correlation: f64,
        safety: f64,
    },
    /// The equivalent stress in the throat against an allowed one, as in
    /// machine design.
    Allowed { stress: f64 },
}

impl SeamRule {
    /// `beta_w` for a structural steel of this yield strength in MPa: EN
    /// 1993-1-8, table 4.1, by the grades S235, S275, S355, S420 and S460.
    /// The lower strengths of thick plates fall to their own grade. A steel
    /// between two grades takes the factor of the stronger one, which allows
    /// less. Above S460 up to S700 it is 1 too (EN 1993-1-12, 2.8);
    /// [`SeamRule::outside`] says what else holds there.
    pub fn correlation(yielding: f64) -> f64 {
        match yielding {
            y if y <= 235.0 => 0.8,
            y if y <= 275.0 => 0.85,
            y if y <= 355.0 => 0.9,
            _ => 1.0,
        }
    }

    /// The rule for a seam between parts of a structural steel.
    pub fn of_steel(tensile: f64, yielding: f64) -> SeamRule {
        SeamRule::Directional {
            tensile,
            correlation: Self::correlation(yielding),
            safety: 1.25,
        }
    }

    /// The rule for a seam in a steel the table does not list. For stainless
    /// steel `beta_w` is 1, whatever its strength (EN 1993-1-4, 6.3, as the
    /// Design Manual for Structural Stainless Steel prints it, 6.4.2); of
    /// all factors of the table it allows least, so it stands for steels
    /// nobody named too.
    pub fn of_other_steel(tensile: f64) -> SeamRule {
        SeamRule::Directional {
            tensile,
            correlation: 1.0,
            safety: 1.25,
        }
    }

    /// What to say of a steel of this yield strength (MPa) that the table of
    /// `beta_w` does not list.
    pub fn outside(yielding: f64) -> Option<&'static str> {
        match yielding {
            y if y > 700.0 => Some(
                "The rules for seams end at steels with a yield strength of 700 MPa: above it the result is only an estimate",
            ),
            y if y > 460.0 => Some(
                "Above S460 the filler metal may be weaker than the plates. Here it is taken to be as strong; with a weaker one the seam carries less, in proportion to its tensile strength (EN 1993-1-12)",
            ),
            _ => None,
        }
    }

    fn judge(&self, throat: &Throat) -> Result<Vec<Verdict>, FastenError> {
        let strength = |tensile: f64, safety: f64| {
            let tensile = positive(tensile, "the tensile strength at a seam")?;
            Ok::<f64, FastenError>(tensile / positive(safety, "the safety factor of a seam")?)
        };
        match *self {
            SeamRule::Directional {
                tensile,
                correlation,
                safety,
            } => {
                let allowed = strength(tensile, safety)?;
                let by = positive(correlation, "the correlation factor of a seam")?;
                Ok(vec![
                    Verdict::new(
                        "Equivalent stress in the throat",
                        throat.equivalent(),
                        allowed / by,
                    ),
                    Verdict::new(
                        "Stress across the throat",
                        throat.largest_normal(),
                        0.9 * allowed,
                    ),
                ])
            }
            SeamRule::Simple {
                tensile,
                correlation,
                safety,
            } => {
                let by = positive(correlation, "the correlation factor of a seam")?;
                let allowed = strength(tensile, safety)? / (3f64.sqrt() * by);
                let whole = [throat.largest_normal(), throat.across, throat.along];
                let size = whole.iter().map(|s| s * s).sum::<f64>().sqrt();
                Ok(vec![Verdict::new("Shear in the throat", size, allowed)])
            }
            SeamRule::Allowed { stress } => Ok(vec![Verdict::new(
                "Equivalent stress in the throat",
                throat.equivalent(),
                positive(stress, "the allowed stress of a seam")?,
            )]),
        }
    }
}

/// A seam at its worst place.
#[derive(Clone, Debug, PartialEq)]
pub struct SeamVerdict {
    /// The stress at each place, and how much of the allowed it uses.
    pub throats: Vec<Throat>,
    pub utilisation: Vec<f64>,
    /// The place that uses most, and its demands.
    pub place: usize,
    pub demands: Vec<Verdict>,
    /// What the rules want to be looked at besides, in words.
    pub notes: Vec<String>,
}

/// The least throat of a fillet, mm: EN 1993-1-8, 4.5.2(2).
const LEAST_THROAT: f64 = 3.0;
/// A fillet that carries is at least so long, mm, and so many throats: EN
/// 1993-1-8, 4.5.1(2).
const LEAST_LENGTH: f64 = 30.0;
const LEAST_THROATS: f64 = 6.0;
/// The rules are for plates from this thickness on, mm: EN 1993-1-8, 4.1(1).
const LEAST_PLATE: f64 = 4.0;

/// Judges a seam with the forces `at` its places; `length` is what of it
/// carries, mm: where it has its full throat, or the whole length less two
/// throats.
///
/// A butt weld is judged as one that is not welded through (4.7.2). One that
/// is carries as much as the weaker plate, whose own stress says enough.
pub fn judge_seam(
    seam: &Seam,
    length: f64,
    at: &[(Frame, Forces)],
    rule: &SeamRule,
) -> Result<SeamVerdict, FastenError> {
    crate::error::check(!at.is_empty(), "a seam with at least one place")?;
    let mut throats = Vec::with_capacity(at.len());
    let mut utilisation = Vec::with_capacity(at.len());
    let mut most: Option<(usize, Vec<Verdict>)> = None;
    for (i, (frame, forces)) in at.iter().enumerate() {
        let throat = seam.stress(frame, forces)?;
        let demands = rule.judge(&throat)?;
        let used = demands
            .iter()
            .map(Verdict::utilisation)
            .fold(0.0, kangal_field::larger);
        crate::error::check(!used.is_nan(), "a stress in a seam that is no number")?;
        if most.as_ref().is_none_or(|(n, _)| used > utilisation[*n]) {
            most = Some((i, demands));
        }
        throats.push(throat);
        utilisation.push(used);
    }
    let (place, demands) = most.expect("at least one place");
    Ok(SeamVerdict {
        throats,
        utilisation,
        place,
        demands,
        notes: notes(seam, length),
    })
}

fn notes(seam: &Seam, length: f64) -> Vec<String> {
    let mut out = Vec::new();
    if seam.kind == SeamKind::Fillet {
        if seam.throat < LEAST_THROAT {
            out.push(format!(
                "The throat of {:.1} mm is below {LEAST_THROAT} mm, the least one of a fillet that carries",
                seam.throat
            ));
        }
        let least = (LEAST_THROATS * seam.throat).max(LEAST_LENGTH);
        if length < least {
            out.push(format!(
                "The seam is {length:.0} mm long; one shorter than {least:.0} mm does not count as carrying"
            ));
        }
    } else if seam.throat < LEAST_PLATE {
        out.push(format!(
            "The weld is {:.1} mm thick; the rules for seams are for plates from {LEAST_PLATE} mm on",
            seam.throat
        ));
    }
    out
}
