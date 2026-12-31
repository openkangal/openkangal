// SPDX-License-Identifier: AGPL-3.0-or-later
//! The signed distance to a level of a field.
//!
//! Cubes next to the level surface find their nearest point of it by steps
//! along the gradient of the smooth field; the others take over the nearest
//! of the points their neighbours know and, while they are near, go on from
//! there to their own. That is done in sweeps over the grid in all eight
//! directions (the vector distance transform of Danielsson 1980 with
//! the sweeping of Zhao, "A fast sweeping method for Eikonal equations",
//! 2005).

use crate::{Dense, Smooth, Smoothness};
use glam::{DVec3, Vec3};

/// Steps towards the surface; the field is close to linear there.
const STEPS: usize = 6;

/// The distance to where `field`, read with `rule`, is `level`: negative
/// where the field is above it. `None` when it never crosses the level.
pub fn signed_distance(field: &Dense<f32>, level: f32, rule: Smoothness) -> Option<Dense<f32>> {
    let frame = *field.frame();
    let mut nearest = nearest_on_level(field, level, rule)?;
    // What a cube finds from a borrowed point may serve its neighbours.
    for _ in 0..2 {
        sweep(frame.dims, &mut nearest);
        go_on(field, level, rule, &mut nearest);
    }
    let smooth = Smooth::new(field, rule);
    let [nx, ny, _] = frame.dims;
    let mut values = vec![0f32; frame.len()];
    crate::threads::pieces(&mut values, nx * ny, |k, layer| {
        for (n, v) in layer.iter_mut().enumerate() {
            let at = [n % nx, n / nx, k];
            let here = Vec3::new(at[0] as f32, at[1] as f32, at[2] as f32);
            let away = (nearest[frame.index(at)] - here).length() * frame.cell as f32;
            let inside = smooth.value(frame.centre(at)) >= f64::from(level);
            *v = if inside { -away } else { away };
        }
    });
    Some(Dense::new(frame, values))
}

/// From the borrowed points to the cubes' own. A neighbour's point lies up to
/// a cube or two beside the own one, which tells the less the farther the
/// surface is.
fn go_on(field: &Dense<f32>, level: f32, rule: Smoothness, nearest: &mut [Vec3]) {
    let frame = *field.frame();
    let smooth = Smooth::new(field, rule);
    let [nx, ny, _] = frame.dims;
    crate::threads::pieces(nearest, nx * ny, |k, layer| {
        for (n, known) in layer.iter_mut().enumerate() {
            let at = [n % nx, n / nx, k];
            let here = Vec3::new(at[0] as f32, at[1] as f32, at[2] as f32);
            let away = (*known - here).length();
            if away > OWN {
                continue;
            }
            let start = frame.centre([0; 3]) + known.as_dvec3() * frame.cell;
            let own = nearest_point(
                &smooth,
                frame.centre(at),
                start,
                f64::from(level),
                frame.cell,
            );
            if let Some(p) = own.map(|p| frame.local(p).as_vec3()) {
                if (p - here).length() < away {
                    *known = p;
                }
            }
        }
    });
}

/// Cubes up to this many cubes from the surface look for their own point.
const OWN: f32 = 16.0;

/// Far from everything.
const NONE: Vec3 = Vec3::splat(f32::MAX);

/// For cubes near the surface its nearest point, in cubes from the first
/// middle.
fn nearest_on_level(field: &Dense<f32>, level: f32, rule: Smoothness) -> Option<Vec<Vec3>> {
    let frame = *field.frame();
    let smooth = Smooth::new(field, rule);
    let level = f64::from(level);
    let [nx, ny, nz] = frame.dims;
    // Smooth values at the middles decide which cubes the surface passes.
    let side = |at: [usize; 3]| smooth.value(frame.centre(at)) >= level;
    let layers = crate::threads::map(nz, |k| {
        (0..nx * ny)
            .map(|n| side([n % nx, n / nx, k]))
            .collect::<Vec<bool>>()
    });
    let inside = layers.concat();
    let crossed = |at: [usize; 3]| {
        let own = inside[frame.index(at)];
        (0..3).any(|a| {
            let mut n = at;
            let up = at[a] + 1 < frame.dims[a] && {
                n[a] = at[a] + 1;
                inside[frame.index(n)] != own
            };
            up || at[a] > 0 && {
                n[a] = at[a] - 1;
                inside[frame.index(n)] != own
            }
        })
    };
    let layers = crate::threads::map(nz, |k| {
        (0..nx * ny)
            .map(|n| {
                let at = [n % nx, n / nx, k];
                if !crossed(at) {
                    return NONE;
                }
                let from = frame.centre(at);
                let p = nearest_point(&smooth, from, from, level, frame.cell);
                p.filter(|p| p.distance(from) < 2.0 * frame.cell)
                    .map_or(NONE, |p| frame.local(p).as_vec3())
            })
            .collect::<Vec<Vec3>>()
    });
    let nearest = layers.concat();
    nearest.iter().any(|p| *p != NONE).then_some(nearest)
}

/// The point of the level surface nearest to `from`, looked for from `start`,
/// a point near the surface: steps onto the surface, each followed by one along it that
/// takes out what is not along the gradient (Hartmann, "On the curvature of
/// curves and surfaces defined by normalforms", 1999, the foot point).
fn nearest_point(
    smooth: &Smooth<Dense<f32>>,
    from: DVec3,
    start: DVec3,
    level: f64,
    cell: f64,
) -> Option<DVec3> {
    let mut p = start;
    for _ in 0..STEPS {
        let (v, g) = smooth.value_gradient(p);
        let g2 = g.length_squared();
        if g2 <= 1e-24 {
            return None;
        }
        let back = from - p;
        let along = back - g * (back.dot(g) / g2);
        let step = g * ((level - v) / g2) + along;
        // No step longer than a cube: the field bends.
        p += step.clamp_length_max(cell);
    }
    let (v, g) = smooth.value_gradient(p);
    let off = (level - v).abs() / g.length().max(1e-12);
    (off < 0.05 * cell).then_some(p)
}

/// Hands the nearest points on, twice in each of the eight directions.
fn sweep(dims: [usize; 3], nearest: &mut [Vec3]) {
    let [nx, ny, nz] = dims;
    let step = [1usize, nx, nx * ny];
    for round in 0..16 {
        let up = [round & 1 == 0, round & 2 == 0, round & 4 == 0];
        for kk in 0..nz {
            let k = if up[2] { kk } else { nz - 1 - kk };
            for jj in 0..ny {
                let j = if up[1] { jj } else { ny - 1 - jj };
                for ii in 0..nx {
                    let i = if up[0] { ii } else { nx - 1 - ii };
                    let at = [i, j, k];
                    let index = i + nx * (j + ny * k);
                    let here = Vec3::new(i as f32, j as f32, k as f32);
                    let mut best = nearest[index];
                    let mut least = far(best, here);
                    for a in 0..3 {
                        let other = if up[a] {
                            if at[a] == 0 {
                                continue;
                            }
                            nearest[index - step[a]]
                        } else {
                            if at[a] + 1 == dims[a] {
                                continue;
                            }
                            nearest[index + step[a]]
                        };
                        let d = far(other, here);
                        if d < least {
                            (best, least) = (other, d);
                        }
                    }
                    nearest[index] = best;
                }
            }
        }
    }
}

fn far(p: Vec3, here: Vec3) -> f32 {
    if p == NONE {
        f32::MAX
    } else {
        (p - here).length_squared()
    }
}
