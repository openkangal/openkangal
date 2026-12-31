// SPDX-License-Identifier: AGPL-3.0-or-later
//! Shape functions, quadrature and stiffness of an element of any shape. The
//! tetrahedra keep to routines of their own, which are the faster ones; the
//! rest is in `shapes/`.

use crate::elements::Points;
use crate::shapes;
use crate::volume::{with_growth, Shared};
use kangal_field::solid::{self, Solid, MOST_NODES};
use kangal_field::{local_slopes, shape_values, ElementType, Mesh, TET_EDGES};

/// The element with the nodes `conn`.
pub(crate) fn solid_of(ty: ElementType, nodes: &[[f64; 3]], conn: &[u32]) -> Solid {
    Solid::new(ty, conn.iter().map(|n| nodes[*n as usize]))
}

/// Value carried by a face load.
#[derive(Clone, Copy)]
pub enum FaceValue {
    Traction([f64; 3]),
    /// Pressure against the outward normal.
    Pressure(f64),
}

/// Von Mises equivalent stress of a Voigt stress (`xx yy zz yz xz xy`).
pub fn von_mises(s: &[f64; 6]) -> f64 {
    let d1 = s[0] - s[1];
    let d2 = s[1] - s[2];
    let d3 = s[2] - s[0];
    (0.5 * (d1 * d1 + d2 * d2 + d3 * d3) + 3.0 * (s[3] * s[3] + s[4] * s[4] + s[5] * s[5])).sqrt()
}

/// Gauss-Legendre 3-point rule on `[0, 1]`.
fn gauss3() -> ([f64; 3], [f64; 3]) {
    let h = (3.0f64 / 5.0).sqrt() / 2.0;
    (
        [0.5 - h, 0.5, 0.5 + h],
        [5.0 / 18.0, 8.0 / 18.0, 5.0 / 18.0],
    )
}

/// Tet quadrature (collapsed 3x3x3 Gauss, exact to degree 3 after the
/// Jacobian of the collapse): points in `(r, s, t)` and weights summing to 1/6.
fn tet_rule() -> Vec<([f64; 3], f64)> {
    let (x, w) = gauss3();
    collapsed(&x, &w)
}

/// The points the stiffness of an element is summed at, bent ones too, and with
/// it all that has to balance it, as the forces of a strain without stress. A
/// brick with 20 nodes has 8, or 27 when it is `alone`; `elements::Points`
/// knows which are.
pub(crate) fn balance_rule(ty: ElementType, alone: bool) -> Vec<([f64; 3], f64)> {
    match ty {
        ElementType::Tet4 => vec![([0.25; 3], 1.0 / 6.0)],
        ElementType::Tet10 => tet_rule(),
        ElementType::Hex20 if !alone => solid::stiffness_rule(ElementType::Hex8),
        _ => solid::stiffness_rule(ty),
    }
}

/// Are all its edges straight, with the middle nodes in their middles?
pub(crate) fn is_straight(ty: ElementType, nodes: &[[f64; 3]], conn: &[u32]) -> bool {
    !ty.is_parabolic() || (0..ty.edges().len()).all(|k| straight(ty, nodes, conn, k))
}

/// The tet rule of a rule on `[0, 1]` in each collapsed direction.
pub(crate) fn collapsed(x: &[f64], w: &[f64]) -> Vec<([f64; 3], f64)> {
    let mut out = Vec::with_capacity(x.len().pow(3));
    for i in 0..x.len() {
        for j in 0..x.len() {
            for k in 0..x.len() {
                let (u, v, t) = (x[i], x[j], x[k]);
                let p = [u, v * (1.0 - u), t * (1.0 - u) * (1.0 - v)];
                out.push((p, w[i] * w[j] * w[k] * (1.0 - u) * (1.0 - u) * (1.0 - v)));
            }
        }
    }
    out
}

/// Shape-function values and derivatives w.r.t. `(r, s, t)` at `p`; 0 after the
/// last node.
pub(crate) fn shape(ty: ElementType, p: [f64; 3]) -> ([f64; MOST_NODES], [[f64; 3]; MOST_NODES]) {
    if !ty.is_tet() {
        let f = solid::functions(ty, p);
        return (f.n, f.slopes);
    }
    let l = [1.0 - p[0] - p[1] - p[2], p[0], p[1], p[2]];
    let (mut n, mut dn) = ([0.0; MOST_NODES], [[0.0; 3]; MOST_NODES]);
    n[..10].copy_from_slice(&shape_values(ty, &l));
    dn[..10].copy_from_slice(&local_slopes(ty, &l));
    (n, dn)
}

