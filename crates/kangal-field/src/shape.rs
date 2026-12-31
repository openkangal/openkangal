// SPDX-License-Identifier: AGPL-3.0-or-later
//! Geometry of one tetrahedron in barycentric coordinates: shape functions,
//! position, its inverse, integration points and bounds, straight or curved;
//! and the volumes of a mesh of any shapes.
//! See docs/design/field-exchange.md.

use crate::solid::{functions, Solid};
use crate::{cross, dot, sub, ElementType, Mesh, TET_EDGES};

/// Barycentric coordinates `L0..L3` of a tetrahedron; they add up to one.
pub type Bary = [f64; 4];

/// Shape function of each node at `l`. A linear tetrahedron fills the first
/// four entries only.
pub fn shape_values(ty: ElementType, l: &Bary) -> [f64; 10] {
    let mut n = [0.0; 10];
    if ty == ElementType::Tet10 {
        for (n, l) in n.iter_mut().zip(l) {
            *n = l * (2.0 * l - 1.0);
        }
        for (k, &(a, b)) in TET_EDGES.iter().enumerate() {
            n[4 + k] = 4.0 * l[a] * l[b];
        }
    } else {
        n[..4].copy_from_slice(l);
    }
    n
}

/// How the shape function of each node changes with each of the coordinates
/// `L0..L3` at `l`, as if they were independent. The derivatives by the local
/// coordinates `L1..L3`, `L0` being one minus the others, are the differences
/// to the first column ([`local_slopes`]).
pub fn shape_slopes(ty: ElementType, l: &Bary) -> [[f64; 4]; 10] {
    let mut d = [[0.0; 4]; 10];
    if ty == ElementType::Tet10 {
        for i in 0..4 {
            d[i][i] = 4.0 * l[i] - 1.0;
        }
        for (k, &(a, b)) in TET_EDGES.iter().enumerate() {
            d[4 + k][a] = 4.0 * l[b];
            d[4 + k][b] = 4.0 * l[a];
        }
    } else {
        for (i, d) in d.iter_mut().enumerate().take(4) {
            d[i] = 1.0;
        }
    }
    d
}

/// The derivatives of the shape functions by `L1`, `L2` and `L3`, with `L0`
/// one minus the others.
pub fn local_slopes(ty: ElementType, l: &Bary) -> [[f64; 3]; 10] {
    shape_slopes(ty, l).map(|d| [d[1] - d[0], d[2] - d[0], d[3] - d[0]])
}

/// Axis-aligned box.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Aabb {
    pub lo: [f64; 3],
    pub hi: [f64; 3],
}

impl Aabb {
    pub const EMPTY: Aabb = Aabb {
        lo: [f64::INFINITY; 3],
        hi: [f64::NEG_INFINITY; 3],
    };

    pub fn add(&mut self, p: [f64; 3]) {
        for (k, v) in p.into_iter().enumerate() {
            self.lo[k] = self.lo[k].min(v);
            self.hi[k] = self.hi[k].max(v);
        }
    }

    pub fn join(&mut self, b: &Aabb) {
        self.add(b.lo);
        self.add(b.hi);
    }

    pub fn contains(&self, p: [f64; 3], pad: f64) -> bool {
        (0..3).all(|k| p[k] >= self.lo[k] - pad && p[k] <= self.hi[k] + pad)
    }

    /// Squared distance from `p`, zero inside.
    pub fn distance2(&self, p: [f64; 3]) -> f64 {
        (0..3)
            .map(|k| (self.lo[k] - p[k]).max(p[k] - self.hi[k]).max(0.0))
            .map(|d| d * d)
            .sum()
    }

    pub fn diagonal(&self) -> f64 {
        length(sub(self.hi, self.lo))
    }
}

pub(crate) fn length(a: [f64; 3]) -> f64 {
    dot(a, a).sqrt()
}

pub(crate) fn midpoint(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [
        0.5 * (a[0] + b[0]),
        0.5 * (a[1] + b[1]),
        0.5 * (a[2] + b[2]),
    ]
}

/// Middle control point of the quadratic curve through `a`, `mid`, `b`. A
/// quadratic edge, face or element lies in the hull of its control points.
pub(crate) fn control_point(a: [f64; 3], b: [f64; 3], mid: [f64; 3]) -> [f64; 3] {
    std::array::from_fn(|k| 2.0 * mid[k] - 0.5 * (a[k] + b[k]))
}

/// One tetrahedron with its node positions.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Tet {
    ty: ElementType,
    pub x: [[f64; 3]; 10],
    /// Every middle node sits at the middle of its edge.
    straight: bool,
}

