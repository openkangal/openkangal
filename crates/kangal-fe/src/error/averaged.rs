// SPDX-License-Identifier: AGPL-3.0-or-later
//! The error estimate for meshes of bricks, wedges and pyramids: the stress
//! of each element against the mean of the elements at its nodes (Zienkiewicz
//! and Zhu 1987). Plainer than the recovery by patches that tetrahedra get,
//! and at free faces it sees less.
//!
//! Design: `docs/design/error-estimate.md`, "Other shapes".

use super::estimate::ErrorEstimate;
use super::{distance, EstimateError};
use kangal_field::solid::{functions, stiffness_rule, Solid};
use kangal_field::{ElementType, Mesh};

/// Estimates the error of `stress`, given at the nodes of each element, whose
/// values begin at `first`. `dual`: the energy density a stress carries.
pub fn estimate_averaged(
    mesh: &Mesh,
    first: &[usize],
    stress: &[[f64; 6]],
    dual: impl Fn(&[f64; 6]) -> f64,
    stop: &dyn Fn() -> bool,
) -> Result<ErrorEstimate, EstimateError> {
    let count = mesh.element_count();
    let all: usize = mesh.elements().map(|(_, _, c)| c.len()).sum();
    if first.len() < count || stress.len() != all {
        return Err(EstimateError::WrongSize("the stresses"));
    }
    let mut mean = vec![([0.0; 6], 0u32); mesh.nodes.len()];
    for (e, _, conn) in mesh.elements() {
        for (n, s) in conn.iter().zip(&stress[first[e]..]) {
            let (sum, parts) = mean
                .get_mut(*n as usize)
                .ok_or(EstimateError::WrongSize("the nodes of the elements"))?;
            sum.iter_mut().zip(s).for_each(|(m, s)| *m += s);
            *parts += 1;
        }
    }
    for (sum, parts) in &mut mean {
        sum.iter_mut()
            .for_each(|m| *m /= f64::from((*parts).max(1)));
    }
    let rules = ElementType::ALL.map(|ty| {
        let points = stiffness_rule(ty).into_iter();
        let at = points.map(|(p, w)| (p, w, functions(ty, p).n));
        (ty, at.collect::<Vec<_>>())
    });
    let (mut error, mut energy) = (0.0, 0.0);
    let (mut element_error, mut element_size) = (Vec::new(), Vec::new());
    let mut order = 2;
    for (e, ty, conn) in mesh.elements() {
        if e % 1024 == 0 && stop() {
            return Err(EstimateError::Stopped);
        }
        if !ty.is_parabolic() {
            order = 1;
        }
        let solid = Solid::of(mesh, ty, conn);
        let own = &stress[first[e]..first[e] + conn.len()];
        let mut off = 0.0;
        let rule = rules.iter().find(|r| r.0 == ty).map_or(&[][..], |r| &r.1);
        for (p, w, n) in rule {
            let part = w * solid.det(*p);
            if !(part > 0.0) {
                return Err(EstimateError::BadElement(e));
            }
            let (mut raw, mut difference) = ([0.0; 6], [0.0; 6]);
            for ((s, node), n) in own.iter().zip(conn).zip(n) {
                for k in 0..6 {
                    raw[k] += n * s[k];
                    difference[k] += n * (mean[*node as usize].0[k] - s[k]);
                }
            }
            off += part * dual(&difference);
            energy += part * dual(&raw);
        }
        if !off.is_finite() || off < 0.0 || !energy.is_finite() {
            return Err(EstimateError::NotFinite(e));
        }
        error += off;
        element_error.push(off.sqrt());
        let at = |i: usize| mesh.nodes[conn[i] as usize];
        let edges = ty.edges().iter().map(|&(a, b)| distance(at(a), at(b)));
        element_size.push(edges.sum::<f64>() / ty.edges().len() as f64);
    }
    Ok(ErrorEstimate {
        element_error,
        element_size,
        error: error.sqrt(),
        norm: energy.sqrt(),
        order,
        recovered: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use kangal_field::generate::{box_mixed, linspace, Cell};

    fn estimate(mesh: &Mesh, stress: impl Fn(usize, [f64; 3]) -> f64) -> ErrorEstimate {
        let (mut first, mut all) = (Vec::new(), Vec::new());
        for (e, _, conn) in mesh.elements() {
            first.push(all.len());
            let pull = |n: &u32| [stress(e, mesh.nodes[*n as usize]), 0.0, 0.0, 0.0, 0.0, 0.0];
            all.extend(conn.iter().map(pull));
        }
        let dual = |s: &[f64; 6]| s[0] * s[0];
        estimate_averaged(mesh, &first, &all, dual, &|| false).unwrap()
    }

    #[test]
    fn a_stress_without_jumps_has_no_error() {
        let two = linspace(0.0, 2.0, 2);
        let kinds = [Cell::Brick, Cell::Joint];
        let mesh = box_mixed(&two, &two, &two, |[i, _, _]| kinds[i]);
        for mesh in [mesh.to_parabolic(), mesh] {
            let found = estimate(&mesh, |_, p| 3.0 + p[0] - 2.0 * p[2]);
            assert!(found.error < 1e-12, "{}", found.error);
        }
    }

    /// Two cubes with the stresses 0 and 2: their mean 1 between them makes a
    /// difference that rises from 0 to 1 along each, so its square is a third.
    #[test]
    fn a_jump_between_two_cubes() {
        let one = [0.0, 1.0];
        let mesh = box_mixed(&[0.0, 1.0, 2.0], &one, &one, |_| Cell::Brick);
        let found = estimate(&mesh, |e, _| 2.0 * e as f64);
        for e in &found.element_error {
            assert!((e - (1.0f64 / 3.0).sqrt()).abs() < 1e-12, "{e}");
        }
        assert!((found.error - (2.0f64 / 3.0).sqrt()).abs() < 1e-12);
        assert!((found.norm - 2.0).abs() < 1e-12);
        assert_eq!(found.element_size, [1.0, 1.0]);
    }
}
