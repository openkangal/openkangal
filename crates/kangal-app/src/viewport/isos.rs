// SPDX-License-Identifier: AGPL-3.0-or-later
//! The curves of constant parameter on round faces (docs/design/
//! view-display.md, "Styles"), drawn on the triangles that are drawn.

use super::*;
use kangal_core::kernel::surface::Surface;
use std::collections::HashMap;

/// `count` curves of constant parameter in each direction over every face
/// of `shape` that is not flat, drawn on the triangles of `mesh`.
pub(super) fn isos(shape: &Built, mesh: &Mesh, count: u8) -> Vec<[DVec3; 2]> {
    let mut faces: Vec<Vec<[DVec3; 3]>> = vec![Vec::new(); shape.solid.faces.len()];
    for t in &mesh.tris {
        if let Some(f) = faces.get_mut(t.face as usize) {
            f.push(t.p);
        }
    }
    let mut out = Vec::new();
    for (face, tris) in shape.solid.faces.iter().zip(&faces) {
        if matches!(face.surface, Surface::Plane(_)) || tris.is_empty() {
            continue;
        }
        let mut known: HashMap<[u64; 3], DVec2> = HashMap::new();
        let mut at = |p: DVec3| {
            let key = p.to_array().map(f64::to_bits);
            *(known.entry(key)).or_insert_with(|| face.surface.project(p))
        };
        let uv: Vec<[DVec2; 3]> = tris.iter().map(|t| t.map(&mut at)).collect();
        for axis in 0..2 {
            let values: Vec<[f64; 3]> = uv.iter().map(|t| t.map(|p| p[axis])).collect();
            contours(tris, &values, turns(&face.surface)[axis], count, &mut out);
        }
    }
    out
}

/// Which parameters of `surface` run round and come back to their start.
fn turns(surface: &Surface) -> [bool; 2] {
    match surface {
        Surface::Cylinder(_) | Surface::Cone(_) | Surface::Sphere(_) | Surface::Sweep(_) => {
            [true, false]
        }
        Surface::Torus(_) => [true, true],
        Surface::Bspline(b) => b.periodic(),
        Surface::Plane(_) | Surface::Extrusion(_) => [false, false],
    }
}

/// The lines over `tris` where the value at their corners is one of `count`
/// evenly spaced between the least and the largest.
/// `turns`: the value may come back to its start, as an angle does.
fn contours(
    tris: &[[DVec3; 3]],
    values: &[[f64; 3]],
    turns: bool,
    count: u8,
    out: &mut Vec<[DVec3; 2]>,
) {
    use std::f64::consts::TAU;
    let all = values.iter().flatten().filter(|v| v.is_finite());
    let (lo, hi) = all.fold((f64::INFINITY, f64::NEG_INFINITY), |(l, h), v| {
        (l.min(*v), h.max(*v))
    });
    let mut range = hi - lo;
    if !range.is_finite() || range < 1e-9 {
        return;
    }
    // An angle all the way round: its last step ends where it began.
    if turns && (TAU - range).abs() < 0.5 {
        range = TAU;
    }
    let step = range / f64::from(count + 1);
    for (p, v) in tris.iter().zip(values) {
        let mut v = *v;
        let least = v.iter().copied().fold(f64::INFINITY, f64::min);
        let most = v.iter().copied().fold(f64::NEG_INFINITY, f64::max);
        if !(most - least).is_finite() {
            continue;
        }
        // Over the seam: the low ends are one turn on.
        if turns && most - least > 0.5 * range {
            for x in &mut v {
                if *x - lo < 0.5 * range {
                    *x += range;
                }
            }
        }
        for k in 1..=count {
            let level = lo + step * f64::from(k);
            let mut ends = Vec::with_capacity(2);
            for i in 0..3 {
                let (a, b) = (i, (i + 1) % 3);
                if (v[a] < level) != (v[b] < level) {
                    ends.push(p[a].lerp(p[b], (level - v[a]) / (v[b] - v[a])));
                }
            }
            if let [a, b] = ends[..] {
                out.push([a, b]);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn curves_run_round_and_along_a_tube() {
        // A tube of 24 strips, radius 10, 30 long; values: angle, height.
        let n = 24;
        let (mut tris, mut angle, mut height) = (Vec::new(), Vec::new(), Vec::new());
        let step = std::f64::consts::TAU / n as f64;
        for i in 0..n {
            let corner = |j: usize, h: f64| {
                let a = step * j as f64;
                (
                    DVec3::new(10.0 * a.cos(), 10.0 * a.sin(), h),
                    step * (j % n) as f64,
                    h,
                )
            };
            let (a, b) = (corner(i, 0.0), corner(i + 1, 0.0));
            let (c, d) = (corner(i + 1, 30.0), corner(i, 30.0));
            for t in [[a, b, c], [a, c, d]] {
                tris.push(t.map(|c| c.0));
                angle.push(t.map(|c| c.1));
                height.push(t.map(|c| c.2));
            }
        }
        let length = |l: &[[DVec3; 2]]| -> f64 { l.iter().map(|[a, b]| a.distance(*b)).sum() };
        let mut along = Vec::new();
        contours(&tris, &angle, true, 4, &mut along);
        assert!(
            (length(&along) - 4.0 * 30.0).abs() < 0.2,
            "{}",
            length(&along)
        );
        let mut round = Vec::new();
        contours(&tris, &height, false, 2, &mut round);
        let once = 2.0 * 10.0 * (step / 2.0).sin() * n as f64;
        assert!((length(&round) - 2.0 * once).abs() < 0.2);
    }
}
