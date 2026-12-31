// SPDX-License-Identifier: AGPL-3.0-or-later
//! The air between the two meshes: a ring without elements. In it the
//! potential is a sum of waves round the axis, each known from its values on
//! both circles, so the ring is a matrix between the nodes of the two
//! circles, and turning the rotor by any angle only shifts the waves (after A.
//! A. Abdel-Razek, J. L. Coulomb, M. Féliachi, J. C. Sabonnadière, IEEE Trans.
//! Magn. 18 (1982) 655). The torque follows from the same waves without any
//! derivative of the mesh.

use kangal_electro::MU_0;
use std::f64::consts::PI;

/// The ring between the circles `radii`, seen by a sector of `span` rad whose
/// neighbour is alike (`sign` 1) or opposite (-1).
#[derive(Clone, Debug)]
pub(crate) struct Ring {
    pub span: f64,
    /// Triangles on each circle.
    pub elements: usize,
    radii: [f64; 2],
    waves: Vec<Wave>,
}

#[derive(Clone, Debug)]
struct Wave {
    /// So many round the whole axis.
    order: f64,
    /// `coth` and `1 / sinh` with their factors, A/(V·s) over rad².
    own: f64,
    cross: f64,
    /// What a wave of size 1 sees of the functions at a corner and at a
    /// middle, rad.
    seen: [f64; 2],
}

/// The parts of the functions at a corner and at a middle of parabolic sides
/// `step` long that a wave of `order` sees.
fn seen(order: f64, step: f64) -> [f64; 2] {
    let half = 0.5 * step;
    let k = order * half;
    if k < 0.5 {
        // The closed forms lose their digits here.
        let k2 = k * k;
        let middle = 4.0 / 3.0 * (1.0 - k2 / 10.0 + k2 * k2 / 280.0 - k2 * k2 * k2 / 15120.0);
        return [2.0 * half * corner_by_points(k), half * middle];
    }
    let (s, c) = k.sin_cos();
    let (s2, c2) = (2.0 * k).sin_cos();
    let corner = (0.5 * c2 + 1.5) / (k * k) - s2 / (k * k * k);
    let middle = 4.0 * (s - k * c) / (k * k * k);
    [2.0 * half * corner, half * middle]
}

/// `∫ (s-1)(s-2)/2 cos ks ds` from 0 to 2 by Gauss's five points.
fn corner_by_points(k: f64) -> f64 {
    const AT: [f64; 5] = [
        -0.906_179_845_938_664,
        -0.538_469_310_105_683_1,
        0.0,
        0.538_469_310_105_683_1,
        0.906_179_845_938_664,
    ];
    const WEIGHT: [f64; 5] = [
        0.236_926_885_056_189_08,
        0.478_628_670_499_366_47,
        0.568_888_888_888_888_9,
        0.478_628_670_499_366_47,
        0.236_926_885_056_189_08,
    ];
    AT.iter()
        .zip(WEIGHT)
        .map(|(x, w)| {
            let s = 1.0 + x;
            w * 0.5 * (s - 1.0) * (s - 2.0) * (k * s).cos()
        })
        .sum()
}

/// Which of the two circles, and the angle of its first node.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Circle {
    pub start: f64,
}

impl Ring {
    pub fn new(radii: [f64; 2], span: f64, opposite: bool, elements: usize) -> Ring {
        let long = (radii[1] / radii[0]).ln();
        let sectors = 2.0 * PI / span;
        let step = span / elements as f64;
        let shift = if opposite { 0.5 } else { 0.0 };
        // Beyond this a wave has died out between the nodes.
        let most = 4 * elements;
        let waves = (0..most)
            .map(|k| {
                let order = sectors * (k as f64 + shift);
                let (own, cross) = if order == 0.0 {
                    let f = 1.0 / (span * MU_0 * long);
                    (f, f)
                } else {
                    let f = 2.0 * order / (span * MU_0);
                    let x = order * long;
                    // Both without overflow.
                    let e = (-2.0 * x).exp();
                    let below = -(-2.0 * x).exp_m1();
                    let through = if x < 40.0 { (-x).exp() } else { 0.0 };
                    (f * (1.0 + e) / below, f * 2.0 * through / below)
                };
                Wave {
                    order,
                    own,
                    cross,
                    seen: seen(order, step),
                }
            })
            .collect();
        Ring {
            span,
            elements,
            radii,
            waves,
        }
    }

    /// Nodes on each circle.
    pub fn nodes(&self) -> usize {
        2 * self.elements
    }

    fn angle(&self, steps: usize) -> f64 {
        0.5 * self.span * steps as f64 / self.elements as f64
    }

    /// The matrix between the nodes of one circle, row by row.
    pub fn own(&self) -> Vec<f64> {
        self.own_of(&|w| w.own)
    }

    /// The same with the opposite circle held by iron where a wave ends: only
    /// waves of `order` that go one way reach the other side, by [`Ring::link`].
    pub fn own_apart(&self) -> Vec<f64> {
        self.own_of(&|w| w.own * self.held(w))
    }

