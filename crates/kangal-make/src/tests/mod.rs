// SPDX-License-Identifier: AGPL-3.0-or-later
//! The checks on parts a shop would get: a bracket, a housing, a hollow
//! print, a folded sheet, a bent tube.

mod answers;
mod cost;
mod machining;
mod moulding;
mod nest;
mod plate;
mod printing;
mod sheet;
mod shop;
mod shop_tables;
mod stock;
mod thickness;
mod tube;

use crate::{Finding, Part, Rule};
use glam::DVec3;
use kangal_kernel::boolean::{subtract, unite, BooleanResult};
use kangal_kernel::brep::Solid;
use kangal_kernel::bvh::PickIndex;
use kangal_kernel::geom::{Frame, Mesh};
use kangal_kernel::primitive::{make_box, make_cylinder};
use kangal_kernel::tess::tessellate;

/// A solid with what a part borrows.
pub struct Made {
    pub solid: Solid,
    mesh: Mesh,
    index: PickIndex,
}

impl Made {
    pub fn new(solid: Solid) -> Made {
        kangal_kernel::check_solid(&solid).expect("a sound part");
        let mesh = tessellate(&solid);
        let index = PickIndex::new(&mesh, &solid.vertices);
        Made { solid, mesh, index }
    }

    pub fn part(&self) -> Part<'_> {
        Part::new(&self.solid, &self.mesh, &self.index).expect("a part")
    }
}

pub fn block(lo: [f64; 3], hi: [f64; 3]) -> Solid {
    let (lo, d) = (DVec3::from(lo), DVec3::from(hi) - DVec3::from(lo));
    let frame = Frame {
        origin: lo,
        ..Frame::WORLD
    };
    make_box(&frame, d.x, d.y, d.z).expect("a box")
}

/// A cylinder from `a` to `b`.
pub fn rod(a: [f64; 3], b: [f64; 3], radius: f64) -> Solid {
    let (a, b) = (DVec3::from(a), DVec3::from(b));
    let z = (b - a).normalize();
    let frame = Frame::new(a, z, z.any_orthonormal_vector()).expect("an axis");
    make_cylinder(&frame, radius, a.distance(b)).expect("a cylinder")
}

fn whole(r: BooleanResult) -> Solid {
    r.solid().expect("a solid").clone()
}

pub fn cut(a: Solid, tools: &[Solid]) -> Solid {
    let less = |a: Solid, t: &Solid| whole(subtract(&a, t).expect("a cut"));
    tools.iter().fold(a, less)
}

pub fn add(a: Solid, more: &[Solid]) -> Solid {
    let with = |a: Solid, t: &Solid| whole(unite(&a, t).expect("a union"));
    more.iter().fold(a, with)
}

pub fn of(all: &[Finding], rule: Rule) -> Vec<&Finding> {
    all.iter().filter(|f| f.rule == rule).collect()
}
