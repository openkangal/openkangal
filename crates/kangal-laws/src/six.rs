// SPDX-License-Identifier: AGPL-3.0-or-later
//! Stresses and strains as six numbers, `xx yy zz yz xz xy`, and their
//! matrices. Strains carry engineering shear, so a slope maps the one to the
//! other without factors.

pub type Six = [f64; 6];
pub type Matrix = [[f64; 6]; 6];

/// How often each number of a stress stands in its matrix.
const TIMES: Six = [1.0, 1.0, 1.0, 2.0, 2.0, 2.0];

/// The change of volume of a strain, three times the mean of a stress.
pub fn trace(v: &Six) -> f64 {
    v[0] + v[1] + v[2]
}

/// `a : b` of two stresses.
pub fn double(a: &Six, b: &Six) -> f64 {
    (0..6).map(|k| TIMES[k] * a[k] * b[k]).sum()
}

/// The equivalent stress after von Mises of a stress without its mean.
pub fn equivalent(deviator: &Six) -> f64 {
    (1.5 * double(deviator, deviator)).sqrt()
}

/// The mean stress over the equivalent one, and how far the shape is from
/// shear: 1 pulled one way, 0 sheared, -1 pressed one way. `None` without a
/// shape.
pub fn state(stress: &Six, mean: f64) -> Option<[f64; 2]> {
    let own = trace(stress) / 3.0;
    let shape: Six = std::array::from_fn(|k| if k < 3 { stress[k] - own } else { stress[k] });
    let q = equivalent(&shape);
    if !(q > 0.0) {
        return None;
    }
    let [a, b, c, bc, ac, ab] = shape;
    let third = a * (b * c - bc * bc) - ab * (ab * c - bc * ac) + ac * (ab * bc - b * ac);
    let turned = (13.5 * third / (q * q * q)).clamp(-1.0, 1.0);
    Some([mean / q, 1.0 - 2.0 / std::f64::consts::PI * turned.acos()])
}

/// The work of a stress on a strain.
pub fn work(stress: &Six, strain: &Six) -> f64 {
    stress.iter().zip(strain).map(|(s, e)| s * e).sum()
}

/// `2 shear` times the strain without its mean part, as a stress.
pub fn shape(strain: &Six, shear: f64) -> Six {
    let mean = trace(strain) / 3.0;
    std::array::from_fn(|k| match k < 3 {
        true => 2.0 * shear * (strain[k] - mean),
        false => shear * strain[k],
    })
}

/// A direction of flow, a stress, as a strain.
pub fn as_strain(direction: &Six) -> Six {
    std::array::from_fn(|k| TIMES[k] * direction[k])
}

pub fn times(m: &Matrix, v: &Six) -> Six {
    m.map(|row| work(&row, v))
}

/// Adds `factor a bᵀ`.
pub fn add_outer(m: &mut Matrix, factor: f64, a: &Six, b: &Six) {
    for (row, a) in m.iter_mut().zip(a) {
        row.iter_mut()
            .zip(b)
            .for_each(|(v, b)| *v += factor * a * b);
    }
}

/// `bulk 1 1ᵀ + 2 shear Pd`: the stiffness of a body alike in all directions.
pub fn elastic(shear: f64, bulk: f64) -> Matrix {
    std::array::from_fn(|i| {
        std::array::from_fn(|j| match (i < 3, j < 3) {
            (true, true) => bulk + shear * if i == j { 4.0 / 3.0 } else { -2.0 / 3.0 },
            _ if i == j => shear,
            _ => 0.0,
        })
    })
}

/// The mean of a matrix and its mirror.
pub fn symmetric(m: &Matrix) -> Matrix {
    std::array::from_fn(|i| std::array::from_fn(|j| 0.5 * (m[i][j] + m[j][i])))
}

/// The inverse, by elimination with the largest pivot; `None` when there is
/// none.
pub fn inverse(m: &Matrix) -> Option<Matrix> {
    let mut a = *m;
    let mut out: Matrix = std::array::from_fn(|i| std::array::from_fn(|j| f64::from(i == j)));
    for c in 0..6 {
        let pivot = (c..6).max_by(|p, q| a[*p][c].abs().total_cmp(&a[*q][c].abs()))?;
        a.swap(c, pivot);
        out.swap(c, pivot);
        let by = a[c][c];
        if by == 0.0 || !by.is_finite() {
            return None;
        }
        a[c].iter_mut().chain(&mut out[c]).for_each(|v| *v /= by);
        let (own, beside) = (a[c], out[c]);
        for r in (0..6).filter(|r| *r != c) {
            let part = a[r][c];
            for k in 0..6 {
                a[r][k] -= part * own[k];
                out[r][k] -= part * beside[k];
            }
        }
    }
    Some(out)
}
