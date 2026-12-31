// SPDX-License-Identifier: AGPL-3.0-or-later
//! The field on a small face between two conductors: that of a voltage of
//! 1 V at rest.

use super::face::PortFace;
use super::{PortMode, Shape};
use crate::vector::ONE;
use kangal_field::edge::Potential;
use kangal_field::vec3::dot;
use kangal_linsolve::{Cholesky, Coo};

pub(super) fn shape(face: &PortFace, port: usize, resistance: f64) -> Result<Shape, String> {
    let [plus, _] = &face.conductors[..] else {
        let n = face.conductors.len();
        return Err(format!(
            "a gap needs two conductors at the rim of its face, and there are {n}"
        ));
    };
    let n = face.potentials;
    let given = |p: Potential| match p {
        Potential::Node(v) if plus.contains(&v) => 1.0,
        _ => 0.0,
    };
    let mut a = Coo::new(n, n);
    let mut b = vec![0.0; n];
    for t in &face.triangles {
        for p in face.points(t) {
            let w = p.area * t.medium.permittivity;
            for (i, row) in t.potentials.iter().enumerate() {
                let Some(row) = row else { continue };
                for (j, column) in t.potentials.iter().enumerate() {
                    let v = w * dot(p.slope[i], p.slope[j]);
                    match column {
                        Some(c) => a.push(*row as usize, *c as usize, v),
                        None => b[*row as usize] -= v * given(t.all_potentials[j]),
                    }
                }
            }
        }
    }
    let x = match n {
        0 => Vec::new(),
        _ => Cholesky::factor(&a.to_csr())
            .and_then(|f| f.solve(&b))
            .map_err(|_| "its two conductors are not joined by its face".to_owned())?,
    };
    let mut potential = std::collections::HashMap::new();
    let key = |p: Potential| match p {
        Potential::Node(v) => (false, v),
        Potential::Edge(e) => (true, e),
    };
    for t in &face.triangles {
        for (place, p) in t.potentials.iter().zip(t.all_potentials) {
            let v = place.map_or_else(|| given(p), |i| x[i as usize]);
            potential.insert(key(p), v);
        }
    }
    // E = -grad φ.
    let field = face.fields.iter().map(|(unknown, _)| {
        let parts = face.gradients[unknown].into_iter().flatten();
        let v: f64 = parts.map(|(p, f)| f * potential[&key(p)]).sum();
        (*unknown, ONE * -v)
    });
    Ok(Shape {
        field: field.collect(),
        mode: PortMode {
            port,
            number: 0,
            propagation: None,
            cut_off: None,
            admittance: ONE / resistance,
            refer: ONE / resistance,
            is_line: true,
        },
    })
}
