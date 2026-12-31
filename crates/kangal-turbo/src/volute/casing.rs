// SPDX-License-Identifier: AGPL-3.0-or-later
//! The housing of a volute: a larger volute and a larger outlet around the
//! fluid, joined, and the fluid taken out (docs/design/volute.md, section 4).

use super::section::{Flank, Form, Frame};
use super::{face, scroll::Scroll, spout::Spout, Shaped, VoluteSpec};
use crate::wheel::WheelError;
use kangal_kernel::boolean::{self, BooleanError, BooleanResult, Operand};
use std::collections::BTreeSet;
use std::f64::consts::TAU;

pub(super) fn housing(spec: &VoluteSpec, wall: f64) -> Result<Shaped, WheelError> {
    if !(wall.is_finite() && wall > 1e-3 && wall < spec.inlet) {
        return Err(WheelError::BadValue("wall"));
    }
    // The fluid ends outside the metal, so that no two faces meet in one
    // plane where the housing is open.
    let fluid = spec.fluid((0.5 * wall).min(0.1 * spec.inlet), wall)?;
    let inner = spec.frame();
    let last = spec.size_at(&inner, TAU)?;
    let outer = around(&inner, wall);
    if outer.base <= 0.5 * spec.inlet + 0.05 * wall {
        return Err(WheelError::BadValue("wall"));
    }
    let (first, half) = (inner.smallest(), outer.half());
    let size = |inside: f64| match inner.form {
        // Through the ends of the outer slit, about the same centre.
        Form::Round => {
            let out = inner.section(inside).eye().x - outer.base;
            out.hypot(half)
        }
        Form::Trapezium { .. } => inside + wall,
        // At the tongue the circle has to end beyond the moved front wall;
        // what it is larger for that goes away along the turn.
        Form::OneSided => {
            let more = (2.1 * half - first - wall).max(0.0);
            inside + wall + more * (last - inside) / (last - first)
        }
    };
    let place = spec.place();
    let scroll = Scroll {
        frame: &outer,
        place,
        inner: 0.5 * spec.inlet,
        size: &|angle| Ok(size(spec.size_at(&inner, angle)?)),
    }
    .solid(None)?;
    let scroll = numbered(scroll, face::OUTER);
    let inside = spec.spout(&inner, 0.0)?;
    let pipe = Spout {
        radius: inside.radius + wall,
        ..inside
    }
    .solid(&outer.section(size(last)), place)?;
    let pipe = numbered(pipe, 2 * face::OUTER);
    let body = joined(boolean::unite(&scroll.solid, &pipe.solid), [&scroll, &pipe])?;
    // The inside has the numbers of the fluid, the outside its own.
    joined(
        boolean::subtract(&body.solid, &fluid.solid),
        [&body, &fluid],
    )
}

/// The body with `by` added to the numbers of its faces.
fn numbered(mut body: Shaped, by: u32) -> Shaped {
    body.faces.iter_mut().for_each(|f| *f += by);
    body
}

/// The slit of the outside.
fn around(inner: &Frame, wall: f64) -> Frame {
    let [back, front] = inner.walls;
    let base = match inner.flanks()[1] {
        Flank::None | Flank::Upright => inner.base - wall,
        // The flanks moved out by the wall meet the moved walls there.
        Flank::Slope(slope) => inner.base - wall * (0.5 * slope.atan()).tan(),
    };
    Frame {
        base,
        walls: [back - wall, front + wall],
        form: inner.form,
    }
}

/// The result of a boolean with the numbers of the faces of both bodies.
fn joined(
    made: Result<BooleanResult, BooleanError>,
    [a, b]: [&Shaped; 2],
) -> Result<Shaped, WheelError> {
    let made = made.map_err(|e| WheelError::Joining(e.to_string()))?;
    let BooleanResult::Solid { solid, history } = made else {
        return Err(WheelError::Joining("nothing is left".into()));
    };
    let mut taken = BTreeSet::new();
    let faces = history
        .faces
        .iter()
        .map(|f| {
            let mut n = match f.source.operand {
                Operand::A => a.faces[f.source.face],
                Operand::B => b.faces[f.source.face],
            };
            while !taken.insert(n) {
                n += face::PIECE;
            }
            n
        })
        .collect();
    Ok(Shaped { solid, faces })
}
