// SPDX-License-Identifier: AGPL-3.0-or-later
//! Puts a crack into a finished mesh (docs/design/cracks.md, "In the
//! mesh"): smaller elements around its front, its plane and its front made
//! sides and edges of elements, the nodes of its faces doubled, and parabolic
//! elements with their middle nodes drawn to the front. Far from the crack
//! the elements stay as they are, and the faces of the part keep their names.

mod contour;
mod cut;
mod fold;
mod net;
mod open;
mod refine;
mod shape;
mod smooth;
mod split;

pub use contour::{Contour, Near};
pub use shape::{Flat, Turned};

use crate::error::CrackError;
use glam::DVec3;
use kangal_field::Mesh;

/// How the crack is to be meshed.
pub struct Asked<'a> {
    /// The edges of the elements at the front, mm.
    pub size: f64,
    /// The largest number of corner nodes.
    pub most_nodes: usize,
    pub stopped: &'a dyn Fn() -> bool,
}

/// A mesh with a crack.
#[derive(Clone, Debug)]
pub struct Cracked {
    /// Parabolic, with the sets of the faces of the part.
    pub mesh: Mesh,
    /// The edges of the elements along the front, in no order.
    pub front: Vec<FrontPiece>,
    /// Of one face of the crack inside the part, mm².
    pub area: f64,
    /// The sides of elements that are its two faces: the element and the
    /// number of its side.
    pub sides: Vec<(u32, u8)>,
    /// The worst element: 1 even, 0 flat.
    pub worst: f64,
}

/// An edge of an element on the front.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FrontPiece {
    pub ends: [DVec3; 2],
    /// The numbers of both ends in the mesh.
    pub nodes: [u32; 2],
    /// Where they are along the outline.
    pub along: [f64; 2],
}

/// Puts the crack inside `contour` into `mesh`. Elements of other shapes are
/// cut into tetrahedra first.
pub fn put_in(mesh: &Mesh, contour: &Contour, asked: &Asked) -> Result<Cracked, CrackError> {
    if !(asked.size > 0.0 && asked.size.is_finite()) {
        return Err(CrackError::Input("the size of the elements at the front"));
    }
    let mut net = net::Net::of(&*split::into_tetrahedra(mesh)?)?;
    refine::refine(&mut net, contour, asked)?;
    let cut = cut::cut(&mut net, contour, asked.size);
    smooth::smooth(&mut net, contour, &cut, asked)?;
    open::open(net, contour, &cut)
}
