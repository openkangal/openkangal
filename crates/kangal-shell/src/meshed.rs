// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a section of any shape is to a beam, from triangles over it.
//!
//! A bar that twists moves the points of its section along it by `ω θ'`, where
//! `∇²ω = 0` and nothing pulls on the outline. From `ω` follow the resistance to
//! twist, the shear centre and the warping constant (Saint-Venant, Vlasov). The
//! shear stresses of a force across, and of a torque that warping carries, are
//! gradients of functions that balance the change of the stress along the bar.
//! They are found on triangles with six nodes, without contraction across the
//! bar. Largest stresses leave out the sharpest twentieth of the outline: in an
//! inner corner without a round they have no limit.

use crate::profile::Section;
use crate::warp::lopsided;
use crate::ShellError;
use kangal_linsolve::{Cholesky, Coo};
use std::collections::BTreeMap;

/// Places and weights of a triangle, exact for the fourth degree.
const PLACES: [([f64; 2], f64); 6] = {
    let (a, b, u) = (0.445948490915965, 0.108103018168070, 0.223381589678011);
    let (c, d, v) = (0.091576213509771, 0.816847572980459, 0.109951743655322);
    [
        ([a, a], u),
        ([a, b], u),
        ([b, a], u),
        ([c, c], v),
        ([c, d], v),
        ([d, c], v),
    ]
};
/// The middles of the sides 0-1, 1-2, 2-0.
const MIDDLES: [[f64; 2]; 3] = [[0.5, 0.0], [0.5, 0.5], [0.0, 0.5]];
/// This part of the outline has smaller stresses than the largest one told.
const MOST: f64 = 0.95;

type Point = [f64; 2];

/// Values and slopes of the six shapes at a place of the triangle.
fn shapes([u, v]: Point) -> ([f64; 6], [Point; 6]) {
    let l = 1.0 - u - v;
    (
        [
            l * (2.0 * l - 1.0),
            u * (2.0 * u - 1.0),
            v * (2.0 * v - 1.0),
            4.0 * l * u,
            4.0 * u * v,
            4.0 * v * l,
        ],
        [
            [1.0 - 4.0 * l, 1.0 - 4.0 * l],
            [4.0 * u - 1.0, 0.0],
            [0.0, 4.0 * v - 1.0],
            [4.0 * (l - u), -4.0 * u],
            [4.0 * v, 4.0 * u],
            [-4.0 * v, 4.0 * (l - v)],
        ],
    )
}

/// A place of an element with what is needed there.
struct Here {
    at: Point,
    shapes: [f64; 6],
    slopes: [Point; 6],
}

impl Here {
    fn value(&self, own: &[f64; 6]) -> f64 {
        self.shapes.iter().zip(own).map(|(n, v)| n * v).sum()
    }

    fn slope(&self, own: &[f64; 6]) -> Point {
        let along = |k: usize| self.slopes.iter().zip(own).map(|(d, v)| d[k] * v).sum();
        [along(0), along(1)]
    }

    /// The shear of a twist of 1 with the warping `own`, over `G`.
    fn twisted(&self, own: &[f64; 6]) -> Point {
        let [y, z] = self.slope(own);
        [y - self.at[1], z + self.at[0]]
    }
}

struct Net {
    /// Corners first, then the middles of the sides.
    points: Vec<Point>,
    elements: Vec<[u32; 6]>,
    /// Element and side.
    rim: Vec<(usize, usize)>,
}

