// SPDX-License-Identifier: AGPL-3.0-or-later
//! The rim of a stamp or a mark that follows a line of lines and arcs.

use super::pressed::Rim;
use super::SheetError;
use crate::profile::Seg;
use crate::tol::LINEAR;
use glam::DVec2;

const fn refused(why: &'static str) -> SheetError {
    SheetError::Refused(why)
}

/// The rim of a bead: `half` to both sides of the line, round at its ends.
pub(super) fn bead_rim(points: &[DVec2], segs: &[Seg], half: f64) -> Result<Rim, SheetError> {
    let count = segs.len();
    if count == 0 || points.len() != count + 1 {
        return Err(refused(
            "the line of a bead is open and in one piece; draw a closed one as an outline",
        ));
    }
    let line = Rim {
        points: points.to_vec(),
        segs: segs.to_vec(),
        closed: false,
    };
    // Along the right side forth, round the end, along the left side back.
    let left = line.directions()?;
    let side = |sign: f64| -> Vec<DVec2> {
        let moved = points.iter().zip(&left);
        moved.map(|(p, n)| *p + *n * (sign * half)).collect()
    };
    let piece = |s: &Seg, sign: f64, forth: bool| match s {
        Seg::Arc {
            center,
            radius,
            ccw,
        } => {
            // To the left of a line that turns left is nearer to the centre.
            let radius = match *ccw == (sign > 0.0) {
                true => radius - half,
                false => radius + half,
            };
            (radius > LINEAR).then_some(Seg::Arc {
                center: *center,
                radius,
                ccw: *ccw == forth,
            })
        }
        _ => Some(Seg::Line),
    };
    let tight = refused("the line of the bead turns more tightly than half its width");
    let cap = |center: DVec2| Seg::Arc {
        center,
        radius: half,
        ccw: true,
    };
    let mut rim = Rim {
        points: side(-1.0),
        segs: Vec::with_capacity(2 * count + 2),
        closed: true,
    };
    for s in segs {
        let own = piece(s, -1.0, true);
        rim.segs.push(own.ok_or_else(|| tight.clone())?);
    }
    rim.segs.push(cap(points[count]));
    rim.points.extend(side(1.0).into_iter().rev());
    for s in segs.iter().rev() {
        let own = piece(s, 1.0, false);
        rim.segs.push(own.ok_or_else(|| tight.clone())?);
    }
    rim.segs.push(cap(points[0]));
    Ok(rim)
}

/// The middle of a line of lines and arcs.
pub(super) fn middle_of(points: &[DVec2], segs: &[Seg]) -> DVec2 {
    let middle = segs.len() / 2;
    let Some(seg) = segs.get(middle) else {
        return points[0];
    };
    let [a, b] = [points[middle], points[middle + 1]];
    let run = seg.samples(a, b);
    match seg {
        Seg::Line => (a + b) / 2.0,
        _ => run[run.len() / 2],
    }
}
