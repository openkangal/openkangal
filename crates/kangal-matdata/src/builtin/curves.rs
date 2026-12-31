// SPDX-License-Identifier: AGPL-3.0-or-later
//! Stress-strain curves of the built-in library
//! (docs/design/material-data.md, "Sources").

use crate::curve::{AfterEnd, CurveAt, StrainMeasure, StrainPart, StressStrain};
use crate::unit::Unit;
use crate::value::Quality;

fn engineering(
    strain: StrainPart,
    points: &[[f64; 2]],
    quality: Quality,
    source: &str,
    note: &str,
) -> StressStrain {
    StressStrain {
        measure: StrainMeasure::Engineering,
        strain,
        unit: Unit::MPa,
        after_end: AfterEnd::Refuse,
        curves: vec![CurveAt::any(points)],
        quality,
        source: source.into(),
        note: note.into(),
    }
}

/// The curve of a hot rolled steel from its yield and tensile strength, MPa:
/// elastic, a plateau, and two straight lines up to the tensile strength.
pub(super) fn hot_rolled(yields: f64, tensile: f64, young: f64) -> StressStrain {
    let ratio = yields / tensile;
    let last = (0.6 * (1.0 - ratio)).max(0.06);
    let plateau = (0.1 * ratio - 0.055).clamp(0.015, 0.03);
    // The hardening slope reaches the tensile strength at 0.4 of the way;
    // the first line follows it to 0.25.
    let knee = plateau + 0.25 * (last - plateau);
    let at_knee = yields + 0.25 / 0.4 * (tensile - yields);
    let round = |v: f64| (v * 1e5).round() / 1e5;
    engineering(
        StrainPart::Total,
        &[
            [0.0, 0.0],
            [yields / young, yields],
            [round(plateau), yields],
            [round(knee), (at_knee * 10.0).round() / 10.0],
            [round(last), tensile],
        ],
        Quality::Estimated,
        "X. Yun, L. Gardner, J. Constructional Steel Research 133 (2017), equation 3 to 13",
        "Derived from the smallest yield and tensile strength of the grade; not measured on a specimen",
    )
}

/// From the smallest proof and tensile strength of sheet and plate, 240 and
/// 290 MPa, so that the curve and the strengths of the material agree.
pub(super) fn al_6061_t6() -> StressStrain {
    engineering(
        StrainPart::Plastic,
        &[
            [0.0, 210.0],
            [0.002, 240.0],
            [0.005, 251.5],
            [0.01, 260.6],
            [0.02, 270.1],
            [0.04, 279.9],
            [0.08, 290.0],
        ],
        Quality::Estimated,
        "Power law, equation of Ramberg and Osgood, through 240 MPa at 0.2 % and 290 MPa at 8 %; start of yielding in the proportion of NASA CR-123772 (1972), figure 7.4123",
        "Derived from the smallest strengths; typical sheet bears about 15 % more. The strain of 8 % at the highest force is assumed",
    )
}

/// The measured curve of typical sheet, which yields at 503 MPa, brought down
/// to the smallest proof strength of 460 MPa.
pub(super) fn al_7075_t6() -> StressStrain {
    let measured: [[f64; 2]; 8] = [
        [0.0, 455.0],
        [0.002, 503.0],
        [0.0028, 517.0],
        [0.0124, 547.0],
        [0.0222, 556.0],
        [0.0322, 562.0],
        [0.0521, 568.0],
        [0.072, 570.0],
    ];
    let points = measured.map(|[e, stress]| [e, (stress * 4600.0 / 503.0).round() / 10.0]);
    engineering(
        StrainPart::Plastic,
        &points,
        Quality::Estimated,
        "NASA handbook of 7075, NTRS 19720022809, table of strengths and figure 7.4125, times 460/503",
        "Shape read from the figure of typical sheet at room temperature, lowered to the smallest proof strength; the start of yielding is assumed",
    )
}
