// SPDX-License-Identifier: AGPL-3.0-or-later
//! A part of the corners of the ranges (Box, Hunter and Hunter, "Statistics
//! for Experimenters"; NIST/SEMATECH e-Handbook of Statistical Methods,
//! 5.3.3.4): the first inputs take every corner, each further one goes along
//! with a product of them. The shortest product that never changes, the
//! resolution, says what cannot be told apart.

/// Corners of some inputs: the first `free` ones take each, the others are
/// products of them.
pub(super) struct Part {
    pub free: usize,
    /// For each further input the free ones it is the product of, as bits.
    made: Vec<usize>,
    /// The length of the shortest product that never changes; none: these
    /// are all corners.
    pub resolution: Option<usize>,
}

fn bits(v: usize) -> usize {
    v.count_ones() as usize
}

/// `count` products over `free` inputs so that no product of inputs shorter
/// than `resolution` stays the same: each candidate is taken when it keeps
/// that.
fn products(candidates: &[usize], count: usize, resolution: usize) -> Option<Vec<usize>> {
    let mut out = Vec::new();
    // Every product of those taken: its free inputs, and how many further
    // ones are in it.
    let mut all = vec![(0, 0)];
    for own in candidates {
        if out.len() == count {
            break;
        }
        let with: Vec<(usize, usize)> = all.iter().map(|(b, n)| (b ^ own, n + 1)).collect();
        if with.iter().all(|(b, n)| bits(*b) + n >= resolution) {
            out.push(*own);
            all.extend(with);
        }
    }
    (out.len() == count).then_some(out)
}

impl Part {
    /// The best part of the corners of `inputs` with 2 to the power of `free`
    /// runs; none: so few cannot tell the inputs apart.
    pub fn of(inputs: usize, free: usize) -> Option<Part> {
        if free >= inputs {
            return Some(Part {
                free: inputs,
                made: Vec::new(),
                resolution: None,
            });
        }
        let mut rising: Vec<usize> = (1..1usize << free).filter(|b| bits(*b) > 1).collect();
        let plain = rising.clone();
        rising.sort_by_key(|b| bits(*b));
        let mut falling = plain.clone();
        falling.sort_by_key(|b| std::cmp::Reverse(bits(*b)));
        (3..=inputs).rev().find_map(|resolution| {
            let mut orders = [&falling, &plain, &rising].into_iter();
            let made = orders.find_map(|o| products(o, inputs - free, resolution))?;
            Some(Part {
                free,
                made,
                resolution: Some(resolution),
            })
        })
    }

    /// The ends of all inputs, 0 or 1, of each run.
    pub fn runs(&self) -> Vec<Vec<f64>> {
        let run = |n: usize| {
            let own = (0..self.free).map(|i| f64::from((n >> i) & 1 == 1));
            // The product of ends at -1 and 1: up when so many are down that
            // their number is even.
            let of = |b: &usize| f64::from((bits(*b) - bits(b & n)) % 2 == 0);
            own.chain(self.made.iter().map(of)).collect()
        };
        (0..1usize << self.free).map(run).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Table 5.3.3.4.7 of the open handbook: inputs, runs, resolution.
    #[test]
    fn the_parts_are_as_good_as_the_known_ones() {
        let known = [
            (3, 2, 3),
            (4, 3, 4),
            (5, 3, 3),
            (5, 4, 5),
            (6, 3, 3),
            (6, 4, 4),
            (6, 5, 6),
            (7, 3, 3),
            (7, 4, 4),
            (7, 5, 4),
            (7, 6, 7),
            (8, 4, 4),
            (8, 5, 4),
            (8, 6, 5),
            (9, 5, 4),
            (9, 7, 6),
            (10, 7, 5),
            (11, 4, 3),
        ];
        for (inputs, free, resolution) in known {
            let own = Part::of(inputs, free).unwrap();
            assert_eq!(own.resolution, Some(resolution), "{inputs} in 2^{free}");
        }
        assert!(Part::of(8, 3).is_none());
    }

    /// Three inputs in four runs: the third is the product of the others.
    #[test]
    fn half_of_a_cube() {
        let runs = Part::of(3, 2).unwrap().runs();
        let known = [
            [0.0, 0.0, 1.0],
            [1.0, 0.0, 0.0],
            [0.0, 1.0, 0.0],
            [1.0, 1.0, 1.0],
        ];
        assert_eq!(runs, known);
    }
}