impl Net {
    fn new(points: &[Point], triangles: &[[u32; 3]]) -> Result<Net, ShellError> {
        let there = |t: &[u32; 3]| t.iter().all(|p| (*p as usize) < points.len());
        if triangles.is_empty() || !triangles.iter().all(there) {
            return Err(ShellError::Section);
        }
        let mut sides: BTreeMap<[u32; 2], (u32, usize)> = BTreeMap::new();
        let mut out = Net {
            points: points.to_vec(),
            elements: Vec::with_capacity(triangles.len()),
            rim: Vec::new(),
        };
        for t in triangles {
            let mut own = [t[0], t[1], t[2], 0, 0, 0];
            for k in 0..3 {
                let (a, b) = (t[k], t[(k + 1) % 3]);
                let side = sides.entry([a.min(b), a.max(b)]).or_insert_with(|| {
                    let [p, q] = [a, b].map(|p| points[p as usize]);
                    out.points.push([0.5 * (p[0] + q[0]), 0.5 * (p[1] + q[1])]);
                    (out.points.len() as u32 - 1, 0)
                });
                side.1 += 1;
                own[3 + k] = side.0;
            }
            out.elements.push(own);
        }
        let shared: BTreeMap<u32, usize> = sides.into_values().collect();
        for (n, own) in out.elements.iter().enumerate() {
            let free = (0..3).filter(|k| shared[&own[3 + k]] == 1);
            out.rim.extend(free.map(|k| (n, k)));
        }
        Ok(out)
    }

    /// Twice the area of element `n`, positive anticlockwise, and its place `p`.
    fn here(&self, n: usize, p: Point) -> (f64, Here) {
        let own = self.elements[n].map(|p| self.points[p as usize]);
        let [a, b, c] = [own[0], own[1], own[2]];
        let (e, f) = ([b[0] - a[0], b[1] - a[1]], [c[0] - a[0], c[1] - a[1]]);
        let twice = e[0] * f[1] - e[1] * f[0];
        let (shapes, slopes) = shapes(p);
        let slopes =
            slopes.map(|[u, v]| [(u * f[1] - v * e[1]) / twice, (v * e[0] - u * f[0]) / twice]);
        // The sides are straight.
        let at = [0, 1].map(|k| a[k] + p[0] * e[k] + p[1] * f[k]);
        (twice, Here { at, shapes, slopes })
    }

    /// Calls `of` with the element, the place and its part of the area.
    fn over(&self, mut of: impl FnMut(usize, &Here, f64)) {
        for n in 0..self.elements.len() {
            for (p, weight) in PLACES {
                let (twice, here) = self.here(n, p);
                of(n, &here, 0.5 * twice * weight);
            }
        }
    }

    fn of_element(&self, n: usize, values: &[f64]) -> [f64; 6] {
        self.elements[n].map(|p| values[p as usize])
    }

    /// `∫ g(place) N dA` or with slopes: what a load does to the nodes.
    fn load(&self, of: impl Fn(usize, &Here) -> [f64; 6]) -> Vec<f64> {
        let mut out = vec![0.0; self.points.len()];
        self.over(|n, here, area| {
            for (p, v) in self.elements[n].iter().zip(of(n, here)) {
                out[*p as usize] += area * v;
            }
        });
        out
    }

    /// The equations of `∫ ∇f · ∇v`, with the last node held at zero.
    fn factor(&self) -> Result<Cholesky, ShellError> {
        let last = self.points.len() - 1;
        let mut all = Coo::new(last, last);
        self.over(|n, here, area| {
            let own = self.elements[n].map(|p| p as usize);
            for (i, a) in own.iter().zip(&here.slopes) {
                for (j, b) in own.iter().zip(&here.slopes) {
                    if *i < last && *j <= *i {
                        all.push(*i, *j, area * (a[0] * b[0] + a[1] * b[1]));
                    }
                }
            }
        });
        // Two pieces that are not joined have no unique answer.
        Cholesky::factor(&all.to_csr()).map_err(|_| ShellError::Section)
    }

    /// The largest size of a stress on the outline, all but its sharpest part.
    fn largest(&self, of: impl Fn(usize, &Here) -> Point) -> f64 {
        let mut all: Vec<(f64, f64)> = (self.rim.iter())
            .map(|&(n, side)| {
                let (_, here) = self.here(n, MIDDLES[side]);
                let [y, z] = of(n, &here);
                let own = self.elements[n];
                let [a, b] = [own[side], own[(side + 1) % 3]].map(|p| self.points[p as usize]);
                (y.hypot(z), (a[0] - b[0]).hypot(a[1] - b[1]))
            })
            .collect();
        all.sort_by(|a, b| a.0.total_cmp(&b.0));
        let whole: f64 = all.iter().map(|a| a.1).sum();
        let mut done = 0.0;
        for (stress, length) in all {
            done += length;
            if done >= MOST * whole {
                return stress;
            }
        }
        0.0
    }

