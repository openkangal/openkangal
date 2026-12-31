// SPDX-License-Identifier: AGPL-3.0-or-later
//! Nodes that go along a face joined to another one (docs/design/adjoint.md,
//! "Joined bodies").
//!
//! A joint ties a node to the place of the other face it lies on. When the rim
//! of the joined face goes along with the face beside it, the node comes to
//! another place there, whose displacement differs by the slope along the face.
//! With the joint forces `t_u` of the state and `t_w` of the adjoint on the
//! node, `w · (f - K u)` changes by `-(t_u · dw/dx + t_w · du/dx)` for it. Left
//! out, the rim would stay tied to where it was, as if the bodies were turned
//! less than they are. Along a joined face both sides have the same slopes, so
//! those of the own side are taken.

use crate::conditions::quadrature::FaceNodes;
use crate::conditions::vector::{add, cross, norm, scale, V3};
use crate::conditions::{ConditionError, Side};
use crate::face_shape::face_node_place;
use kangal_field::Mesh;

/// The slopes of a displacement along the faces at a node: a row for each of
/// its three components, times the area they are of.
type Slopes = [V3; 3];

/// What a movement of the nodes of `sides` along these faces changes of
/// `w · (f - K u)`: three numbers per node of `mesh`. `state` and `adjoint` are
/// each the displacements and the forces of the joints, three per node.
pub fn along_joints(
    mesh: &Mesh,
    sides: &[Side],
    state: [&[f64]; 2],
    adjoint: [&[f64]; 2],
) -> Result<Vec<[f64; 3]>, ConditionError> {
    let expected = 3 * mesh.nodes.len();
    for own in state.iter().chain(&adjoint) {
        if own.len() != expected {
            let got = own.len();
            return Err(ConditionError::WrongLength { expected, got });
        }
    }
    let fields = [state[0], adjoint[0]];
    let mut slopes: Vec<[Slopes; 2]> = vec![[[[0.0; 3]; 3]; 2]; mesh.nodes.len()];
    let mut area = vec![0.0; mesh.nodes.len()];
    for side in sides {
        let face = FaceNodes::new(mesh, *side)?;
        for (i, &node) in face.ids().iter().enumerate() {
            let at = face.stretched(face_node_place(face.ids().len(), i));
            let normal = cross(at.along[0], at.along[1]);
            let size = norm(normal);
            if !(size > 0.0 && size.is_finite()) {
                return Err(crate::FeError::BadElement(side.0 as usize).into());
            }
            // The directions along which only one of the coordinates grows,
            // times the area.
            let unit = scale(normal, 1.0 / size);
            let grows = [cross(at.along[1], unit), cross(unit, at.along[0])];
            area[node as usize] += size;
            for (to, field) in slopes[node as usize].iter_mut().zip(fields) {
                for (&n, d) in face.ids().iter().zip(at.dn) {
                    let along = add(scale(grows[0], d[0]), scale(grows[1], d[1]));
                    for (k, row) in to.iter_mut().enumerate() {
                        *row = add(*row, scale(along, field[3 * n as usize + k]));
                    }
                }
            }
        }
    }
    let mut out = vec![[0.0; 3]; mesh.nodes.len()];
    for (n, to) in out.iter_mut().enumerate() {
        if area[n] == 0.0 {
            continue;
        }
        let [of_state, of_adjoint] = slopes[n];
        for k in 0..3 {
            *to = add(*to, scale(of_adjoint[k], -state[1][3 * n + k] / area[n]));
            *to = add(*to, scale(of_state[k], -adjoint[1][3 * n + k] / area[n]));
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::conditions::test_parts::{block, faces, near3};
    use crate::conditions::vector::dot;

    /// Displacements that change evenly have the same slope at every node; only
    /// what lies along the face counts.
    #[test]
    fn even_slopes_are_found_along_the_face_only() {
        let mesh = block([4.0, 3.0, 2.0], [2, 2, 2], true);
        let field = |a: [V3; 3]| -> Vec<f64> {
            let each = mesh.nodes.iter();
            each.flat_map(|x| a.map(|row| dot(row, *x))).collect()
        };
        let u = field([[1.0, 2.0, 3.0], [4.0, 5.0, 6.0], [7.0, 8.0, 9.0]]);
        let w = field([[0.5, 0.0, -1.0], [0.0, 2.0, 0.0], [1.0, 1.0, 1.0]]);
        let sides = faces(&mesh, "x1");
        let place = mesh.face_nodes(sides[0].0 as usize, sides[0].1 as usize);
        let n = place.unwrap()[0] as usize;
        let (mut tu, mut tw) = (vec![0.0; u.len()], vec![0.0; u.len()]);
        tu[3 * n..3 * n + 3].copy_from_slice(&[10.0, 0.0, 2.0]);
        tw[3 * n..3 * n + 3].copy_from_slice(&[0.0, 1.0, 3.0]);
        let out = along_joints(&mesh, &sides, [&u, &tu], [&w, &tw]).unwrap();
        // x is out of the face. y: 10·0 + 2·1 + 1·5 + 3·8, z: -10·1 + 2·1 + 1·6 + 3·9.
        near3(out[n], [0.0, -31.0, -25.0], 1e-9);
        assert!((0..out.len()).all(|k| k == n || out[k] == [0.0; 3]));
    }
}
