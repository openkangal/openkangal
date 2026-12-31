// SPDX-License-Identifier: AGPL-3.0-or-later
//! Warmth over time while films change (docs/design/fast-models.md, "Another
//! flow"): the equations of the whole body in a few shapes that runs at the
//! ends of the films have. What was positive stays so: the small model cannot
//! run away. Models at two films must not be mixed instead: at a film between
//! them that is wrong by far.

use crate::dense::{dot, least_one, times};
use crate::largest;

/// A symmetric matrix of the whole body times a field.
pub type Operator<'a> = &'a dyn Fn(&[f64]) -> Vec<f64>;

pub struct Reduced {
    shapes: Vec<Vec<f64>>,
    store: Vec<Vec<f64>>,
    base: Vec<Vec<f64>>,
    films: Vec<Vec<Vec<f64>>>,
    heat: Vec<f64>,
}

impl Reduced {
    /// `store T' + (base + sum h films) T = heat p`, in `shapes` of length 1
    /// that are square to each other ([`crate::main_shapes`]).
    pub fn new(
        shapes: Vec<Vec<f64>>,
        store: Operator,
        base: Operator,
        films: &[Operator],
        heat: &[f64],
    ) -> Reduced {
        let small = |of: Operator| -> Vec<Vec<f64>> {
            let all: Vec<Vec<f64>> = shapes.iter().map(|s| of(s)).collect();
            let one = |a: &Vec<f64>| all.iter().map(|b| dot(a, b)).collect();
            shapes.iter().map(one).collect()
        };
        Reduced {
            store: small(store),
            base: small(base),
            films: films.iter().map(|f| small(*f)).collect(),
            heat: times(&shapes, heat),
            shapes,
        }
    }

    /// `K + C / h`, and the step or the settled state from it.
    fn solved(&self, films: &[f64], rate: f64, right: &[f64]) -> Option<Vec<f64>> {
        let n = self.heat.len();
        let entry = |r: usize, c: usize| {
            let own = self.films.iter().zip(films).map(|(m, h)| h * m[r][c]);
            self.base[r][c] + rate * self.store[r][c] + own.sum::<f64>()
        };
        let rows: Vec<Vec<f64>> = (0..n)
            .map(|r| (0..n).map(|c| entry(r, c)).collect())
            .collect();
        least_one(&rows, right)
    }

    /// Where it settles with these films and this power.
    pub fn settled(&self, films: &[f64], power: f64) -> Option<Vec<f64>> {
        let right: Vec<f64> = self.heat.iter().map(|b| b * power).collect();
        self.solved(films, 0.0, &right)
    }

    /// One step backwards in time (Euler) from the state `x`, with the films
    /// and the power at its end.
    pub fn step(&self, x: &[f64], h: f64, films: &[f64], power: f64) -> Option<Vec<f64>> {
        let held = times(&self.store, x);
        let right: Vec<f64> = (self.heat.iter().zip(held))
            .map(|(b, c)| b * power + c / h)
            .collect();
        self.solved(films, 1.0 / h, &right)
    }

    pub fn start(&self) -> Vec<f64> {
        vec![0.0; self.heat.len()]
    }

    /// The field of a state.
    pub fn field(&self, x: &[f64]) -> Vec<f64> {
        let places = self.shapes.first().map_or(0, Vec::len);
        let mut out = vec![0.0; places];
        for (s, x) in self.shapes.iter().zip(x) {
            out.iter_mut().zip(s).for_each(|(v, s)| *v += x * s);
        }
        out
    }

    /// The largest miss against `field`, as a part of its largest value.
    pub fn miss(&self, x: &[f64], field: &[f64]) -> f64 {
        let own = self.field(x);
        largest(own.iter().zip(field).map(|(a, b)| a - b)) / largest(field.iter().copied())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::main_shapes;

    const CELLS: usize = 40;
    /// 1 mm, 100 mm², a girth of 40 mm; W/(mm K) and J/(mm³ K).
    const THROUGH: f64 = 0.05 * 100.0;
    const STORE: f64 = 0.0025 * 100.0;

    fn stored(x: &[f64]) -> Vec<f64> {
        x.iter().map(|v| STORE * v).collect()
    }

    fn conducted(x: &[f64]) -> Vec<f64> {
        let mut out = vec![0.0; CELLS];
        for i in 1..CELLS {
            let flow = THROUGH * (x[i - 1] - x[i]);
            out[i - 1] += flow;
            out[i] -= flow;
        }
        out
    }

    fn cooled(x: &[f64]) -> Vec<f64> {
        let mut out: Vec<f64> = x.iter().map(|v| 40.0 * v).collect();
        out[CELLS - 1] += 100.0 * x[CELLS - 1];
        out
    }

    /// The bar itself is the model with a shape for each cell.
    fn whole() -> Reduced {
        let one = |r: usize| (0..CELLS).map(|c| f64::from(u8::from(r == c))).collect();
        small((0..CELLS).map(one).collect())
    }

    fn small(shapes: Vec<Vec<f64>>) -> Reduced {
        let mut heat = vec![0.0; CELLS];
        heat[0] = 1.0;
        Reduced::new(shapes, &stored, &conducted, &[&cooled], &heat)
    }

    fn run(m: &Reduced, film: f64, h: f64) -> Vec<Vec<f64>> {
        let mut x = m.start();
        let mut out = Vec::new();
        for _ in 0..60 {
            x = m.step(&x, h, &[film], 1.0).unwrap();
            out.push(m.field(&x));
        }
        out
    }

    #[test]
    fn a_film_between_the_taught_ones_is_foretold() {
        let bar = whole();
        let hot = |film: f64| bar.settled(&[film], 1.0).unwrap()[0];
        let known = [(1e-5, 61.529_82), (1e-4, 8.375_92), (1e-3, 2.140_52)];
        for (film, t) in known {
            assert!((hot(film) - t).abs() < 1e-5, "{}", hot(film));
        }
        let mut fields = Vec::new();
        for film in [1e-5, 1e-3] {
            fields.extend(run(&bar, film, 0.2));
            fields.extend(run(&bar, film, 20.0));
            fields.push(bar.settled(&[film], 1.0).unwrap());
        }
        for (count, error) in [(4, 1e-3), (8, 1e-6)] {
            let own = small(main_shapes(&fields, 0.0, count));
            let settled = own.settled(&[1e-4], 1.0).unwrap();
            assert!((own.field(&settled)[0] / hot(1e-4) - 1.0).abs() < error);
        }
        // A line between the two taught ones is 56 instead of 8.
        let line = hot(1e-5) + (hot(1e-3) - hot(1e-5)) * 9.0 / 99.0;
        assert!((line - 56.13).abs() < 0.01);
    }
}