    /// The outline as closed lines of nodes, the outer one first; the material
    /// lies on their left.
    fn outline(&self) -> Vec<Vec<u32>> {
        let mut next: BTreeMap<u32, Vec<u32>> = BTreeMap::new();
        for &(n, side) in &self.rim {
            let own = self.elements[n];
            next.entry(own[side]).or_default().push(own[(side + 1) % 3]);
        }
        let mut out = Vec::new();
        while let Some((&first, _)) = next.iter().next() {
            let mut line = Vec::new();
            let mut at = first;
            while let Some(own) = next.get_mut(&at) {
                line.push(at);
                let to = own.pop();
                if own.is_empty() {
                    next.remove(&at);
                }
                match to {
                    Some(to) if to != first => at = to,
                    _ => break,
                }
            }
            out.push(line);
        }
        let size = |line: &Vec<u32>| {
            let at = |k: usize| self.points[line[k % line.len()] as usize];
            let cross = |k| at(k)[0] * at(k + 1)[1] - at(k + 1)[0] * at(k)[1];
            (0..line.len()).map(cross).sum::<f64>()
        };
        out.sort_by(|a, b| size(b).total_cmp(&size(a)));
        out
    }
}

/// The section that `triangles`, anticlockwise and joined, cover.
pub fn meshed_section(points: &[Point], triangles: &[[u32; 3]]) -> Result<Section, ShellError> {
    let mut net = Net::new(points, triangles)?;
    if (0..net.elements.len()).any(|n| net.here(n, [0.0; 2]).0 <= 0.0) {
        return Err(ShellError::Section);
    }
    let (mut area, mut first) = (0.0, [0.0; 2]);
    net.over(|_, h, a| {
        area += a;
        (0..2).for_each(|k| first[k] += a * h.at[k]);
    });
    let middle = first.map(|s| s / area);
    for p in &mut net.points {
        (0..2).for_each(|k| p[k] -= middle[k]);
    }
    let mut sums = [0.0; 3];
    net.over(|_, h, a| {
        let [y, z] = h.at;
        [y * y, z * z, y * z]
            .iter()
            .zip(&mut sums)
            .for_each(|(v, sum)| *sum += a * v);
    });
    let [yy, zz, yz] = sums;
    let angle = if yz.abs() < 1e-6 * (yy + zz) {
        0.0
    } else {
        0.5 * (2.0 * yz).atan2(yy - zz)
    };
    let lines = net.outline();
    let outline: Vec<Vec<Point>> = (lines.iter())
        .map(|line| line.iter().map(|p| net.points[*p as usize]).collect())
        .collect();

    // From here on in the principal axes.
    let (s, c) = angle.sin_cos();
    for p in &mut net.points {
        *p = [c * p[0] + s * p[1], c * p[1] - s * p[0]];
    }
    let second = [
        c * c * yy + s * s * zz + 2.0 * s * c * yz,
        s * s * yy + c * c * zz - 2.0 * s * c * yz,
    ];
    let factor = net.factor()?;
    let solve = |mut load: Vec<f64>| -> Result<Vec<f64>, ShellError> {
        load.pop();
        let mut out = factor.solve(&load)?;
        out.push(0.0);
        Ok(out)
    };
    let twisted = solve(net.load(|_, h| h.slopes.map(|d| h.at[1] * d[0] - h.at[0] * d[1])))?;
    let (mut mean, mut with) = (0.0, [0.0; 2]);
    net.over(|n, h, a| {
        let w = a * h.value(&net.of_element(n, &twisted));
        mean += w / area;
        (0..2).for_each(|k| with[k] += w * h.at[k]);
    });
    // About the shear centre the warping neither pulls nor bends.
    let centre = [-with[1] / second[1], with[0] / second[0]];
    let warp: Vec<f64> = (net.points.iter().zip(&twisted))
        .map(|(p, w)| w - mean - centre[1] * p[0] + centre[0] * p[1])
        .collect();
    let (mut twist, mut warping) = (0.0, 0.0);
    net.over(|n, h, a| {
        let [y, z] = h.twisted(&net.of_element(n, &twisted));
        twist += a * (y * y + z * z);
        warping += a * h.value(&net.of_element(n, &warp)).powi(2);
    });
    let mut shear_area = [0.0; 2];
    for k in 0..2 {
        let across = solve(net.load(|_, h| h.shapes.map(|v| v * h.at[k] / second[k])))?;
        let mut work = 0.0;
        net.over(|n, h, a| {
            let [y, z] = h.slope(&net.of_element(n, &across));
            work += a * (y * y + z * z);
        });
        shear_area[k] = 1.0 / work;
    }
    let most = net.largest(|n, h| h.twisted(&net.of_element(n, &twisted)));
    // What holds the warping dies out over `√(E Iw / (G J))`. In solid and closed
    // sections that is less than their size: there it is left out.
    let size = 2.0 * ((yy + zz) / area).sqrt();
    let warps = (2.6 * warping / twist).sqrt() > size;
    let warp_shear = if warps {
        let own = net.load(|n, h| {
            let w = h.value(&net.of_element(n, &warp)) / warping;
            h.shapes.map(|v| v * w)
        });
        let own = solve(own)?;
        net.largest(|n, h| h.slope(&net.of_element(n, &own)))
    } else {
        0.0
    };
    let on_outline = |line: &Vec<u32>| -> Vec<f64> {
        let own = line.iter().map(|p| warp[*p as usize]);
        own.map(|w| if warps { w } else { 0.0 }).collect()
    };
    Ok(Section {
        area,
        angle,
        second,
        shear_area,
        twist,
        twist_modulus: twist / most,
        shear_centre: [c * centre[0] - s * centre[1], s * centre[0] + c * centre[1]],
        warping: if warps { warping } else { 0.0 },
        warp: lines.iter().map(on_outline).collect(),
        warp_shear,
        lopsided: lopsided(&outline, angle, second),
        bend: None,
        outline,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Profile;

    /// Rectangles `(from, to, cells)` cut into triangles; they must share whole
    /// sides cut alike.
    fn section(all: &[(Point, Point, [usize; 2])]) -> Section {
        let mut number: BTreeMap<[i64; 2], u32> = BTreeMap::new();
        let (mut points, mut triangles) = (Vec::new(), Vec::new());
        for (from, to, cells) in all {
            let mut at = |i: usize, j: usize| {
                let p = [(i, 0), (j, 1)]
                    .map(|(n, k)| from[k] + (to[k] - from[k]) * n as f64 / cells[k] as f64);
                *number
                    .entry(p.map(|v| (v * 1e6).round() as i64))
                    .or_insert_with(|| {
                        points.push(p);
                        points.len() as u32 - 1
                    })
            };
            for i in 0..cells[0] {
                for j in 0..cells[1] {
                    let [a, b, c, d] = [at(i, j), at(i + 1, j), at(i + 1, j + 1), at(i, j + 1)];
                    triangles.extend([[a, b, c], [a, c, d]]);
                }
            }
        }
        meshed_section(&points, &triangles).unwrap()
    }

    #[track_caller]
    fn close(a: f64, b: f64, part: f64) {
        assert!((a / b - 1.0).abs() < part, "{a} for {b}");
    }

    /// `0.1406 a⁴`, `0.208 a³` and five sixths of the area, as in books.
    #[test]
    fn a_square_bar() {
        let s = section(&[([3.0, 5.0], [13.0, 15.0], [10, 10])]);
        close(s.area, 100.0, 1e-9);
        close(s.second[0], 1e4 / 12.0, 1e-9);
        close(s.twist, 1406.0, 1e-3);
        close(s.twist_modulus, 208.0, 0.02);
        close(s.shear_area[1], 250.0 / 3.0, 1e-3);
        assert!(s.shear_centre.iter().all(|v| v.abs() < 1e-9));
        assert_eq!((s.warping, s.outline.len()), (0.0, 1));
        assert_eq!(s.outline[0].len(), 40);
    }

    /// Against the formulas for thin walls of the same channel.
    #[test]
    fn a_channel() {
        let s = section(&[
            ([0.0, 0.0], [3.0, 4.0], [2, 2]),
            ([3.0, 0.0], [51.5, 4.0], [24, 2]),
            ([0.0, 4.0], [3.0, 100.0], [2, 48]),
            ([0.0, 100.0], [3.0, 104.0], [2, 2]),
            ([3.0, 100.0], [51.5, 104.0], [24, 2]),
        ]);
        let u = Profile::U {
            height: 104.0,
            width: 51.5,
            web: 3.0,
            flange: 4.0,
            round: 0.0,
        };
        let u = u.section().unwrap();
        close(s.area, u.area, 1e-9);
        (0..2).for_each(|k| close(s.second[k], u.second[k], 1e-9));
        close(s.twist, u.twist, 0.02);
        close(s.shear_centre[0], u.shear_centre[0], 0.01);
        close(s.warping, u.warping, 0.01);
        close(s.warp_shear, u.warp_shear, 0.1);
        // The tip of the upper flange goes as far as the formula says, the same
        // way. The formula is for the middle of the wall; through the wall the
        // warping changes evenly, so the mean of the tip's two corners is meant.
        let tip = |s: &Section| {
            let all = || s.outline[0].iter().zip(&s.warp[0]);
            let end = all().fold(f64::MIN, |m, (p, _)| m.max(p[0]));
            let own = all().filter(|(p, _)| p[0] > end - 1e-6 && p[1] > 0.0);
            let (low, high) = own.fold((f64::MAX, f64::MIN), |(low, high), (_, w)| {
                (low.min(*w), high.max(*w))
            });
            0.5 * (low + high)
        };
        close(tip(&s), tip(&u), 0.01);
    }

    /// A hollow section has two lines and does not warp. The formula for thin walls
    /// leaves out what the full corners add to the stiffness against twist: a part
    /// of the whole as large as the wall is thin, so it halves with the wall.
    #[test]
    fn a_box() {
        let added = [4.0, 2.0].map(|w: f64| {
            let (right, top) = (60.0 - w, 100.0 - w);
            let (wide, high) = ((right - w) as usize / 2, (top - w) as usize / 2);
            let s = section(&[
                ([0.0, 0.0], [w, w], [2, 2]),
                ([w, 0.0], [right, w], [wide, 2]),
                ([right, 0.0], [60.0, w], [2, 2]),
                ([0.0, w], [w, top], [2, high]),
                ([right, w], [60.0, top], [2, high]),
                ([0.0, top], [w, 100.0], [2, 2]),
                ([w, top], [right, 100.0], [wide, 2]),
                ([right, top], [60.0, 100.0], [2, 2]),
            ]);
            let own = Profile::Box {
                height: 100.0,
                width: 60.0,
                wall: w,
                round: 0.0,
            };
            let own = own.section().unwrap();
            close(s.second[1], own.second[1], 1e-9);
            assert_eq!((s.outline.len(), s.warping), (2, 0.0));
            s.twist / own.twist - 1.0
        });
        assert!(added[1] > 0.0 && added[1] < 0.02, "{added:?}");
        close(added[0], 2.0 * added[1], 0.1);
    }

    /// Two pieces apart are no section.
    #[test]
    fn pieces_apart_are_refused() {
        let points = [[0.0, 0.0], [1.0, 0.0], [0.0, 1.0]];
        let far = points.map(|p: Point| [p[0] + 9.0, p[1]]);
        let all: Vec<Point> = points.into_iter().chain(far).collect();
        assert!(meshed_section(&all, &[[0, 1, 2], [3, 4, 5]]).is_err());
        assert!(meshed_section(&all, &[[0, 2, 1]]).is_err());
    }
}
