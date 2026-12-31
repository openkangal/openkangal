// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the forced answer of a wheel needs of its modes: the waves without
//! the Coriolis forces, those forces between them, and the elastic products
//! of the shapes, by which sectors that are not equal drive one wave with
//! another (docs/design/wheel-response.md).

use super::parts::PerPair;
use super::{loaded_modes, LoadedError, LoadedRequest, Sector, Subject, WheelRequest};
use crate::assembly::{stiffness, Graph};
use crate::conditions::vector::cross;
use crate::system::SolveOptions;
use kangal_linsolve::Operator;
use std::collections::BTreeMap;

/// A mode of the wheel without the Coriolis forces: sector `j` moves in its
/// own axes as `(re + i im) exp(i d j t)`, `t` a turn over the number of
/// sectors.
#[derive(Clone, Debug)]
pub struct WheelWave {
    pub diameters: usize,
    /// (rad/s)², with the stress and the softening of the turning.
    pub omega2: f64,
    /// Three values per node, for a modal mass of 1 of both together.
    pub re: Vec<f64>,
    /// Zero for no waves and for half the number of sectors.
    pub im: Vec<f64>,
    pub remainder: f64,
}

/// The lowest `request.count` waves of every number asked for.
pub fn wheel_waves(
    sector: Sector,
    request: &WheelRequest,
    options: &SolveOptions,
) -> Result<Vec<WheelWave>, LoadedError> {
    let mut out = Vec::new();
    for &h in request.diameters {
        sector.check(h)?;
        let copies = sector.copies(h);
        let stress = request.stress.map(|s| vec![s.clone(); copies]);
        let inner = LoadedRequest {
            densities: &vec![request.density; copies],
            count: copies * request.count,
            stress: stress.as_deref(),
            turning: (request.speed != 0.0).then_some(super::Turning {
                axis: sector.axis,
                speed: request.speed,
            }),
        };
        let found = loaded_modes(Subject::Wave { sector, h }, &inner, options)?;
        let size = 3 * sector.mesh.nodes.len();
        // Every mode of a wave comes twice, turned by a quarter of it.
        for m in found.modes.iter().step_by(copies) {
            let (re, im) = m.shape.split_at(size);
            out.push(WheelWave {
                diameters: h,
                omega2: m.omega2,
                re: re.to_vec(),
                im: match copies {
                    1 => vec![0.0; size],
                    _ => im.to_vec(),
                },
                remainder: m.remainder,
            });
        }
    }
    Ok(out)
}

fn dot(a: &[f64], b: &[f64]) -> f64 {
    a.iter().zip(b).map(|(a, b)| a * b).sum()
}

/// `2 W u_aᴴ M (axis x u_b)` of all pairs of `waves`, `[real, imaginary]` row
/// by row; zero between waves of other numbers.
pub fn wave_turning(
    sector: Sector,
    waves: &[WheelWave],
    request: &WheelRequest,
    options: &SolveOptions,
) -> Result<Vec<[f64; 2]>, LoadedError> {
    let n = waves.len();
    let mut out = vec![[0.0; 2]; n * n];
    let mass = PerPair::mass(&[sector.mesh], &[request.density], options.stopped)?;
    let pushed = |shape: &[f64]| {
        let turned: Vec<f64> = (shape.chunks_exact(3))
            .flat_map(|u| cross(sector.axis.direction, [u[0], u[1], u[2]]))
            .collect();
        let mut force = vec![0.0; turned.len()];
        mass.apply(&turned, &mut force);
        force
    };
    for (j, b) in waves.iter().enumerate() {
        let [re, im] = [pushed(&b.re), pushed(&b.im)];
        let same = |a: &(usize, &WheelWave)| a.1.diameters == b.diameters;
        for (i, a) in waves.iter().enumerate().filter(same) {
            let twice = 2.0 * request.speed;
            out[i * n + j] = [
                twice * (dot(&a.re, &re) + dot(&a.im, &im)),
                twice * (dot(&a.re, &im) - dot(&a.im, &re)),
            ];
        }
    }
    Ok(out)
}

/// The products `x_aᵀ K x_b` of the real and imaginary parts of all `waves`,
/// two rows for each, with the elastic stiffness `K` of the sector alone.
pub fn wave_strain(
    sector: Sector,
    waves: &[WheelWave],
    options: &SolveOptions,
) -> Result<Vec<f64>, LoadedError> {
    let k = stiffness(
        sector.mesh,
        &sector.problem.laws(sector.mesh)?,
        &BTreeMap::new(),
        &Graph::of(sector.mesh)?,
        options.stopped,
    )?;
    let parts: Vec<&Vec<f64>> = waves.iter().flat_map(|w| [&w.re, &w.im]).collect();
    let n = parts.len();
    let mut out = vec![0.0; n * n];
    let mut force = vec![0.0; 3 * sector.mesh.nodes.len()];
    for (j, b) in parts.iter().enumerate() {
        k.apply(b, &mut force);
        for (i, a) in parts.iter().enumerate().skip(j) {
            let v = dot(a, &force);
            (out[i * n + j], out[j * n + i]) = (v, v);
        }
    }
    Ok(out)
}
