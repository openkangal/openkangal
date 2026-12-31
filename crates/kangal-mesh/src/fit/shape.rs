// SPDX-License-Identifier: AGPL-3.0-or-later
//! The shapes fitted to a region of a mesh (docs/design/mesh-fit.md): their
//! distance and normal at a point, and the least-squares fit of each to
//! weighted points.

use crate::qef::eigen;
use glam::DVec3;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Plane,
    Cylinder,
    Sphere,
    Cone,
}

impl Kind {
    /// The simple ones first.
    pub const ALL: [Kind; 4] = [Kind::Plane, Kind::Cylinder, Kind::Sphere, Kind::Cone];
}

/// A fitted shape. Directions have the length 1.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Shape {
    Plane {
        origin: DVec3,
        normal: DVec3,
    },
    /// Round about an axis: the radius at `origin`, which grows along `axis` by
    /// the tangent of `half` for every mm; a cylinder has a `half` of 0.
    Round {
        origin: DVec3,
        axis: DVec3,
        radius: f64,
        half: f64,
    },
    Sphere {
        center: DVec3,
        radius: f64,
    },
}

/// A point, the direction of the mesh there and its share of the area.
#[derive(Clone, Copy, Debug)]
pub(super) struct Sample {
    pub at: DVec3,
    pub normal: DVec3,
    pub weight: f64,
}

/// Any two directions square to `n` and to each other.
pub(super) fn square_to(n: DVec3) -> [DVec3; 2] {
    let u = n.any_orthonormal_vector();
    [u, n.cross(u)]
}

impl Shape {
    /// The distance of `p`, positive outside of a round shape and on the side
    /// the normal of a plane points to.
    pub fn distance(&self, p: DVec3) -> f64 {
        match *self {
            Shape::Plane { origin, normal } => (p - origin).dot(normal),
            Shape::Round {
                origin,
                axis,
                radius,
                half,
            } => {
                let h = (p - origin).dot(axis);
                let out = (p - origin - h * axis).length();
                (out - radius) * half.cos() - h * half.sin()
            }
            Shape::Sphere { center, radius } => p.distance(center) - radius,
        }
    }

    /// The direction away from the shape at `p`.
    pub fn normal(&self, p: DVec3) -> DVec3 {
        match *self {
            Shape::Plane { normal, .. } => normal,
            Shape::Round {
                origin, axis, half, ..
            } => {
                let q = p - origin;
                let out = (q - q.dot(axis) * axis).normalize_or_zero();
                out * half.cos() - axis * half.sin()
            }
            Shape::Sphere { center, .. } => (p - center).normalize_or_zero(),
        }
    }

    pub(super) fn is_sound(&self) -> bool {
        match *self {
            Shape::Plane { origin, normal } => origin.is_finite() && normal.is_finite(),
            Shape::Round {
                origin,
                axis,
                radius,
                half,
            } => origin.is_finite() && axis.is_finite() && radius > 0.0 && half.is_finite(),
            Shape::Sphere { center, radius } => center.is_finite() && radius > 0.0,
        }
    }
}

/// The best shape of `kind` through `samples`: from the shape before, else
/// from the directions of the mesh.
pub(super) fn through(kind: Kind, samples: &[Sample], before: Option<Shape>) -> Option<Shape> {
    let shape = match kind {
        Kind::Plane => plane(samples)?,
        Kind::Sphere => sphere(samples, before)?,
        Kind::Cylinder | Kind::Cone => {
            let start = match before {
                Some(s @ Shape::Round { .. }) => s,
                _ => round_start(samples, kind == Kind::Cone)?,
            };
            round(samples, start, kind == Kind::Cone)?
        }
    };
    shape.is_sound().then_some(shape)
}

fn middle(samples: &[Sample]) -> Option<DVec3> {
    let weight: f64 = samples.iter().map(|s| s.weight).sum();
    (weight > 0.0).then(|| samples.iter().map(|s| s.weight * s.at).sum::<DVec3>() / weight)
}

