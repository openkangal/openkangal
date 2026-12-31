// SPDX-License-Identifier: AGPL-3.0-or-later
//! How an element gives its mass to its nodes: in proportion to the diagonal
//! of its mass matrix, which keeps all parts above zero (Hinton, Rock and
//! Zienkiewicz 1976). Equal parts would give the corners of a tetrahedron with
//! middle nodes none, and those of a brick less than none. Design:
//! `docs/design/impact.md`, "Elements".

use kangal_fe::FeError;
use kangal_field::solid::Solid;
use kangal_field::{ElementType, Mesh};

/// The parts of a tetrahedron with middle nodes at a corner and at a middle.
const CORNER: f64 = 1.0 / 36.0;
const MIDDLE: f64 = 4.0 / 27.0;

pub(crate) struct Shares {
    /// The first of `parts` of each element; empty for tetrahedra alone, whose
    /// parts are always the same.
    starts: Vec<usize>,
    parts: Vec<f64>,
}

fn of_tet(nodes: usize, a: usize) -> f64 {
    match (nodes, a) {
        (4, _) => 0.25,
        (_, 0..=3) => CORNER,
        _ => MIDDLE,
    }
}

impl Shares {
    pub fn of(mesh: &Mesh) -> Result<Shares, FeError> {
        let mut out = Shares {
            starts: Vec::new(),
            parts: Vec::new(),
        };
        if mesh.blocks.iter().all(|b| b.ty.is_tet()) {
            return Ok(out);
        }
        for (e, ty, conn) in mesh.elements() {
            out.starts.push(out.parts.len());
            match own(mesh, ty, conn) {
                Some(parts) => out.parts.extend(parts),
                None => return Err(FeError::BadElement(e)),
            }
        }
        Ok(out)
    }

    /// The part of the mass of element `e` with `nodes` nodes at its node `a`.
    pub fn part(&self, e: usize, nodes: usize, a: usize) -> f64 {
        match self.starts.get(e) {
            Some(first) => self.parts[first + a],
            None => of_tet(nodes, a),
        }
    }
}

fn own(mesh: &Mesh, ty: ElementType, conn: &[u32]) -> Option<Vec<f64>> {
    let nodes = conn.len();
    if ty.is_tet() {
        return Some((0..nodes).map(|a| of_tet(nodes, a)).collect());
    }
    let pairs = Solid::of(mesh, ty, conn).products()?;
    let diagonal: Vec<f64> = (0..nodes).map(|a| pairs[a * nodes + a]).collect();
    let all: f64 = diagonal.iter().sum();
    Some(diagonal.into_iter().map(|m| m / all).collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use kangal_field::generate::{box_mixed, linspace, Cell};

    /// By symmetry the 8 corners of a box have an eighth each. With 20 nodes
    /// all corners have the same part and all middles, none below zero.
    #[test]
    fn a_brick_gives_all_its_mass_and_nowhere_less_than_none() {
        let line = linspace(0.0, 2.0, 1);
        let mesh = box_mixed(&line, &line, &line, |_| Cell::Brick);
        let eight = Shares::of(&mesh).unwrap();
        for a in 0..8 {
            assert!((eight.part(0, 8, a) - 0.125).abs() < 1e-14);
        }
        let twenty = Shares::of(&mesh.to_parabolic()).unwrap();
        let parts: Vec<f64> = (0..20).map(|a| twenty.part(0, 20, a)).collect();
        assert!((parts.iter().sum::<f64>() - 1.0).abs() < 1e-14);
        assert!(parts.iter().all(|p| *p > 0.0));
        for (own, first) in [(&parts[..8], parts[0]), (&parts[8..], parts[8])] {
            assert!(own.iter().all(|p| (p - first).abs() < 1e-14));
        }
    }

    /// A tetrahedron beside other shapes keeps the parts it has alone.
    #[test]
    fn tetrahedra_have_the_same_parts_in_every_mesh() {
        let line = linspace(0.0, 2.0, 2);
        let cells = [Cell::Brick, Cell::Joint];
        let mesh = box_mixed(&line, &line, &line, |[i, _, _]| cells[i]).to_parabolic();
        let shares = Shares::of(&mesh).unwrap();
        for (e, ty, conn) in mesh.elements() {
            let nodes = conn.len();
            let parts: Vec<f64> = (0..nodes).map(|a| shares.part(e, nodes, a)).collect();
            assert!((parts.iter().sum::<f64>() - 1.0).abs() < 1e-13, "{ty:?}");
            if ty.is_tet() {
                assert_eq!((parts[0], parts[4]), (CORNER, MIDDLE));
            }
        }
    }
}
