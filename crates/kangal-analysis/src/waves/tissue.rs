// SPDX-License-Identifier: AGPL-3.0-or-later
//! What waves leave in bodies that take power, such as tissue: per mass, as a
//! mean over cubes, and through the skin from several ports at once.

use super::mesh::WaveSpace;
use super::WaveCase;
use crate::AnalysisError;
use kangal_field::vec3::{cross, dot, norm, sub, V3};
use kangal_field::TET_FACES;
use kangal_waves::tissue::{worst_mixture, worst_phases, Cells};
use kangal_waves::{c64, Fill, Losses, Matrix, Waves, C3};
use std::collections::HashMap;

/// mm: the cells the mean is taken over are no larger.
const CELL: f64 = 1.0;
/// Of the side of the cube.
const PART: f64 = 0.1;
/// More cells than this are not looked at: then only those around the
/// strongest place.
const MOST: usize = 6_000_000;
/// mm²: the flow through the skin is a mean over so much of it.
pub const SKIN: f64 = 400.0;

/// What bodies that take power get.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tissue {
    /// W/kg, the largest in one element, and its body.
    pub peak: f64,
    pub body: usize,
    /// The largest mean over a cube of the mass asked for, and its place, mm.
    /// `None`: they weigh less than that.
    pub mean: Option<(f64, V3)>,
    /// Only the neighbourhood of the peak was looked at.
    pub is_part: bool,
}

/// W/mm² into the bodies that take power, the largest mean over [`SKIN`].
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SkinFlow {
    /// Of each driven mode alone, with the power asked for.
    pub alone: Vec<f64>,
    /// All of them with that power each, at the worst phases.
    pub all: f64,
    /// That power once, shared out in the worst way.
    pub shared: f64,
}

/// The bodies that count: insulators that lose something, with a density.
fn counts(case: &WaveCase) -> Vec<Option<f64>> {
    let of = |b: &super::WaveBody| match b.fill {
        Fill::Wave(m) => {
            let loses = m.loss_tangent > 0.0 || m.resistivity.is_some() || m.spread.is_some();
            b.density.filter(|_| loses)
        }
        Fill::Metal(_) => None,
    };
    case.bodies.iter().map(of).collect()
}

struct Taken {
    densities: Vec<Option<f64>>,
}

impl Taken {
    /// The body of element `t` and its density, kg/mm³.
    fn of(&self, space: &WaveSpace, t: usize) -> Option<(usize, f64)> {
        let body = space.mesh.region[t].checked_sub(1)? as usize;
        Some((body, self.densities[body]?))
    }
}

fn taken(case: &WaveCase) -> Result<Taken, AnalysisError> {
    let densities = counts(case);
    if densities.iter().all(Option::is_none) {
        let why =
            "no body takes power as tissue does: that needs a resistivity or a loss tangent, \
                   and a density";
        return Err(AnalysisError::Condition(why.into()));
    }
    Ok(Taken { densities })
}

/// `mass`: kg.
pub(super) fn tissue(
    space: &WaveSpace,
    case: &WaveCase,
    losses: &Losses,
    mass: f64,
) -> Result<Tissue, AnalysisError> {
    let taken = taken(case)?;
    let mesh = &space.mesh;
    let (mut peak, mut place, mut thinnest) = ((0.0, 0), [0.0; 3], f64::INFINITY);
    let (mut lo, mut hi) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
    for t in 0..mesh.tets.len() {
        let Some((body, density)) = taken.of(space, t) else {
            continue;
        };
        thinnest = thinnest.min(density);
        let own = losses.density[t] / density;
        if own >= peak.0 {
            (peak, place) = ((own, body), mesh.centre(t));
        }
        for p in mesh.corners(t) {
            for k in 0..3 {
                lo[k] = lo[k].min(p[k]);
                hi[k] = hi[k].max(p[k]);
            }
        }
    }
    let side = (mass / thinnest).cbrt();
    let size = CELL.min(PART * side);
    let mut is_part = false;
    let cells = |lo: &V3, hi: &V3| {
        let of = |k: usize| ((hi[k] - lo[k]) / size).ceil().max(1.0) as usize;
        [0, 1, 2].map(of)
    };
    let many = |c: [usize; 3]| c.iter().fold(1usize, |m, n| m.saturating_mul(*n));
    if many(cells(&lo, &hi)) > MOST {
        let half = 0.5 * size * (MOST as f64).cbrt().floor() - size;
        for k in 0..3 {
            lo[k] = lo[k].max(place[k] - half);
            hi[k] = hi[k].min(place[k] + half);
        }
        is_part = true;
    }
    let count = cells(&lo, &hi);
    let mut out = Cells {
        origin: lo,
        size,
        count,
        power: vec![0.0; many(count)],
        mass: vec![0.0; many(count)],
    };
    for t in 0..mesh.tets.len() {
        if let Some((_, density)) = taken.of(space, t) {
            let volume = mesh.volume(t);
            fill(
                &mut out,
                mesh.corners(t),
                [losses.density[t] * volume, density * volume],
            );
        }
    }
    let mean = out.strongest_mean(mass);
    Ok(Tissue {
        peak: peak.0,
        body: peak.1,
        mean: mean.map(|m| (m.value, m.at)),
        is_part,
    })
}

