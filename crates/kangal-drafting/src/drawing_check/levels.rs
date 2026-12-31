// SPDX-License-Identifier: AGPL-3.0-or-later
//! Which places along one direction a set of sizes fixes (docs/design/
//! shop-notes.md, "What has no size"). Every size is an equation between
//! places: a length is one place less another, a middle is half of two. What
//! the equations leave open has no size; one that follows from the others is
//! given twice.

/// Below this a number of the elimination is none; the coefficients are whole
/// numbers and halves.
const NONE: f64 = 1e-9;

struct Row {
    a: Vec<f64>,
    v: f64,
    /// Which sizes it was made of, and how often.
    of: Vec<(usize, f64)>,
    lead: usize,
}

/// The equations so far.
#[derive(Default)]
pub(super) struct Equations {
    rows: Vec<Row>,
}

/// What became of a new equation.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Added {
    /// It fixes something new.
    New,
    /// It follows from the sizes named, itself among them: by how much it is
    /// off what they say.
    Known { with: Vec<usize>, off: f64 },
}

impl Equations {
    fn reduced(&self, places: usize, terms: &[(usize, f64)], v: f64) -> Row {
        let mut a = vec![0.0; places];
        for (i, c) in terms {
            a[*i] += c;
        }
        let mut row = Row {
            a,
            v,
            of: Vec::new(),
            lead: 0,
        };
        for r in &self.rows {
            let k = row.a[r.lead] / r.a[r.lead];
            if k.abs() < NONE {
                continue;
            }
            for (x, y) in row.a.iter_mut().zip(&r.a) {
                *x -= k * y;
            }
            row.v -= k * r.v;
            for (size, times) in &r.of {
                match row.of.iter_mut().find(|(s, _)| s == size) {
                    Some((_, t)) => *t -= k * times,
                    None => row.of.push((*size, -k * times)),
                }
            }
        }
        row
    }

    fn lead(a: &[f64]) -> Option<usize> {
        let most = a
            .iter()
            .enumerate()
            .max_by(|x, y| x.1.abs().total_cmp(&y.1.abs()));
        most.filter(|(_, v)| v.abs() > NONE).map(|(i, _)| i)
    }

    /// Adds `terms` = `v` over `places` places. `size`: the number of the size
    /// that says so; `None`: it is so by the shape itself.
    pub fn add(
        &mut self,
        places: usize,
        size: Option<usize>,
        terms: &[(usize, f64)],
        v: f64,
    ) -> Added {
        let mut row = self.reduced(places, terms, v);
        row.of.extend(size.map(|s| (s, 1.0)));
        let Some(lead) = Self::lead(&row.a) else {
            let mut with: Vec<usize> = Vec::new();
            for (s, times) in &row.of {
                if times.abs() > NONE && !with.contains(s) {
                    with.push(*s);
                }
            }
            return Added::Known { with, off: row.v };
        };
        row.lead = lead;
        self.rows.push(row);
        Added::New
    }

    /// Do the equations say how far place `b` is from place `a`?
    pub fn joins(&self, places: usize, a: usize, b: usize) -> bool {
        let row = self.reduced(places, &[(a, -1.0), (b, 1.0)], 0.0);
        a == b || Self::lead(&row.a).is_none()
    }

    /// The places no equation ties to `from`, each tied as soon as it is
    /// found, so that one size missing is one place.
    pub fn open(mut self, places: usize, from: usize) -> Vec<usize> {
        let mut out = Vec::new();
        for b in 0..places {
            if !self.joins(places, from, b) {
                self.add(places, None, &[(from, -1.0), (b, 1.0)], 0.0);
                out.push(b);
            }
        }
        out
    }

    /// The place most others are tied to.
    pub fn hub(&self, places: usize) -> usize {
        // Places that share an equation are of one group.
        let mut group: Vec<usize> = (0..places).collect();
        for r in &self.rows {
            let of: Vec<usize> = (0..places).filter(|i| r.a[*i].abs() > NONE).collect();
            let Some(to) = of.first().map(|i| group[*i]) else {
                continue;
            };
            let old: Vec<usize> = of.iter().map(|i| group[*i]).collect();
            for g in &mut group {
                if old.contains(g) {
                    *g = to;
                }
            }
        }
        let size = |i: &usize| group.iter().filter(|g| **g == group[*i]).count();
        // The first of the largest group.
        let best = (0..places).rev().max_by_key(size);
        best.unwrap_or(0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn length(a: usize, b: usize) -> [(usize, f64); 2] {
        [(a, -1.0), (b, 1.0)]
    }

    /// Places 0, 20, 50, 80.
    #[test]
    fn one_place_without_a_size_and_a_closed_chain() {
        let mut e = Equations::default();
        assert_eq!(e.add(4, Some(0), &length(0, 1), 20.0), Added::New);
        assert_eq!(e.add(4, Some(1), &length(0, 3), 80.0), Added::New);
        let hub = e.hub(4);
        assert_eq!((hub, e.open(4, hub)), (0, vec![2]));
        for (last, off) in [(30.0, 0.0), (31.0, 1.0)] {
            let mut e = Equations::default();
            e.add(4, Some(0), &length(0, 1), 20.0);
            e.add(4, Some(1), &length(0, 3), 80.0);
            assert_eq!(e.add(4, Some(2), &length(1, 2), 30.0), Added::New);
            let Added::Known { mut with, off: got } = e.add(4, Some(3), &length(2, 3), last) else {
                panic!("a chain that closes")
            };
            with.sort_unstable();
            assert_eq!(with, [0, 1, 2, 3]);
            assert!((got - off).abs() < 1e-9);
            assert!(e.open(4, 0).is_empty());
        }
    }

    /// Left, right, the axis and a hole beside it: the width, the axis in the
    /// middle, the hole from the axis.
    #[test]
    fn a_middle_ties_three_places() {
        let middle = [(0, 0.5), (1, 0.5), (2, -1.0)];
        let mut e = Equations::default();
        e.add(4, None, &middle, 0.0);
        e.add(4, Some(0), &length(0, 1), 60.0);
        assert_eq!(e.hub(4), 0);
        e.add(4, Some(1), &length(2, 3), 12.0);
        assert!(e.open(4, 0).is_empty());
        let mut e = Equations::default();
        e.add(4, None, &middle, 0.0);
        e.add(4, Some(0), &length(0, 1), 60.0);
        assert_eq!(e.open(4, 0), [3]);
    }

    #[test]
    fn the_same_length_twice_names_both() {
        let mut e = Equations::default();
        e.add(2, Some(4), &length(0, 1), 20.0);
        let twice = Added::Known {
            with: vec![4, 7],
            off: 0.0,
        };
        assert_eq!(e.add(2, Some(7), &length(1, 0), -20.0), twice);
    }
}