/// The sum of `v v^T` over weighted vectors.
fn spread(vectors: impl Iterator<Item = (DVec3, f64)>) -> [[f64; 3]; 3] {
    let mut m = [[0.0; 3]; 3];
    for (v, w) in vectors {
        for (i, row) in m.iter_mut().enumerate() {
            for (j, x) in row.iter_mut().enumerate() {
                *x += w * v[i] * v[j];
            }
        }
    }
    m
}

/// The direction in which a spread is least.
fn least(m: [[f64; 3]; 3]) -> Option<DVec3> {
    let (values, vectors) = eigen(m);
    let k = (0..3).min_by(|a, b| values[*a].total_cmp(&values[*b]))?;
    vectors[k].try_normalize()
}

fn plane(samples: &[Sample]) -> Option<Shape> {
    let origin = middle(samples)?;
    let normal = least(spread(samples.iter().map(|s| (s.at - origin, s.weight))))?;
    let along: f64 = samples
        .iter()
        .map(|s| s.weight * s.normal.dot(normal))
        .sum();
    Some(Shape::Plane {
        origin,
        normal: if along < 0.0 { -normal } else { normal },
    })
}

/// Solves the normal equations of `N` unknowns; `rows` gives for each sample
/// the gradient of its distance, the distance and the weight.
fn solve<const N: usize>(rows: impl Iterator<Item = ([f64; N], f64, f64)>) -> Option<[f64; N]> {
    let mut a = [[0.0; N]; N];
    let mut b = [0.0; N];
    for (g, d, w) in rows {
        for i in 0..N {
            for j in 0..N {
                a[i][j] += w * g[i] * g[j];
            }
            b[i] -= w * g[i] * d;
        }
    }
    // Gauss with the largest pivot, each unknown measured by its own scale.
    let scale: [f64; N] = std::array::from_fn(|i| a[i][i].sqrt());
    if scale.iter().any(|s| s.is_nan() || *s <= 0.0) {
        return None;
    }
    for i in 0..N {
        for j in 0..N {
            a[i][j] /= scale[i] * scale[j];
        }
        b[i] /= scale[i];
    }
    for k in 0..N {
        let top = (k..N).max_by(|x, y| a[*x][k].abs().total_cmp(&a[*y][k].abs()))?;
        a.swap(k, top);
        b.swap(k, top);
        if a[k][k].abs() < 1e-12 {
            return None;
        }
        for i in k + 1..N {
            let f = a[i][k] / a[k][k];
            let above = a[k];
            for (x, y) in a[i].iter_mut().zip(above).skip(k) {
                *x -= f * y;
            }
            b[i] -= f * b[k];
        }
    }
    let mut x = [0.0; N];
    for k in (0..N).rev() {
        let known: f64 = (k + 1..N).map(|j| a[k][j] * x[j]).sum();
        x[k] = (b[k] - known) / a[k][k];
    }
    Some(std::array::from_fn(|i| x[i] / scale[i]))
}

const STEPS: usize = 30;

fn sphere(samples: &[Sample], before: Option<Shape>) -> Option<Shape> {
    let (mut center, mut radius) = match before {
        Some(Shape::Sphere { center, radius }) => (center, radius),
        // |p|^2 = 2 p c + (r^2 - c^2) is linear in what is looked for.
        _ => {
            let m = middle(samples)?;
            let x = solve::<4>(samples.iter().map(|s| {
                let q = s.at - m;
                ([q.x, q.y, q.z, 1.0], -q.length_squared(), s.weight)
            }))?;
            let c = 0.5 * DVec3::new(x[0], x[1], x[2]);
            (m + c, (x[3] + c.length_squared()).max(0.0).sqrt())
        }
    };
    for _ in 0..STEPS {
        let x = solve::<4>(samples.iter().map(|s| {
            let e = (s.at - center).normalize_or_zero();
            let d = s.at.distance(center) - radius;
            ([-e.x, -e.y, -e.z, -1.0], d, s.weight)
        }))?;
        let step = DVec3::new(x[0], x[1], x[2]);
        center += step;
        radius += x[3];
        if step.length() + x[3].abs() <= 1e-12 * radius.abs() {
            break;
        }
    }
    Some(Shape::Sphere { center, radius })
}