/// Shares what an element has among the cells whose middles are in it; one
/// that holds none gives all to the cell its own middle is in.
fn fill(cells: &mut Cells, p: [V3; 4], [power, mass]: [f64; 2]) {
    let of = |k: usize, v: f64| (v - cells.origin[k]) / cells.size;
    let range = |k: usize| {
        let all = p.map(|c| of(k, c[k]));
        let low = all.iter().fold(f64::INFINITY, |m, v| m.min(*v));
        let high = all.iter().fold(f64::NEG_INFINITY, |m, v| m.max(*v));
        let most = cells.count[k] as f64;
        let from = (low - 0.5).ceil().clamp(0.0, most) as usize;
        let to = ((high - 0.5).floor() + 1.0).clamp(0.0, most) as usize;
        from..to
    };
    let inside = |c: [usize; 3]| {
        let at: V3 = std::array::from_fn(|k| cells.origin[k] + cells.size * (c[k] as f64 + 0.5));
        TET_FACES.iter().enumerate().all(|(i, f)| {
            // Each face has the corner of its number across from it.
            let [a, b, c] = f.map(|n| p[n]);
            let n = cross(sub(b, a), sub(c, a));
            let far = p[(0..4).find(|n| !f.contains(n)).unwrap_or(i)];
            dot(n, sub(at, a)) * dot(n, sub(far, a)) >= 0.0
        })
    };
    let place = |[x, y, z]: [usize; 3]| x + cells.count[0] * (y + cells.count[1] * z);
    let mut found = Vec::new();
    for z in range(2) {
        for y in range(1) {
            for x in range(0) {
                if inside([x, y, z]) {
                    found.push(place([x, y, z]));
                }
            }
        }
    }
    if found.is_empty() {
        let middle: V3 = std::array::from_fn(|k| p.iter().map(|c| 0.25 * c[k]).sum());
        let at: [f64; 3] = std::array::from_fn(|k| of(k, middle[k]).floor());
        if (0..3).any(|k| at[k] < 0.0 || at[k] >= cells.count[k] as f64) {
            return;
        }
        found.push(place(at.map(|v| v as usize)));
    }
    let part = 1.0 / found.len() as f64;
    for i in found {
        cells.power[i] += part * power;
        cells.mass[i] += part * mass;
    }
}

/// A triangle of the skin: its middle, the way into the body, and the flow of
/// each pair of fields through it, W.
struct Piece {
    middle: V3,
    into: V3,
    area: f64,
    flow: Matrix,
}