/// Global shape gradients `dN/dx` (n x 3) and `det J` at local point `p`.
pub(crate) fn gradients(
    ty: ElementType,
    nodes: &[[f64; 3]],
    conn: &[u32],
    p: [f64; 3],
) -> Option<([f64; MOST_NODES], [[f64; 3]; MOST_NODES], f64)> {
    let (n, dn) = shape(ty, p);
    let nn = conn.len();
    let mut j = [[0.0; 3]; 3];
    for a in 0..nn {
        let x = nodes[conn[a] as usize];
        for i in 0..3 {
            for k in 0..3 {
                j[i][k] += x[i] * dn[a][k];
            }
        }
    }
    let det = j[0][0] * (j[1][1] * j[2][2] - j[1][2] * j[2][1])
        - j[0][1] * (j[1][0] * j[2][2] - j[1][2] * j[2][0])
        + j[0][2] * (j[1][0] * j[2][1] - j[1][1] * j[2][0]);
    if det <= 0.0 || !det.is_finite() {
        return None;
    }
    let inv = [
        [
            (j[1][1] * j[2][2] - j[1][2] * j[2][1]) / det,
            (j[0][2] * j[2][1] - j[0][1] * j[2][2]) / det,
            (j[0][1] * j[1][2] - j[0][2] * j[1][1]) / det,
        ],
        [
            (j[1][2] * j[2][0] - j[1][0] * j[2][2]) / det,
            (j[0][0] * j[2][2] - j[0][2] * j[2][0]) / det,
            (j[0][2] * j[1][0] - j[0][0] * j[1][2]) / det,
        ],
        [
            (j[1][0] * j[2][1] - j[1][1] * j[2][0]) / det,
            (j[0][1] * j[2][0] - j[0][0] * j[2][1]) / det,
            (j[0][0] * j[1][1] - j[0][1] * j[1][0]) / det,
        ],
    ];
    // dN/dx_i = sum_k dN/dr_k * inv[k][i]
    let mut g = [[0.0; 3]; MOST_NODES];
    for a in 0..nn {
        for i in 0..3 {
            for k in 0..3 {
                g[a][i] += dn[a][k] * inv[k][i];
            }
        }
    }
    Some((n, g, det))
}

/// Is the middle node of edge `k` (of [`ElementType::edges`]) in the middle of
/// its straight edge?
pub(crate) fn straight(ty: ElementType, nodes: &[[f64; 3]], conn: &[u32], k: usize) -> bool {
    let (a, b) = ty.edges()[k];
    let [p, q, m] = [a, b, ty.corner_count() + k].map(|i| nodes[conn[i] as usize]);
    let (mut off, mut length) = (0.0, 0.0);
    for c in 0..3 {
        off += (m[c] - 0.5 * (p[c] + q[c])).powi(2);
        length += (q[c] - p[c]).powi(2);
    }
    off <= 1e-20 * length
}

/// Strain-displacement row block for node gradient `g`: 6 x 3.
fn b_block(g: [f64; 3]) -> [[f64; 3]; 6] {
    [
        [g[0], 0.0, 0.0],
        [0.0, g[1], 0.0],
        [0.0, 0.0, g[2]],
        [0.0, g[2], g[1]],
        [g[2], 0.0, g[0]],
        [g[1], g[0], 0.0],
    ]
}

