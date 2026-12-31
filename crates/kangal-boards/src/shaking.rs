// SPDX-License-Identifier: AGPL-3.0-or-later
//! How long the leads and the solder of parts bear a shaking board
//! (docs/design/boards.md, "Vibration"): Steinberg's rule for the bow of a
//! board under a part, taken from how much the board really bends there.

use crate::board::{Outline, Rect};
use crate::error::{bad, BoardError};
use crate::plate::Swings;
use kangal_response::{
    harmonic, random, Curve, Damping, Drive, Excitation, Form, Frame, Interpolation, Modes,
    Quantity,
};
use std::f64::consts::PI;

/// How a part is joined to the board: Steinberg's factor `C`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Style {
    /// Leads at its ends or fine ones with its corners glued.
    Axial,
    /// Two rows or a field of pins.
    Pins,
    /// Leads bent below or beside a stiff body.
    Bent,
    Balls,
    /// Soldered at its edges, without leads.
    Leadless,
}

impl Style {
    pub const ALL: [Style; 5] = [
        Style::Axial,
        Style::Pins,
        Style::Bent,
        Style::Balls,
        Style::Leadless,
    ];

    pub fn factor(self) -> f64 {
        match self {
            Style::Axial => 0.75,
            Style::Pins => 1.0,
            Style::Bent => 1.26,
            Style::Balls => 1.75,
            Style::Leadless => 2.25,
        }
    }
}

const INCH: f64 = 25.4;
/// A g, mm/s².
pub(crate) const G: f64 = 9806.65;
/// Cycles at the limit, and by how much the life falls when the bow grows.
const AT_LIMIT: f64 = 1_122_018.454_301_963;
const STEEP: f64 = 6.4;
/// `Γ(1 + STEEP / 2)`.
const PEAKS: f64 = 7.756_689_535_793_18;
/// From here on a bow is no matter of many cycles any more.
pub const TOO_FAR: f64 = 3.85;

/// The bow of a board of width `along` (its edge beside the part, mm) that a
/// part of length `length` bears in the middle of it, mm.
pub fn limit(style: Style, along: f64, thickness: f64, length: f64) -> f64 {
    let [b, h, l] = [along, thickness, length].map(|v| v / INCH);
    0.00022 * INCH * b / (style.factor() * h * l.sqrt())
}

/// Cycles until failure at a bow of `share` of the limit.
pub fn cycles(share: f64) -> f64 {
    AT_LIMIT * share.powf(-STEEP)
}