fn crossed(a: &C3, b: &C3) -> C3 {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn along(n: V3, v: C3) -> c64 {
    v[0] * n[0] + v[1] * n[1] + v[2] * n[2]
}

/// The flow through the skin of the fields `fields`, one for each driven mode
/// with the same power.
pub(super) fn skin_flow(
    waves: &Waves,
    space: &WaveSpace,
    case: &WaveCase,
    fields: &[Vec<c64>],
    k: f64,
) -> Result<SkinFlow, AnalysisError> {
    let taken = taken(case)?;
    let mesh = &space.mesh;
    let sorted = |mut f: [u32; 3]| {
        f.sort_unstable();
        f
    };
    let mut on_skin = std::collections::HashSet::new();
    for (skin, _) in (space.skins.iter().zip(&taken.densities)).filter(|(_, d)| d.is_some()) {
        on_skin.extend(skin.iter().map(|t| sorted(t.nodes)));
    }
    let n = fields.len();
    let mut pieces = Vec::new();
    for (t, own) in waves.elements_of_mesh().iter().enumerate() {
        let own = *own as usize;
        if taken.of(space, own).is_none() {
            continue;
        }
        let nodes = mesh.tets[own];
        for f in TET_FACES {
            if !on_skin.contains(&sorted(f.map(|i| nodes[i]))) {
                continue;
            }
            let [a, b, c] = f.map(|i| mesh.nodes[nodes[i] as usize]);
            let turned = cross(sub(b, a), sub(c, a));
            let twice = norm(turned);
            let mut into = turned.map(|v| v / twice);
            if dot(into, sub(mesh.centre(own), a)) < 0.0 {
                into = into.map(|v| -v);
            }
            // The mean of the three corners, for the middle of the face.
            let seen: Vec<(C3, C3)> = fields
                .iter()
                .map(|x| {
                    let all = waves.corner_fields(x, k, t);
                    let mean = |v: &[C3; 4]| -> C3 {
                        std::array::from_fn(|k| (v[f[0]][k] + v[f[1]][k] + v[f[2]][k]) / 3.0)
                    };
                    (mean(&all.e), mean(&all.h))
                })
                .collect();
            let area = 0.5 * twice;
            let flow = Matrix::of(n, |i, j| {
                let ((e_i, h_i), (e_j, h_j)) = (&seen[i], &seen[j]);
                let back = crossed(e_j, &h_i.map(|v| v.conj()));
                let forth = crossed(&e_i.map(|v| v.conj()), h_j);
                (along(into, back) + along(into, forth)) * (0.25 * area)
            });
            pieces.push(Piece {
                middle: [0, 1, 2].map(|k| (a[k] + b[k] + c[k]) / 3.0),
                into,
                area,
                flow,
            });
        }
    }
    Ok(strongest(&pieces, n))
}

/// The largest means over round patches of [`SKIN`] about every piece.
fn strongest(pieces: &[Piece], n: usize) -> SkinFlow {
    let reach = (SKIN / std::f64::consts::PI).sqrt();
    let cell = |p: &V3| p.map(|v| (v / reach).floor() as i64);
    let mut at: HashMap<[i64; 3], Vec<usize>> = HashMap::new();
    for (i, p) in pieces.iter().enumerate() {
        at.entry(cell(&p.middle)).or_default().push(i);
    }
    let mut out = SkinFlow {
        alone: vec![0.0; n],
        ..SkinFlow::default()
    };
    for p in pieces {
        let own = cell(&p.middle);
        let mut sum = Matrix::zero(n);
        let mut area = 0.0;
        for i in 0..27 {
            let beside = [
                own[0] + i % 3 - 1,
                own[1] + i / 3 % 3 - 1,
                own[2] + i / 9 - 1,
            ];
            for j in at.get(&beside).into_iter().flatten() {
                let q = &pieces[*j];
                // Not the other side of a thin body.
                if norm(sub(q.middle, p.middle)) > reach || dot(q.into, p.into) < 0.5 {
                    continue;
                }
                area += q.area;
                for (s, v) in sum.values.iter_mut().zip(&q.flow.values) {
                    *s += *v;
                }
            }
        }
        // Over its whole patch, also where the body ends before it does; a
        // single piece may be larger.
        let area = area.max(SKIN);
        let mean = Matrix::of(n, |i, j| sum.at(i, j) / area);
        for (i, a) in out.alone.iter_mut().enumerate() {
            *a = a.max(mean.at(i, i).re);
        }
        out.all = out.all.max(worst_phases(&mean, &vec![1.0; n]));
        out.shared = out.shared.max(worst_mixture(&mean).unwrap_or(0.0));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A cube of six elements keeps its power and its mass.
    #[test]
    fn nothing_is_lost_on_the_way_into_the_cells() {
        let mesh = kangal_field::generate::box_tet4(&[0.0, 7.3], &[0.0, 5.1], &[0.0, 3.7]);
        let mut cells = Cells {
            origin: [0.0; 3],
            size: 0.5,
            count: [15, 11, 8],
            power: vec![0.0; 1320],
            mass: vec![0.0; 1320],
        };
        let mut elements = 0.0;
        for c in mesh.blocks[0].conn.chunks(4) {
            let p = [0, 1, 2, 3].map(|i| mesh.nodes[c[i] as usize]);
            fill(&mut cells, p, [2.0, 3.0]);
            elements += 1.0;
        }
        let whole = |v: &[f64]| v.iter().sum::<f64>();
        assert!((whole(&cells.power) - 2.0 * elements).abs() < 1e-9);
        assert!((whole(&cells.mass) - 3.0 * elements).abs() < 1e-9);
        // Every cell in the box has something.
        let full = cells.mass.iter().filter(|m| **m > 0.0).count();
        assert!(full > 1000, "{full}");
        // One too small for a middle still gives all it has.
        let tiny = [
            [1.0; 3],
            [1.01, 1.0, 1.0],
            [1.0, 1.01, 1.0],
            [1.0, 1.0, 1.01],
        ];
        fill(&mut cells, tiny, [1.0, 0.0]);
        assert!((whole(&cells.power) - 2.0 * elements - 1.0).abs() < 1e-9);
    }

    /// An even flow into a wide skin is its own mean.
    #[test]
    fn an_even_flow_is_its_mean() {
        let flow = |v: f64| Matrix::of(2, |i, j| c64::new(if i == j { v } else { 0.5 * v }, 0.0));
        let pieces: Vec<Piece> = (0..3600)
            .map(|i| Piece {
                middle: [f64::from(i % 60) + 0.5, f64::from(i / 60) + 0.5, 0.0],
                into: [0.0, 0.0, 1.0],
                area: 1.0,
                flow: flow(1e-3),
            })
            .collect();
        let found = strongest(&pieces, 2);
        assert!((found.alone[0] / 1e-3 - 1.0).abs() < 0.03);
        assert!((found.all / 3e-3 - 1.0).abs() < 0.03);
        assert!((found.shared / 1.5e-3 - 1.0).abs() < 0.03);
    }
}
