// SPDX-License-Identifier: AGPL-3.0-or-later
//! Cages to begin with (docs/design/cage.md §5).

use crate::cage::{Cage, CageError};
use crate::mesh::{Mesh, Names};
use crate::through::{on_skin, through_points};
use glam::DVec3;
use std::collections::HashMap;
use std::f64::consts::TAU;

/// Faces along each side of a start at the most.
const MOST: usize = 50;

fn is_size(v: f64) -> bool {
    v.is_finite() && v > 0.0
}

/// A box about `middle`, with so many faces along each side.
pub fn block(middle: DVec3, size: DVec3, parts: [usize; 3]) -> Result<Cage, CageError> {
    let ok = parts.iter().all(|n| (1..=MOST).contains(n));
    if !ok || !size.to_array().into_iter().all(is_size) || !middle.is_finite() {
        return Err(CageError::BadValue);
    }
    let mut out = Cage::default();
    let mut numbers: HashMap<[usize; 3], u32> = HashMap::new();
    for d in 0..3 {
        // `u`, `v` and the way out are a right hand.
        let (u, v) = ((d + 1) % 3, (d + 2) % 3);
        for far in [false, true] {
            for i in 0..parts[u] {
                for j in 0..parts[v] {
                    let mut face: Vec<u32> = [[0, 0], [1, 0], [1, 1], [0, 1]]
                        .into_iter()
                        .map(|[x, y]| {
                            let mut at = [0; 3];
                            at[d] = if far { parts[d] } else { 0 };
                            (at[u], at[v]) = (i + x, j + y);
                            *numbers.entry(at).or_insert_with(|| {
                                let share = |k: usize| at[k] as f64 / parts[k] as f64 - 0.5;
                                let p = DVec3::new(share(0), share(1), share(2));
                                out.points.push(middle + p * size);
                                out.points.len() as u32 - 1
                            })
                        })
                        .collect();
                    if !far {
                        face.reverse();
                    }
                    out.faces.push(face);
                }
            }
        }
    }
    out.check()?;
    Ok(out)
}

/// A ball: its skin lies on it at every point of the cage.
pub fn ball(middle: DVec3, radius: f64) -> Result<Cage, CageError> {
    if !is_size(radius) {
        return Err(CageError::BadValue);
    }
    let cube = block(DVec3::ZERO, DVec3::splat(2.0), [1; 3])?;
    let fine = Mesh::of(&cube, &mut Names::default()).refined(&mut Names::default());
    let out = Cage {
        points: (fine.points.iter())
            .map(|p| p.normalize_or_zero() * radius)
            .collect(),
        faces: (fine.faces.iter())
            .map(|f| f.at.iter().map(|p| *p as u32).collect())
            .collect(),
        ..Cage::default()
    };
    let mut out = through_points(&out)?;
    out.points.iter_mut().for_each(|p| *p += middle);
    Ok(out)
}

/// An open tube round the way from `foot` along `up`, `around` faces round it
/// and `along` in its height; its skin has the radius at every point.
pub fn tube(
    foot: DVec3,
    up: DVec3,
    radius: f64,
    [around, along]: [usize; 2],
) -> Result<Cage, CageError> {
    let way = up.try_normalize().ok_or(CageError::BadValue)?;
    if !is_size(radius) || !(3..=MOST).contains(&around) || !(1..=MOST).contains(&along) {
        return Err(CageError::BadValue);
    }
    // Between its neighbours a point is drawn in by this much.
    let wide = 3.0 * radius / (2.0 + (TAU / around as f64).cos());
    let x = way.any_orthonormal_vector();
    let y = way.cross(x);
    let mut out = Cage::default();
    for j in 0..=along {
        for i in 0..around {
            let (sin, cos) = (TAU * i as f64 / around as f64).sin_cos();
            let ring = (x * cos + y * sin) * wide;
            out.points
                .push(foot + up * (j as f64 / along as f64) + ring);
        }
    }
    let at = |i: usize, j: usize| (j * around + i % around) as u32;
    for j in 0..along {
        for i in 0..around {
            out.faces
                .push(vec![at(i, j), at(i + 1, j), at(i + 1, j + 1), at(i, j + 1)]);
        }
    }
    out.check()?;
    Ok(out)
}

/// One face within an outline.
pub fn outline(points: &[DVec3]) -> Result<Cage, CageError> {
    let out = Cage {
        points: points.to_vec(),
        faces: vec![(0..points.len() as u32).collect()],
        ..Cage::default()
    };
    out.check()?;
    if out.area(0).length() <= 0.0 || on_skin(&out)?.is_empty() {
        return Err(CageError::NoWay);
    }
    Ok(out)
}