impl Tet {
    /// The element with node ids `conn` of type `ty` (Tet4 or Tet10).
    pub fn new(mesh: &Mesh, ty: ElementType, conn: &[u32]) -> Tet {
        let mut x = [[0.0; 3]; 10];
        for (p, &n) in x.iter_mut().zip(conn) {
            *p = mesh.nodes[n as usize];
        }
        let straight = ty != ElementType::Tet10
            || TET_EDGES.iter().enumerate().all(|(k, &(a, b))| {
                length(sub(x[4 + k], midpoint(x[a], x[b]))) <= 1e-10 * length(sub(x[a], x[b]))
            });
        Tet { ty, x, straight }
    }

    pub fn position(&self, l: &Bary) -> [f64; 3] {
        let n = shape_values(self.ty, l);
        let mut p = [0.0; 3];
        for (w, x) in n.iter().zip(&self.x).take(self.ty.node_count()) {
            for (p, x) in p.iter_mut().zip(x) {
                *p += w * x;
            }
        }
        p
    }

    /// Derivatives of the position along `L1`, `L2`, `L3`, with
    /// `L0 = 1 - L1 - L2 - L3`.
    fn tangents(&self, l: &Bary) -> [[f64; 3]; 3] {
        let mut d = [[0.0; 3]; 4];
        if self.ty == ElementType::Tet10 {
            for i in 0..4 {
                for (dk, xk) in d[i].iter_mut().zip(self.x[i]) {
                    *dk = (4.0 * l[i] - 1.0) * xk;
                }
            }
            for (e, &(a, b)) in TET_EDGES.iter().enumerate() {
                for (k, x) in self.x[4 + e].iter().enumerate() {
                    d[a][k] += 4.0 * l[b] * x;
                    d[b][k] += 4.0 * l[a] * x;
                }
            }
        } else {
            d.copy_from_slice(&self.x[..4]);
        }
        [sub(d[1], d[0]), sub(d[2], d[0]), sub(d[3], d[0])]
    }

    /// Jacobian determinant at `l`: six times the volume when straight.
    pub fn jacobian(&self, l: &Bary) -> f64 {
        let t = self.tangents(l);
        dot(t[0], cross(t[1], t[2]))
    }

    /// Barycentric coordinates of `p` in the flat tetrahedron of the corners.
    fn invert_corners(&self, p: [f64; 3]) -> Option<Bary> {
        let t = [
            sub(self.x[1], self.x[0]),
            sub(self.x[2], self.x[0]),
            sub(self.x[3], self.x[0]),
        ];
        solve3(&t, sub(p, self.x[0])).map(|d| [1.0 - d[0] - d[1] - d[2], d[0], d[1], d[2]])
    }

    /// Barycentric coordinates of the position `p`, inside or outside the
    /// element; `None` when the iteration on a curved element finds none.
    pub fn invert(&self, p: [f64; 3]) -> Option<Bary> {
        let flat = self.invert_corners(p)?;
        if self.straight {
            return Some(flat);
        }
        self.newton(p, flat).or_else(|| self.newton(p, [0.25; 4]))
    }

    fn newton(&self, p: [f64; 3], mut l: Bary) -> Option<Bary> {
        let size = self.bounds().diagonal();
        for _ in 0..40 {
            let r = sub(p, self.position(&l));
            if length(r) <= 1e-14 * size {
                return Some(l);
            }
            let d = solve3(&self.tangents(&l), r)?;
            for k in 0..3 {
                l[k + 1] += d[k];
            }
            l[0] = 1.0 - l[1] - l[2] - l[3];
            if l.iter().any(|v| !v.is_finite() || v.abs() > 1e3) {
                return None;
            }
            if d.iter().all(|v| v.abs() <= 1e-14) {
                break;
            }
        }
        (length(sub(p, self.position(&l))) <= 1e-10 * size).then_some(l)
    }

    /// A box that holds the whole element, curved faces included.
    pub fn bounds(&self) -> Aabb {
        let mut b = Aabb::EMPTY;
        for p in &self.x[..4] {
            b.add(*p);
        }
        if self.ty == ElementType::Tet10 {
            for (k, &(i, j)) in TET_EDGES.iter().enumerate() {
                b.add(control_point(self.x[i], self.x[j], self.x[4 + k]));
            }
        }
        b
    }

    /// Integration points with their share of the volume. Exact for a
    /// quadratic function on a straight and on a curved element.
    pub fn rule(&self) -> Vec<(Bary, f64)> {
        if self.straight {
            let w = self.jacobian(&[0.25; 4]) / 24.0;
            return INNER.iter().map(|&l| (l, w)).collect();
        }
        // Gauss points of a cube collapsed onto the tetrahedron, degree 5:
        // a quadratic function times the cubic Jacobian.
        let mut out = Vec::with_capacity(64);
        for (u, wu) in GAUSS4 {
            for (v, wv) in GAUSS4 {
                for (w, ww) in GAUSS4 {
                    let l1 = u;
                    let l2 = v * (1.0 - u);
                    let l3 = w * (1.0 - u) * (1.0 - v);
                    let l = [1.0 - l1 - l2 - l3, l1, l2, l3];
                    let collapse = (1.0 - u) * (1.0 - u) * (1.0 - v);
                    out.push((l, wu * wv * ww * collapse * self.jacobian(&l)));
                }
            }
        }
        out
    }
}