    /// `tanh²` of a wave across the ring; one all round stays as it is.
    fn held(&self, w: &Wave) -> f64 {
        let long = (self.radii[1] / self.radii[0]).ln();
        match w.order == 0.0 {
            true => 1.0,
            false => (w.order * long).tanh().powi(2),
        }
    }

    /// How the waves of `order` that go one way join both circles: what the
    /// own circle and what the opposite one adds to its equations beside
    /// [`Ring::own_apart`]. `None`: the ring has no such wave.
    pub fn link(&self, order: f64) -> Option<Link> {
        let w = self.waves.iter().find(|w| (w.order - order).abs() < 1e-6)?;
        Some(Link {
            order: w.order,
            own: 0.5 * w.own * (1.0 - self.held(w)),
            cross: 0.5 * w.cross,
            seen: w.seen,
        })
    }

    fn own_of(&self, of: &dyn Fn(&Wave) -> f64) -> Vec<f64> {
        let n = self.nodes();
        // It depends on the kind of the first node and on the way between.
        let mut by_way = vec![[0.0; 2]; n];
        for (d, out) in by_way.iter_mut().enumerate() {
            let angle = self.angle(d);
            for (a, out) in out.iter_mut().enumerate() {
                let b = (a + d) % 2;
                *out = (self.waves.iter())
                    .map(|w| of(w) * w.seen[a] * w.seen[b] * (w.order * angle).cos())
                    .sum();
            }
        }
        let mut out = Vec::with_capacity(n * n);
        for i in 0..n {
            for j in 0..n {
                let (first, way) = if j >= i { (i, j - i) } else { (j, i - j) };
                out.push(by_way[way][first % 2]);
            }
        }
        out
    }

    /// The matrix from the nodes of the outer circle (columns) to those of the
    /// inner one (rows), whose first nodes are at these angles now.
    pub fn across(&self, inner: Circle, outer: Circle) -> Vec<f64> {
        let n = self.nodes();
        let apart = outer.start - inner.start;
        // From -(n-1) to n-1 steps, for a corner or a middle on the inside.
        let mut by_way = vec![[0.0; 2]; 2 * n - 1];
        for (d, out) in by_way.iter_mut().enumerate() {
            let steps = d as f64 - (n as f64 - 1.0);
            let angle = apart + 0.5 * self.span * steps / self.elements as f64;
            for (a, out) in out.iter_mut().enumerate() {
                let b = (a + d + n + 1) % 2;
                let through = self.waves.iter().filter(|w| w.cross != 0.0);
                *out = -through
                    .map(|w| w.cross * w.seen[a] * w.seen[b] * (w.order * angle).cos())
                    .sum::<f64>();
            }
        }
        let mut out = Vec::with_capacity(n * n);
        for i in 0..n {
            for j in 0..n {
                out.push(by_way[n - 1 + j - i][i % 2]);
            }
        }
        out
    }

    /// The torque on what is within the ring, for each mm of length and for
    /// one sector, N·m/mm (J/mm).
    pub fn torque(&self, inner: Circle, a: &[f64], outer: Circle, b: &[f64]) -> f64 {
        let sum = self
            .waves
            .iter()
            .filter(|w| w.order > 0.0 && w.cross != 0.0);
        sum.map(|w| {
            let (p, q) = (self.size(w, inner, a), self.size(w, outer, b));
            // The imaginary part of p times the conjugate of q.
            w.order * w.cross * (p[1] * q[0] - p[0] * q[1])
        })
        .sum()
    }
}

/// See [`Ring::link`].
#[derive(Clone, Copy, Debug)]
pub(crate) struct Link {
    pub order: f64,
    pub own: f64,
    pub cross: f64,
    /// Of a corner and of a middle.
    pub seen: [f64; 2],
}

/// The flux density in the middle of the ring as waves round the axis.
pub(crate) struct Flux {
    /// Order, then outwards and to the left: each the real and the imaginary
    /// part of what stands before `e^(i order θ)`.
    waves: Vec<(f64, [f64; 2], [f64; 2])>,
}

impl Flux {
    /// Outwards and to the left at an angle, V·s/mm².
    pub fn at(&self, angle: f64) -> [f64; 2] {
        let mut out = [0.0; 2];
        for (order, radial, along) in &self.waves {
            let (s, c) = (order * angle).sin_cos();
            out[0] += radial[0] * c - radial[1] * s;
            out[1] += along[0] * c - along[1] * s;
        }
        out
    }
}

impl Ring {
    /// What a wave finds on a circle, as a complex number.
    fn size(&self, w: &Wave, c: Circle, values: &[f64]) -> [f64; 2] {
        let mut out = [0.0; 2];
        for (i, v) in values.iter().enumerate() {
            let (s, c) = (w.order * (c.start + self.angle(i))).sin_cos();
            out[0] += v * w.seen[i % 2] * c;
            out[1] -= v * w.seen[i % 2] * s;
        }
        out
    }

