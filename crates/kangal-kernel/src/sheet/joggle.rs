// SPDX-License-Identifier: AGPL-3.0-or-later
//! A joggle (docs/design/sheetmetal-walls.md): two bends side by side that turn
//! the sheet by the same angle and back, so that it goes on parallel to itself
//! a step higher. The height is measured from a face of the sheet to the same
//! face behind the step.
//!
//! With `s = R1 + R2 + T` a turn `a` lifts the sheet by `s (1 - cos a)` in the
//! two bends and by `L sin a` on the straight piece between them.

use super::split::bend_records;
use super::*;

/// The straight piece between the bends of a joggle `height` high that turns by
/// `angle`; `sum` is `R1 + R2 + T`. Below 0 the angle is too steep for the
/// height ([`steepest_joggle`]).
pub fn joggle_straight(height: f64, angle: f64, sum: f64) -> f64 {
    (height - sum * (1.0 - angle.cos())) / angle.sin()
}

/// The steepest angle a joggle can have: nothing straight is left between its
/// bends. At most 90 degrees.
pub fn steepest_joggle(height: f64, sum: f64) -> f64 {
    (1.0 - height / sum).max(0.0).acos()
}

/// How far a joggle reaches along the sheet, from the start of its first bend
/// to the end of its second one.
pub fn joggle_run(angle: f64, straight: f64, sum: f64) -> f64 {
    sum * angle.sin() + straight * angle.cos()
}

/// A joggle on the line `spec.line`: the first bend as `spec` says, the second
/// one after it, back by the same angle and with the same radius. The flat
/// sheet keeps its outline.
pub fn joggle_from_flat(
    part: &SheetPart,
    spec: &BendLineSpec,
    height: f64,
) -> Result<WallOnEdge, SheetError> {
    let t = part.params.thickness;
    let radius = spec.radius.unwrap_or(part.params.bend_radius);
    let sum = 2.0 * radius + t;
    if !(height.is_finite() && height > LINEAR) {
        return Err(SheetError::BadValue(
            "the height of a joggle must be greater than 0",
        ));
    }
    if !(spec.angle > ANGULAR && spec.angle <= PI / 2.0 + ANGULAR) {
        return Err(SheetError::BadValue(
            "a joggle turns the sheet by at most 90 degrees",
        ));
    }
    let straight = joggle_straight(height, spec.angle, sum);
    if straight <= LINEAR {
        return Err(SheetError::Refused(
            "the joggle is too steep for its height: nothing straight is left between its two bends",
        ));
    }
    let (mid, first) = bend_records(part, spec)?;
    // The second line, in the coordinates of the wall behind the first bend.
    let half = first.allowance() / 2.0;
    let x = straight + half;
    let second = BendLineSpec {
        wall: first.child,
        line: [DVec2::new(x, 0.0), DVec2::new(x, first.length())],
        side: match spec.side {
            BendSide::Positive => BendSide::Negative,
            BendSide::Negative => BendSide::Positive,
        },
        flip_fixed: false,
        place: BendLinePlace::Middle,
        ..*spec
    };
    let (part, bend) = bend_records(&mid, &second)?;
    let solid = part.solid()?;
    Ok(WallOnEdge { part, solid, bend })
}
