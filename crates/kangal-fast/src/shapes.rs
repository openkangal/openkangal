// SPDX-License-Identifier: AGPL-3.0-or-later
//! The main shapes of a set of fields (Sirovich 1987): the few directions that
//! have most of what the fields are, found from the small matrix of all their
//! products.

use crate::dense::{directions, dot};

/// Shapes weaker than this part of the strongest are rounding.
const ROUNDING: f64 = 1e-7;

/// Shapes of length 1, square to each other, the strongest first: so many
/// that what is left of all `fields` is not more than the part `left` of them
/// (by squares), and not more than `most`.
pub fn main_shapes(fields: &[Vec<f64>], left: f64, most: usize) -> Vec<Vec<f64>> {
    let products: Vec<Vec<f64>> = (fields.iter())
        .map(|a| fields.iter().map(|b| dot(a, b)).collect())
        .collect();
    let all = directions(products);
    let whole: f64 = all.iter().map(|d| d.0.max(0.0)).sum();
    let strongest = all.first().map_or(0.0, |d| d.0);
    let mut rest = whole;
    let mut out: Vec<Vec<f64>> = Vec::new();
    for (strength, parts) in all {
        let is_rounding = !(strength > ROUNDING * ROUNDING * strongest);
        if is_rounding || rest <= left * left * whole || out.len() >= most {
            break;
        }
        rest -= strength;
        let mut shape = vec![0.0; fields[0].len()];
        for (field, part) in fields.iter().zip(&parts) {
            shape
                .iter_mut()
                .zip(field)
                .for_each(|(s, f)| *s += part * f);
        }
        // Weak shapes come out of large sums: made square to the others.
        for _ in 0..2 {
            for o in &out {
                let along = dot(&shape, o);
                shape.iter_mut().zip(o).for_each(|(s, o)| *s -= along * o);
            }
            let size = dot(&shape, &shape).sqrt();
            shape.iter_mut().for_each(|s| *s /= size);
        }
        out.push(shape);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn three_fields_in_a_plane_have_two_shapes() {
        let (a, b) = ([1.0, 2.0, 0.0, 1.0], [0.0, 1.0, 1.0, -1.0]);
        let mix = |x: f64, y: f64| (a.iter().zip(&b)).map(|(a, b)| x * a + y * b).collect();
        let fields: Vec<Vec<f64>> = vec![mix(1.0, 0.0), mix(0.3, 2.0), mix(-1.0, 1.0)];
        let shapes = main_shapes(&fields, 0.0, 9);
        assert_eq!(shapes.len(), 2);
        assert!(dot(&shapes[0], &shapes[1]).abs() < 1e-14);
        for f in &fields {
            let own: f64 = shapes.iter().map(|s| dot(s, f).powi(2)).sum();
            assert!((own / dot(f, f) - 1.0).abs() < 1e-12);
        }
        assert_eq!(main_shapes(&fields, 0.99, 9).len(), 1);
    }
}
