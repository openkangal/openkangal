// SPDX-License-Identifier: AGPL-3.0-or-later
//! Integration points of the elements of every shape and of their faces.

use super::Local;
use crate::tet::{DEGREE_1, DEGREE_2, DEGREE_5, TRIANGLE};
use crate::{Bary, ElementType};

/// Gauss points from -1 to 1 with their weights, exact to the degree 3, 5, 7.
const GAUSS_2: [(f64, f64); 2] = {
    const X: f64 = 0.577_350_269_189_625_8;
    [(-X, 1.0), (X, 1.0)]
};
const GAUSS_3: [(f64, f64); 3] = {
    const X: f64 = 0.774_596_669_241_483_4;
    [(-X, 5.0 / 9.0), (0.0, 8.0 / 9.0), (X, 5.0 / 9.0)]
};
const GAUSS_4: [(f64, f64); 4] = {
    const X1: f64 = 0.339_981_043_584_856_3;
    const X2: f64 = 0.861_136_311_594_052_6;
    const W1: f64 = 0.652_145_154_862_546_1;
    const W2: f64 = 0.347_854_845_137_453_8;
    [(-X2, W2), (-X1, W1), (X1, W1), (X2, W2)]
};

type Line = [(f64, f64)];

/// The points of a product of slopes: of a stiffness or of heat conducted.
/// They give the volume of an element with bent faces exactly, and with it
/// what a constant stress needs to balance. The weights add up to the volume
/// in local coordinates.
pub fn stiffness_rule(ty: ElementType) -> Vec<(Local, f64)> {
    match ty {
        ElementType::Tet4 => tetrahedron(&DEGREE_1),
        ElementType::Tet10 => tetrahedron(&DEGREE_5),
        ElementType::Hex8 => brick(&GAUSS_2),
        ElementType::Hex20 => brick(&GAUSS_3),
        ElementType::Wedge6 => wedge(&face_triangle(false), &GAUSS_2),
        ElementType::Wedge15 => wedge(&face_triangle(true), &GAUSS_3),
        ElementType::Pyramid5 => pyramid(&GAUSS_2, &GAUSS_2),
        ElementType::Pyramid13 => pyramid(&GAUSS_3, &GAUSS_3),
    }
}

/// The points of a product of two shape functions: of a mass or of heat
/// stored. Exact where opposite faces are parallel and edges straight.
pub fn product_rule(ty: ElementType) -> Vec<(Local, f64)> {
    match ty {
        ElementType::Tet4 => tetrahedron(&DEGREE_2),
        ElementType::Tet10 => tetrahedron(&DEGREE_5),
        ElementType::Hex8 => brick(&GAUSS_3),
        ElementType::Hex20 => brick(&GAUSS_4),
        ElementType::Wedge6 => wedge(&face_triangle(true), &GAUSS_3),
        ElementType::Wedge15 => wedge(&triangle_of(&GAUSS_4), &GAUSS_4),
        ElementType::Pyramid5 => pyramid(&GAUSS_3, &GAUSS_3),
        ElementType::Pyramid13 => pyramid(&GAUSS_4, &GAUSS_4),
    }
}

fn tetrahedron(rule: &[(Bary, f64)]) -> Vec<(Local, f64)> {
    let local = |(l, w): &(Bary, f64)| ([l[1], l[2], l[3]], w / 6.0);
    rule.iter().map(local).collect()
}

fn brick(line: &Line) -> Vec<(Local, f64)> {
    let mut out = Vec::with_capacity(line.len().pow(3));
    for &(t, wt) in line {
        for ([r, s], w) in square(line) {
            out.push(([r, s, t], w * wt));
        }
    }
    out
}

fn wedge(triangle: &[([f64; 2], f64)], line: &Line) -> Vec<(Local, f64)> {
    let mut out = Vec::with_capacity(triangle.len() * line.len());
    for &(t, wt) in line {
        for &([r, s], w) in triangle {
            out.push(([r, s, t], w * wt));
        }
    }
    out
}

/// The points of a brick drawn together towards the top.
fn pyramid(across: &Line, up: &Line) -> Vec<(Local, f64)> {
    let mut out = Vec::with_capacity(across.len().pow(2) * up.len());
    for &(z, wz) in up {
        let t = 0.5 * (1.0 + z);
        let q = 1.0 - t;
        for ([x, y], w) in square(across) {
            out.push(([q * x, q * y, t], 0.5 * wz * w * q * q));
        }
    }
    out
}

fn square(line: &Line) -> Vec<([f64; 2], f64)> {
    let mut out = Vec::with_capacity(line.len().pow(2));
    for &(y, wy) in line {
        for &(x, wx) in line {
            out.push(([x, y], wx * wy));
        }
    }
    out
}

/// The points of a square drawn together to a triangle.
fn triangle_of(line: &Line) -> Vec<([f64; 2], f64)> {
    let drawn = |([x, y], w): ([f64; 2], f64)| {
        let r = 0.5 * (1.0 + x);
        let s = 0.5 * (1.0 + y) * (1.0 - r);
        ([r, s], 0.25 * w * (1.0 - r))
    };
    square(line).into_iter().map(drawn).collect()
}

/// The points on a triangle `u, v >= 0`, `u + v <= 1`; the weights add up to
/// a half.
pub(super) fn face_triangle(parabolic: bool) -> Vec<([f64; 2], f64)> {
    if parabolic {
        let half = |(l, w): &(Local, f64)| ([l[1], l[2]], 0.5 * w);
        return TRIANGLE.iter().map(half).collect();
    }
    const A: f64 = 1.0 / 6.0;
    const B: f64 = 2.0 / 3.0;
    [[A, A], [B, A], [A, B]].map(|p| (p, A)).to_vec()
}

/// The points on a square from -1 to 1; the weights add up to 4.
pub(super) fn face_square(parabolic: bool) -> Vec<([f64; 2], f64)> {
    if parabolic {
        square(&GAUSS_3)
    } else {
        square(&GAUSS_2)
    }
}