/// How the frame of the board moves.
#[derive(Clone, Debug, PartialEq)]
pub enum Shake {
    /// The density of the acceleration over the frequency: Hz and g²/Hz.
    Random(Vec<[f64; 2]>),
    /// So many g at any frequency of a range, Hz.
    Sine { size: f64, range: [f64; 2] },
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shaken {
    /// The bow that counts, mm: three times the root mean square, or the
    /// amplitude of a sine.
    pub bow: f64,
    pub limit: f64,
    /// Hz: how often it bends, or the worst frequency of a sine.
    pub frequency: f64,
    /// Until failure, s; infinite when it does not bend.
    pub life: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Answer {
    pub parts: Vec<Shaken>,
    /// The height the board swings to in the middle of each cell of the grid,
    /// mm: three times the root mean square, or the largest amplitude.
    pub heights: Vec<f64>,
}

/// The edge of the board beside a part, mm: the longer way of the two that is
/// nearer to the axis of the part.
fn beside(bounds: [[f64; 2]; 2], part: &Rect) -> f64 {
    let (sin, cos) = part.turned.sin_cos();
    let along = usize::from(sin.abs() > cos.abs());
    bounds[1][along] - bounds[0][along]
}

/// A part as a rectangle whose first side is the longer one.
fn lengthwise(r: &Rect) -> Rect {
    if r.size[0] >= r.size[1] {
        return *r;
    }
    Rect {
        middle: r.middle,
        size: [r.size[1], r.size[0]],
        turned: r.turned + PI / 2.0,
    }
}

/// How the motions of a board bow it under its parts.
pub(crate) struct Bows {
    /// The bow each part bears twenty million times, mm.
    pub limits: Vec<f64>,
    /// Per motion the bow under each part.
    pub of_modes: Vec<Vec<f64>>,
}

pub(crate) fn bows(
    swings: &Swings,
    outline: &Outline,
    thickness: f64,
    parts: &[(Rect, Style)],
    damping: f64,
) -> Result<Bows, BoardError> {
    if !(damping > 0.0 && damping < 1.0) {
        return Err(bad("the damping of the board"));
    }
    let above = |v: f64| v > 0.0 && v.is_finite();
    if !(above(thickness) && parts.iter().all(|(r, _)| r.size.iter().all(|s| above(*s)))) {
        return Err(bad("the thickness of the board or the size of a part"));
    }
    let bounds = outline.bounds();
    // The bow of a half wave over the board that bends as much.
    let mut limits = Vec::new();
    let mut scales = Vec::new();
    for (place, style) in parts {
        let own = lengthwise(place);
        let along = beside(bounds, &own);
        limits.push(limit(*style, along, thickness, own.size[0]));
        scales.push(((along / PI).powi(2), own));
    }
    let bow =
        |k: usize| -> Vec<f64> { scales.iter().map(|(s, r)| s * swings.bend(k, r)).collect() };
    Ok(Bows {
        limits,
        of_modes: (0..swings.frequencies.len()).map(bow).collect(),
    })
}

/// What `parts` bear when `shake` moves the frame of a board that swings by
/// `swings` with the part `damping` of the critical damping.
pub fn shaken(
    swings: &Swings,
    outline: &Outline,
    thickness: f64,
    parts: &[(Rect, Style)],
    shake: &Shake,
    damping: f64,
    stopped: &dyn Fn() -> bool,
) -> Result<Answer, BoardError> {
    let Bows {
        limits,
        of_modes: bows,
    } = bows(swings, outline, thickness, parts, damping)?;
    let count = swings.frequencies.len();
    let heights: Vec<Vec<f64>> = (0..count).map(|k| swings.heights(k)).collect();
    let modes = Modes::new(&swings.frequencies, &Damping::of_ratio(damping))?;
    let excited = |curve: Curve| Excitation {
        forces: swings.forces.clone(),
        drive: Drive::Base(Quantity::Acceleration),
        curve,
        phase: 0.0,
    };
    // Of the motions that are left out and of the frame itself.
    let with_none = |p: &[Vec<f64>]| -> Vec<Vec<f64>> {
        p.iter().cloned().chain([Vec::new(), Vec::new()]).collect()
    };
    let (bows, heights) = (with_none(&bows), with_none(&heights));
    let [bows, heights] =
        [&bows, &heights].map(|p| p.iter().map(Vec::as_slice).collect::<Vec<_>>());
    let part = |(limit, (bow, frequency)): (&f64, (f64, f64)), life: f64| Shaken {
        bow,
        limit: *limit,
        frequency,
        life: life / frequency,
    };
    match shake {
        Shake::Random(density) => {
            let squares = density.iter().map(|[f, d]| [*f, d * G * G]).collect();
            let curve = Curve::new(squares, Interpolation::Log)?;
            let r = random(&modes, &[excited(curve)], stopped)?;
            let (own, seen) = (Quantity::Displacement, Frame::Relative);
            let rms = r.rms(&bows, Form::Single, own, seen)?;
            let often = r.crossings(&bows, Form::Single, own, seen)?;
            // Peaks of a narrow band: the mean damage of a cycle.
            let life = |s: f64, limit: f64| cycles(2f64.sqrt() * s / limit) / PEAKS;
            Ok(Answer {
                parts: (limits.iter().zip(rms.iter().zip(&often)))
                    .map(|(l, (s, f))| part((l, (3.0 * s, *f)), life(*s, *l)))
                    .collect(),
                heights: (r.rms(&heights, Form::Single, own, seen)?.iter())
                    .map(|s| 3.0 * s)
                    .collect(),
            })
        }
        Shake::Sine { size, range } => {
            let [low, high] = *range;
            if !(low > 0.0 && high >= low && high.is_finite() && *size > 0.0 && size.is_finite()) {
                return Err(bad("the range of the sine"));
            }
            // The largest answer is at an end or where a motion swings.
            let mut at = vec![low, high];
            let own = swings.frequencies.iter().copied();
            at.extend(own.filter(|f| (low..=high).contains(f)));
            let h = harmonic(&modes, &[excited(Curve::constant(size * G))], &at, stopped)?;
            let largest = |patterns: &[&[f64]], n: usize| -> Result<(f64, f64), BoardError> {
                let one: Vec<f64> = patterns
                    .iter()
                    .map(|p| p.get(n).copied().unwrap_or(0.0))
                    .collect();
                let all = h.curve(&one, Quantity::Displacement, Frame::Relative)?;
                let sizes = all.iter().map(|c| c.amplitude()).zip(at.iter().copied());
                Ok(sizes.fold((0.0, low), |a, b| if b.0 > a.0 { b } else { a }))
            };
            let mut found = Vec::new();
            for (n, l) in limits.iter().enumerate() {
                let worst = largest(&bows, n)?;
                found.push(part((l, worst), cycles(worst.0 / l)));
            }
            let cells = heights.first().map_or(0, |h| h.len());
            Ok(Answer {
                parts: found,
                heights: (0..cells)
                    .map(|n| Ok(largest(&heights, n)?.0))
                    .collect::<Result<_, BoardError>>()?,
            })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 4 inches of board of 0.062 inches with a ball grid of 1 inch:
    /// 0.00022 · 4 / (1.75 · 0.062) = 0.00811 inches.
    #[test]
    fn the_limit_in_inches() {
        let z = limit(Style::Balls, 4.0 * INCH, 0.062 * INCH, INCH);
        assert!((z / INCH - 0.008_11).abs() < 1e-5, "{z}");
        assert!((AT_LIMIT.log10() - 6.05).abs() < 1e-9);
    }

    /// Three times the root mean square at the limit lasts about 20 million
    /// reversals: both forms of the rule say the same.
    #[test]
    fn both_forms_of_the_rule_agree() {
        let share = 2f64.sqrt() / 3.0;
        let n = cycles(share) / PEAKS;
        assert!((1.6e7..2.4e7).contains(&n), "{n}");
        // The end of the straight line: 200 cycles.
        assert!((cycles(TOO_FAR) / 200.0 - 1.0).abs() < 0.05);
    }
}
