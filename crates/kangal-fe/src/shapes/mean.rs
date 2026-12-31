// SPDX-License-Identifier: AGPL-3.0-or-later
//! Elements whose change of volume is one number each: the mean of what the
//! shape functions give. The change of shape stays as it was. Without this,
//! linear wedges and pyramids lock when the material keeps its volume (Hughes
//! 1980). A constant strain is its own mean, so the patch test still passes.
//! Design: `docs/design/element-shapes.md`.

use super::stiffness::add_strain;
use kangal_field::solid::{stiffness_rule, Local, Solid, SolidPoint, MOST_NODES};
use kangal_field::vec3::{add, V3};

/// The mean gradients of the shape functions.
fn mean(points: &[(SolidPoint, f64)], count: usize) -> Option<[V3; MOST_NODES]> {
    let volume: f64 = points.iter().map(|p| p.1).sum();
    let mut out = [[0.0; 3]; MOST_NODES];
    for (at, share) in points {
        for (sum, g) in out.iter_mut().zip(&at.gradient).take(count) {
            add(sum, share / volume, *g);
        }
    }
    (volume > 0.0 && volume.is_finite()).then_some(out)
}

/// The integration points with the volume of each.
fn points(solid: &Solid) -> Option<Vec<(SolidPoint, f64)>> {
    let one = |(p, w): (Local, f64)| {
        let at = solid.at(p)?;
        Some((at, w * at.det))
    };
    stiffness_rule(solid.ty).into_iter().map(one).collect()
}

/// The strains of a unit motion of a node along each axis: its gradient there
/// is `g`, the mean one `m`.
fn columns(g: V3, m: V3) -> [[f64; 6]; 3] {
    let mut out = [[0.0; 6]; 3];
    for (k, column) in out.iter_mut().enumerate() {
        let mut unit = [0.0; 3];
        unit[k] = 1.0;
        add_strain(column, g, unit);
        let more = (m[k] - g[k]) / 3.0;
        column[..3].iter_mut().for_each(|e| *e += more);
    }
    out
}

pub(super) fn stiffness(solid: &Solid, d: &[[f64; 6]; 6]) -> Option<Vec<f64>> {
    let count = solid.count();
    let points = points(solid)?;
    let mean = mean(&points, count)?;
    let width = 3 * count;
    let mut out = vec![0.0; width * width];
    for (at, volume) in &points {
        let pairs = at.gradient.iter().zip(&mean).take(count);
        let strains: Vec<[f64; 6]> = pairs.flat_map(|(g, m)| columns(*g, *m)).collect();
        for (j, strain) in strains.iter().enumerate() {
            let stress = d.map(|row| -> f64 {
                let sum: f64 = row.iter().zip(strain).map(|(d, e)| d * e).sum();
                volume * sum
            });
            for (i, other) in strains.iter().enumerate() {
                let work: f64 = other.iter().zip(&stress).map(|(e, s)| e * s).sum();
                out[i * width + j] += work;
            }
        }
    }
    Some(out)
}

/// The strains at `places` when the nodes move by `u`.
pub(super) fn strains(
    solid: &Solid,
    u: &[V3],
    places: impl Iterator<Item = Local>,
) -> Option<Vec<[f64; 6]>> {
    let count = solid.count();
    let mean = mean(&points(solid)?, count)?;
    places
        .map(|p| {
            let at = solid.at(p)?;
            let mut strain = [0.0; 6];
            let mut more = 0.0;
            for ((g, m), u) in at.gradient.iter().zip(&mean).zip(u) {
                add_strain(&mut strain, *g, *u);
                more += (0..3).map(|k| (m[k] - g[k]) * u[k]).sum::<f64>() / 3.0;
            }
            strain[..3].iter_mut().for_each(|e| *e += more);
            Some(strain)
        })
        .collect()
}