/// The stiffness of each element of a mesh of one material with its nodes;
/// `None` for an element with a bad Jacobian.
pub fn stiffnesses<'a>(
    mesh: &'a Mesh,
    d: &'a [[f64; 6]; 6],
) -> impl Iterator<Item = (&'a [u32], Option<Vec<f64>>)> + 'a {
    let points = Points::of(mesh);
    mesh.elements().map(move |(e, ty, conn)| {
        (
            conn,
            stiffness_in(ty, &mesh.nodes, conn, d, points.alone(e)),
        )
    })
}

/// The points for a stiffness. The gradients of a straight parabolic
/// tetrahedron are linear, so four points give it exactly.
pub(crate) fn stiffness_rule(
    ty: ElementType,
    nodes: &[[f64; 3]],
    conn: &[u32],
    alone: bool,
) -> Vec<([f64; 3], f64)> {
    match ty {
        ElementType::Tet10 if (0..TET_EDGES.len()).all(|k| straight(ty, nodes, conn, k)) => {
            let near = 0.25 - 0.05f64.sqrt() / 2.0;
            let far = 1.0 - 3.0 * near;
            let points = [
                [near; 3],
                [far, near, near],
                [near, far, near],
                [near, near, far],
            ];
            points.map(|p| (p, 1.0 / 24.0)).to_vec()
        }
        _ => balance_rule(ty, alone),
    }
}

/// The three sums over a Voigt column `s` that go with the motions of a node
/// with shape gradient `g`: `Bᵀ s`.
pub(crate) fn gathered(g: &[f64; 3], s: &[f64; 6]) -> [f64; 3] {
    [
        g[0] * s[0] + g[2] * s[4] + g[1] * s[5],
        g[1] * s[1] + g[2] * s[3] + g[0] * s[5],
        g[2] * s[2] + g[1] * s[3] + g[0] * s[4],
    ]
}

/// [`gathered`] for node `a` of an element that may share its change of volume.
pub(crate) fn gathered_with(
    shared: Option<&Shared>,
    a: usize,
    g: &[f64; 3],
    s: &[f64; 6],
) -> [f64; 3] {
    let own = gathered(g, s);
    let Some(shared) = shared else { return own };
    let (more, sum) = (shared.lacking(a, g), s[0] + s[1] + s[2]);
    std::array::from_fn(|i| own[i] + sum * more[i])
}

/// Stiffness of an element by itself, row-major `(3n) x (3n)`. `None` for a bad
/// Jacobian. A parabolic tetrahedron that hardly changes its volume has one such
/// change (`volume.rs`).
pub fn stiffness(
    ty: ElementType,
    nodes: &[[f64; 3]],
    conn: &[u32],
    d: &[[f64; 6]; 6],
) -> Option<Vec<f64>> {
    stiffness_in(ty, nodes, conn, d, true)
}

/// The same of an element of a mesh; `alone` as in [`balance_rule`].
pub(crate) fn stiffness_in(
    ty: ElementType,
    nodes: &[[f64; 3]],
    conn: &[u32],
    d: &[[f64; 6]; 6],
    alone: bool,
) -> Option<Vec<f64>> {
    if let ElementType::Hex8 | ElementType::Wedge6 | ElementType::Pyramid5 = ty {
        return shapes::stiffness(&solid_of(ty, nodes, conn), d);
    }
    let nn = conn.len();
    let nd = 3 * nn;
    let mut ke = vec![0.0; nd * nd];
    let shared = Shared::of(ty, nodes, conn, d);
    let even = d.map(|row| row[0] + row[1] + row[2]);
    for (p, w) in stiffness_rule(ty, nodes, conn, alone) {
        let (_, g, det) = gradients(ty, nodes, conn, p)?;
        let f = w * det;
        for b in 0..nn {
            // The stresses of a unit motion of node `b` along each axis; `D`
            // is symmetric, so its rows serve as columns.
            let mut rows = d.each_ref().map(|row| gathered(&g[b], row));
            if let Some(shared) = &shared {
                let more = shared.lacking(b, &g[b]);
                for (row, even) in rows.iter_mut().zip(even) {
                    (0..3).for_each(|j| row[j] += even * more[j]);
                }
            }
            for j in 0..3 {
                let stress = rows.map(|r| f * r[j]);
                for a in 0..nn {
                    let force = gathered_with(shared.as_ref(), a, &g[a], &stress);
                    for (i, force) in force.into_iter().enumerate() {
                        ke[(3 * a + i) * nd + 3 * b + j] += force;
                    }
                }
            }
        }
    }
    Some(ke)
}

/// Strain (Voigt) at each node of an element with the elastic constants `d`, as
/// its stiffness sees it: how a brick with 8 nodes bends inside follows from them.
pub fn node_strains(
    ty: ElementType,
    nodes: &[[f64; 3]],
    conn: &[u32],
    d: &[[f64; 6]; 6],
    u: &[f64],
) -> Option<Vec<[f64; 6]>> {
    let places: Vec<_> = (0..conn.len()).map(|a| solid::node_place(ty, a)).collect();
    strains_at(ty, nodes, conn, d, u, &places)
}

/// The strain at some places of the element, as its stiffness takes it.
pub(crate) fn strains_at(
    ty: ElementType,
    nodes: &[[f64; 3]],
    conn: &[u32],
    d: &[[f64; 6]; 6],
    u: &[f64],
    places: &[[f64; 3]],
) -> Option<Vec<[f64; 6]>> {
    let nn = conn.len();
    if let ElementType::Hex8 | ElementType::Wedge6 | ElementType::Pyramid5 = ty {
        let at = |n: &u32| [0, 1, 2].map(|k| u[3 * *n as usize + k]);
        let own: Vec<[f64; 3]> = conn.iter().map(at).collect();
        return shapes::strains_at(&solid_of(ty, nodes, conn), d, &own, places);
    }
    let growth = Shared::of(ty, nodes, conn, d).map(|s| s.growth(conn, u));
    let mut out = Vec::with_capacity(places.len());
    for p in places {
        let (_, g, _) = gradients(ty, nodes, conn, *p)?;
        let mut eps = [0.0; 6];
        for b in 0..nn {
            let blk = b_block(g[b]);
            for r in 0..6 {
                for c in 0..3 {
                    eps[r] += blk[r][c] * u[3 * conn[b] as usize + c];
                }
            }
        }
        if let Some(growth) = growth {
            with_growth(&mut eps, growth);
        }
        out.push(eps);
    }
    Some(out)
}

/// Add the consistent nodal forces of a face load of local face `face`.
pub fn face_force(
    ty: ElementType,
    nodes: &[[f64; 3]],
    conn: &[u32],
    face: usize,
    value: FaceValue,
    f: &mut [f64],
) {
    let own = shapes::face_forces(&solid_of(ty, nodes, conn), face, value);
    for (n, force) in conn.iter().zip(own.into_iter().flatten()) {
        let at = 3 * *n as usize;
        (0..3).for_each(|k| f[at + k] += force[k]);
    }
}