/// Four-point rule of degree 2 on the tetrahedron, equal weights.
pub(crate) const INNER: [Bary; 4] = {
    const A: f64 = 0.138_196_601_125_010_5;
    const B: f64 = 1.0 - 3.0 * A;
    [[B, A, A, A], [A, B, A, A], [A, A, B, A], [A, A, A, B]]
};

/// Four-point Gauss rule on `0..1`.
const GAUSS4: [(f64, f64); 4] = {
    const X1: f64 = 0.339_981_043_584_856_3;
    const X2: f64 = 0.861_136_311_594_052_6;
    const W1: f64 = 0.652_145_154_862_546_1;
    const W2: f64 = 0.347_854_845_137_453_8;
    [
        (0.5 - 0.5 * X2, 0.5 * W2),
        (0.5 - 0.5 * X1, 0.5 * W1),
        (0.5 + 0.5 * X1, 0.5 * W1),
        (0.5 + 0.5 * X2, 0.5 * W2),
    ]
};

/// Solve `d0*t[0] + d1*t[1] + d2*t[2] = r`.
pub(crate) fn solve3(t: &[[f64; 3]; 3], r: [f64; 3]) -> Option<[f64; 3]> {
    let c = cross(t[1], t[2]);
    let det = dot(t[0], c);
    if det == 0.0 || !det.is_finite() {
        return None;
    }
    Some([
        dot(r, c) / det,
        dot(t[0], cross(r, t[2])) / det,
        dot(t[0], cross(t[1], r)) / det,
    ])
}

/// Places in an element with their share of its volume: enough for the mean of
/// a field.
pub(crate) fn volume_points(mesh: &Mesh, ty: ElementType, conn: &[u32]) -> Vec<([f64; 3], f64)> {
    if ty.is_tet() {
        let tet = Tet::new(mesh, ty, conn);
        let rule = tet.rule().into_iter();
        return rule.map(|(l, w)| (tet.position(&l), w)).collect();
    }
    let solid = Solid::of(mesh, ty, conn);
    let rule = solid.volume_points().into_iter();
    rule.map(|(p, w)| (solid.place(p), w)).collect()
}

/// Volume of every element, over all blocks in order.
pub fn element_volumes(mesh: &Mesh) -> Vec<f64> {
    let of = |(_, ty, conn): (usize, ElementType, &[u32])| {
        if ty.is_tet() {
            let rule = Tet::new(mesh, ty, conn).rule();
            rule.iter().map(|r| r.1).sum::<f64>()
        } else {
            Solid::of(mesh, ty, conn).volume()
        }
    };
    mesh.elements().map(of).collect()
}

/// Integral of each node's shape function over the mesh. The integral of a
/// node field is the sum of its values times these. On parabolic elements the
/// share of a corner is negative.
pub fn node_volumes(mesh: &Mesh) -> Vec<f64> {
    let mut out = vec![0.0; mesh.nodes.len()];
    for (_, ty, conn) in mesh.elements() {
        if ty.is_tet() {
            for (l, w) in Tet::new(mesh, ty, conn).rule() {
                for (&n, s) in conn.iter().zip(shape_values(ty, &l)) {
                    out[n as usize] += w * s;
                }
            }
            continue;
        }
        for (p, w) in Solid::of(mesh, ty, conn).volume_points() {
            for (&n, s) in conn.iter().zip(functions(ty, p).n) {
                out[n as usize] += w * s;
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The slopes against small steps of the values, and what they add up to.
    #[test]
    fn slopes_are_those_of_the_values() {
        let l = [0.2, 0.3, 0.1, 0.4];
        for ty in [ElementType::Tet4, ElementType::Tet10] {
            let slopes = local_slopes(ty, &l);
            for k in 0..3 {
                let step = 1e-6;
                let moved = |by: f64| {
                    let mut l = l;
                    l[0] -= by;
                    l[k + 1] += by;
                    shape_values(ty, &l)
                };
                let (up, down) = (moved(step), moved(-step));
                for (a, slope) in slopes.iter().enumerate() {
                    let want = (up[a] - down[a]) / (2.0 * step);
                    assert!((slope[k] - want).abs() < 1e-8, "{ty:?} {a} {k}");
                }
                let sum: f64 = slopes.iter().map(|s| s[k]).sum();
                assert!(sum.abs() < 1e-12, "{sum}");
            }
        }
    }
}
