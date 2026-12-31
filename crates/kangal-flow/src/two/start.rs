// SPDX-License-Identifier: AGPL-3.0-or-later
//! Where the liquid stands before the start.

use super::boxes::Boxes;
use super::plane::part_behind;
use crate::zones::Shape;
use glam::DVec3;

/// Places looked at along each side of a cell.
const LOOKS: usize = 6;

/// A part of the room filled with liquid.
#[derive(Clone, Debug)]
pub enum Filled {
    /// Everything below a level.
    Below { through: DVec3, up: DVec3 },
    /// What lies in a body.
    Inside(Shape),
    /// A ball: a drop.
    Ball { centre: DVec3, radius: f64 },
}

impl Filled {
    fn part(&self, middle: DVec3, size: DVec3) -> f64 {
        let looked = |inside: &dyn Fn(DVec3) -> f64| {
            let at = |i: usize| (i as f64 + 0.5) / LOOKS as f64 - 0.5;
            let mut sum = 0.0;
            for i in 0..LOOKS.pow(3) {
                let p = DVec3::new(at(i % LOOKS), at(i / LOOKS % LOOKS), at(i / LOOKS / LOOKS));
                sum += inside(middle + p * size);
            }
            sum / LOOKS.pow(3) as f64
        };
        // A place near the skin stands for a small box of its own.
        let near = size.max_element() / LOOKS as f64;
        let shared = |deep: f64| (0.5 + deep / near).clamp(0.0, 1.0);
        match self {
            Filled::Below { through, up } => {
                let up = up.normalize();
                part_behind(up, size, (*through - middle).dot(up))
            }
            Filled::Inside(Shape::Body(depth)) => looked(&|p| shared((depth.0)(p))),
            Filled::Inside(shape) => looked(&|p| f64::from(u8::from(shape.holds(p)))),
            Filled::Ball { centre, radius } => looked(&|p| shared(radius - p.distance(*centre))),
        }
    }
}

/// The share of liquid in each cell.
pub(super) fn shares(filled: &[Filled], centre: &[DVec3], boxes: &Boxes) -> Vec<f64> {
    (centre.iter().zip(&boxes.size))
        .map(|(c, size)| (filled.iter().map(|f| f.part(*c, *size))).fold(0.0, kangal_field::larger))
        .collect()
}
