// SPDX-License-Identifier: AGPL-3.0-or-later
//! How near the wall is to yielding through beside the crack: the reference
//! stress over the yield strength (docs/design/cracks.md, "Collapse").
//!
//! Plates with a crack through them, at a face and inside: BS 7910:2005,
//! annex P, as printed in annex A of the open paper PVP2011-57255
//! (equations A.1, A.2 and A.4). A quarter ellipse is taken as half of the
//! mirrored half ellipse; at a hole the bore counts as cracked too.

use crate::crack::{Crack, Shape, Wall};
use crate::stress::{Split, Stress};

/// MPa; the wall yields through when it reaches the yield strength.
pub fn reference_stress(crack: &Crack, wall: &Wall, stress: &Stress) -> f64 {
    let s = stress.on_wall(wall);
    let (pull, bend) = (s.membrane, s.bending.abs());
    let whole = Split {
        membrane: pull,
        bending: bend,
    };
    if pull <= 0.0 && bend == 0.0 {
        return pull.abs();
    }
    match crack.shape {
        Shape::Through | Shape::Edge | Shape::HoleThrough => through(crack, wall, whole),
        Shape::Embedded | Shape::HoleSurface => inside(crack, wall, whole),
        Shape::Surface | Shape::Corner | Shape::HoleCorner => at_face(crack, wall, whole),
    }
}

/// What a crack at a hole has lost beside its own length, on each side.
fn bore(crack: &Crack, wall: &Wall) -> f64 {
    if crack.shape.is_at_hole() {
        wall.hole
    } else {
        0.0
    }
}

/// The part of the width a straight cut of the length of the crack takes.
fn share_of_width(crack: &Crack, wall: &Wall) -> f64 {
    let gone = match crack.shape {
        Shape::Edge | Shape::Corner => crack.length,
        s if s.is_at_hole() => {
            let count = if crack.both_sides { 2.0 } else { 1.0 };
            2.0 * wall.hole + count * crack.length
        }
        _ => 2.0 * crack.length,
    };
    (gone / wall.width).min(1.0 - 1e-9)
}

fn through(crack: &Crack, wall: &Wall, s: Split) -> f64 {
    let left = 1.0 - share_of_width(crack, wall);
    let (pull, bend) = (s.membrane, s.bending);
    (bend + (bend * bend + 9.0 * pull * pull).sqrt()) / (3.0 * left)
}

/// `alpha''`: the part of the wall beside the crack that is taken as gone,
/// for a crack `across` deep in all. It carries some of the load past the
/// crack over one thickness on each side, as far as the plate reaches.
fn gone(crack: &Crack, wall: &Wall, across: f64) -> f64 {
    let t = wall.thickness;
    let length = crack.length + bore(crack, wall);
    let deep = across / t;
    let half = match crack.shape {
        Shape::Corner => wall.width,
        _ => wall.width / 2.0,
    };
    let share = if half >= length + t {
        deep / (1.0 + t / length)
    } else {
        deep * length / half
    };
    share.min(1.0 - 1e-9)
}

/// The bore through the rest of the wall raises the stress beside it.
fn beside_bore(crack: &Crack, wall: &Wall, s: Split) -> Split {
    s.times(1.0 / (1.0 - 2.0 * bore(crack, wall) / wall.width))
}

fn at_face(crack: &Crack, wall: &Wall, s: Split) -> f64 {
    let left = (1.0 - gone(crack, wall, crack.depth)).powi(2);
    let s = beside_bore(crack, wall, s);
    let (pull, bend) = (s.membrane, s.bending);
    (bend + (bend * bend + 9.0 * pull * pull * left).sqrt()) / (3.0 * left)
}

fn inside(crack: &Crack, wall: &Wall, s: Split) -> f64 {
    let share = gone(crack, wall, 2.0 * crack.depth);
    let cover = (wall.thickness / 2.0 - crack.depth).max(0.0) / wall.thickness;
    let left = ((1.0 - share).powi(2) + 4.0 * share * cover).max(1e-12);
    let s = beside_bore(crack, wall, s);
    let first = s.bending + 3.0 * s.membrane * share;
    (first + (first * first + 9.0 * s.membrane.powi(2) * left).sqrt()) / (3.0 * left)
}