/// The axis from the directions of the mesh, which are all square to it (a
/// cone: all at one angle to it), and the radius from where they meet.
fn round_start(samples: &[Sample], cone: bool) -> Option<Shape> {
    let weight: f64 = samples.iter().map(|s| s.weight).sum();
    let mean = match cone {
        true => samples.iter().map(|s| s.weight * s.normal).sum::<DVec3>() / weight,
        false => DVec3::ZERO,
    };
    let axis = least(spread(samples.iter().map(|s| (s.normal - mean, s.weight))))?;
    let m = middle(samples)?;
    let [u, v] = square_to(axis);
    // The point nearest to all lines along the directions.
    let flat = |s: &Sample| {
        let n = glam::DVec2::new(s.normal.dot(u), s.normal.dot(v)).normalize_or_zero();
        let q = s.at - m;
        (glam::DVec2::new(q.dot(u), q.dot(v)), n, q.dot(axis))
    };
    let x = solve::<2>(samples.iter().map(|s| {
        let (q, n, _) = flat(s);
        let across = n.perp();
        ([across.x, across.y], -across.dot(q), s.weight)
    }))?;
    let center = glam::DVec2::new(x[0], x[1]);
    let out = |s: &Sample| flat(s).0.distance(center);
    let (radius, grows) = if cone {
        let x = solve::<2>(
            samples
                .iter()
                .map(|s| ([1.0, flat(s).2], -out(s), s.weight)),
        )?;
        (x[0], x[1])
    } else {
        let sum: f64 = samples.iter().map(|s| s.weight * out(s)).sum();
        (sum / weight, 0.0)
    };
    Some(Shape::Round {
        origin: m + center.x * u + center.y * v,
        axis,
        radius,
        half: grows.atan(),
    })
}

fn round(samples: &[Sample], start: Shape, cone: bool) -> Option<Shape> {
    let Shape::Round {
        mut origin,
        mut axis,
        mut radius,
        mut half,
    } = start
    else {
        return None;
    };
    // The origin beside the middle of the points: turning the axis then moves
    // the shape least.
    let to = (middle(samples)? - origin).dot(axis);
    origin += to * axis;
    radius += to * half.tan();
    for _ in 0..STEPS {
        let [u, v] = square_to(axis);
        let (sin, cos) = half.sin_cos();
        let row = |s: &Sample| {
            let q = s.at - origin;
            let h = q.dot(axis);
            let out = q - h * axis;
            let far = out.length();
            let e = out.normalize_or_zero();
            let d = (far - radius) * cos - h * sin;
            let turned = -(h * cos + far * sin);
            let g = [
                -cos * e.dot(u),
                -cos * e.dot(v),
                turned * e.dot(u),
                turned * e.dot(v),
                -cos,
                -(far - radius) * sin - h * cos,
            ];
            (g, d, s.weight)
        };
        let x = if cone {
            solve::<6>(samples.iter().map(row))?
        } else {
            let five = |(g, d, w): ([f64; 6], f64, f64)| ([g[0], g[1], g[2], g[3], g[4]], d, w);
            let x = solve::<5>(samples.iter().map(|s| five(row(s))))?;
            [x[0], x[1], x[2], x[3], x[4], 0.0]
        };
        // A step out of all reason is shortened.
        let turn = (x[2].hypot(x[3]) + x[5].abs()).max(1e-300);
        let short = (0.3 / turn).min(1.0);
        let x = x.map(|x| x * short);
        origin += x[0] * u + x[1] * v;
        axis = (axis + x[2] * u + x[3] * v).normalize();
        radius += x[4];
        half += x[5];
        if !(origin.is_finite() && radius.is_finite() && half.abs() < 1.55) {
            return None;
        }
        if x.iter().map(|x| x.abs()).sum::<f64>() <= 1e-12 * (1.0 + radius.abs()) {
            break;
        }
    }
    // The radius grows along the axis.
    if half < 0.0 {
        (axis, half) = (-axis, -half);
    }
    Some(Shape::Round {
        origin,
        axis,
        radius,
        half,
    })
}