    /// In the middle, of the waves up to `most` round the axis.
    pub fn flux(&self, inner: Circle, a: &[f64], outer: Circle, b: &[f64], most: f64) -> Flux {
        let radius = (self.radii[0] * self.radii[1]).sqrt();
        let long = (self.radii[1] / self.radii[0]).ln();
        let own = self.waves.iter();
        let own = own.filter(|w| w.order > 0.0 && w.order <= most && w.cross != 0.0);
        let waves = own.map(|w| {
            let (p, q) = (self.size(w, inner, a), self.size(w, outer, b));
            // Half the way across: sinh(x/2) / sinh(x) and cosh(x/2) / sinh(x).
            let x = 0.5 * w.order * long;
            let (value, slope) = (0.5 / x.cosh(), 0.5 / x.sinh());
            let by = 2.0 / self.span * w.order / radius;
            let mean = [0, 1].map(|k| by * value * (p[k] + q[k]));
            // Outwards: the slope round the axis, times i; to the left: less
            // the slope outwards.
            let along = [0, 1].map(|k| -by * slope * (q[k] - p[k]));
            (w.order, [-mean[1], mean[0]], along)
        });
        Flux {
            waves: waves.collect(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The functions seen as sums over many points.
    #[test]
    fn what_a_wave_sees_is_the_integral() {
        for order in [0.0, 1.0, 7.0, 11.0, 40.0, 133.0] {
            let step = 0.09;
            let [corner, middle] = seen(order, step);
            let n = 20_000;
            let (mut c, mut m) = (0.0, 0.0);
            for i in 0..n {
                let x = (f64::from(i) + 0.5) / f64::from(n);
                let s = 2.0 * x;
                c += 2.0 * 0.5 * (s - 1.0) * (s - 2.0) * (order * s * 0.5 * step).cos();
                let t = 2.0 * x - 1.0;
                m += (1.0 - t * t) * (order * t * 0.5 * step).cos();
            }
            let d = step / f64::from(n);
            assert!((corner - c * d).abs() < 1e-9, "{order}: {corner} {}", c * d);
            assert!((middle - m * d).abs() < 1e-9, "{order}: {middle} {}", m * d);
        }
    }

    /// Waves on both circles: their energy and torque are known.
    #[test]
    fn a_single_wave_has_its_energy_and_torque() {
        let radii = [30.0_f64, 31.0];
        let ring = Ring::new(radii, PI / 2.0, true, 60);
        let n = ring.nodes();
        let (i, o) = (Circle { start: 0.2 }, Circle { start: 0.5 });
        let wave = |c: Circle, size: f64, lead: f64| -> Vec<f64> {
            (0..n)
                .map(|k| size * (2.0 * (c.start + ring.angle(k)) - lead).cos())
                .collect()
        };
        // Two waves round: order 2, a quarter with opposite neighbours.
        let (a, b) = (wave(i, 1.0, 0.0), wave(o, 0.7, 0.4));
        let (own, across) = (ring.own(), ring.across(i, o));
        let form = |m: &[f64], x: &[f64], y: &[f64]| -> f64 {
            (0..n)
                .flat_map(|r| (0..n).map(move |c| (r, c)))
                .map(|(r, c)| x[r] * m[r * n + c] * y[c])
                .sum()
        };
        let energy = 0.5 * (form(&own, &a, &a) + form(&own, &b, &b)) + form(&across, &a, &b);
        let x = 2.0 * (radii[1] / radii[0]).ln();
        let f = ring.span * 2.0 / (4.0 * MU_0);
        let known = f * ((1.0 + 0.49) / x.tanh() - 2.0 * 0.7 * 0.4_f64.cos() / x.sinh());
        assert!((energy / known - 1.0).abs() < 1e-5, "{energy} {known}");
        // The torque turns the inner wave towards the outer one.
        let torque = ring.torque(i, &a, o, &b);
        let known = f * 2.0 * 0.7 * 2.0 * 0.4_f64.sin() / x.sinh();
        assert!((torque / known - 1.0).abs() < 1e-5, "{torque} {known}");
        // And that of the flux in the middle, all along the sector.
        let flux = ring.flux(i, &a, o, &b, 1e9);
        let places = 4000;
        let sum: f64 = (0..places)
            .map(|k| flux.at(ring.span * f64::from(k) / f64::from(places)))
            .map(|[radial, along]| radial * along)
            .sum();
        let by_flux = radii[0] * radii[1] / MU_0 * sum * ring.span / f64::from(places);
        assert!((by_flux / torque - 1.0).abs() < 1e-4, "{by_flux} {torque}");
        // It is the slope of the energy.
        let at = |d: f64| form(&ring.across(Circle { start: i.start + d }, o), &a, &b);
        let slope = -(at(1e-5) - at(-1e-5)) / 2e-5;
        assert!((slope / torque - 1.0).abs() < 1e-6, "{slope} {torque}");
    }
}
