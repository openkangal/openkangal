// SPDX-License-Identifier: AGPL-3.0-or-later
//! The fewest clampings that do all the work: a set cover, solved exactly as
//! long as there are not too many ways of holding the part. One of the ways
//! holds the blank, all others the part that came out of it.

/// So many ways fit into the search.
const WAYS: usize = 60;
/// So many choices are followed before the search gives up.
const TRIES: usize = 50_000;

/// What one way of holding the part lets be done.
pub struct Way {
    pub does: Vec<bool>,
    /// It holds the blank.
    pub first: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Cover {
    /// The ways chosen, that of the blank first.
    pub chosen: Vec<usize>,
    /// No fewer do; the same as were chosen when that is proven.
    pub least: usize,
}

/// Work done by the same ways: which, and how much it is.
struct Work {
    by: u64,
    much: f64,
}

struct Search<'a> {
    work: &'a [Work],
    firsts: u64,
    /// The most any way does.
    most: f64,
    best: Vec<usize>,
    /// Is `best` anything?
    found: bool,
    tries: usize,
}

fn bits(set: u64) -> impl Iterator<Item = usize> {
    (0..64).filter(move |k| set & (1 << k) != 0)
}

impl Search<'_> {
    fn left(&self, chosen: u64) -> impl Iterator<Item = &Work> {
        self.work.iter().filter(move |w| w.by & chosen == 0)
    }

    /// At least so many more are needed.
    fn bound(&self, chosen: u64) -> usize {
        let much: f64 = self.left(chosen).map(|w| w.much).sum();
        let some = usize::from(self.left(chosen).next().is_some());
        some.max((much / self.most - 1e-9).ceil().max(0.0) as usize)
    }

    fn gain(&self, chosen: u64, way: usize) -> f64 {
        let own = self.left(chosen).filter(|w| w.by & (1 << way) != 0);
        own.map(|w| w.much).sum()
    }

    fn go(&mut self, own: &mut Vec<usize>, chosen: u64, mut allowed: u64) {
        self.tries += 1;
        if self.tries > TRIES {
            return;
        }
        let bound = self.bound(chosen);
        if bound == 0 {
            if !self.found || own.len() < self.best.len() {
                (self.best, self.found) = (own.clone(), true);
            }
            return;
        }
        if self.found && own.len() + bound >= self.best.len() {
            return;
        }
        // The work the fewest ways do.
        let hardest = self
            .left(chosen)
            .min_by_key(|w| (w.by & allowed).count_ones());
        let Some(by) = hardest.map(|w| w.by & allowed) else {
            return;
        };
        let mut ways: Vec<(usize, f64)> = bits(by).map(|w| (w, self.gain(chosen, w))).collect();
        ways.sort_by(|a, b| b.1.total_cmp(&a.1));
        for (way, _) in ways {
            let bit = 1 << way;
            let blank = if self.firsts & bit != 0 {
                self.firsts
            } else {
                0
            };
            own.push(way);
            self.go(own, chosen | bit, allowed & !bit & !blank);
            own.pop();
            // What follows does this work by another way.
            allowed &= !bit;
        }
    }

    /// One after the other, the one that adds most first; `None` of the ways
    /// may be left with work to do.
    fn greedy(&self, first: Option<usize>, count: usize) -> (Vec<usize>, f64) {
        let mut own: Vec<usize> = first.into_iter().collect();
        let mut chosen = own.iter().fold(0, |c, w| c | 1u64 << w);
        loop {
            let ways = (0..count).filter(|w| self.firsts & (1 << w) == 0);
            let gains = ways.map(|w| (w, self.gain(chosen, w)));
            let best = gains.fold((0, 0.0), |a, b| if b.1 > a.1 { b } else { a });
            if best.1 <= 0.0 {
                break;
            }
            own.push(best.0);
            chosen |= 1 << best.0;
        }
        let left = self.left(chosen).map(|w| w.much).sum();
        (own, left)
    }
}

/// The fewest of `ways` that do all of `weights` any of them does; work of
/// less than `worth` together is let go. When there are ways for the blank, one
/// of them comes first.
pub fn fewest(ways: &[Way], weights: &[f64], worth: f64) -> Cover {
    let much = |w: &Way| -> f64 {
        let own = w.does.iter().zip(weights).filter(|(d, _)| **d);
        own.map(|(_, w)| w).sum()
    };
    // A way that does no more than another is not looked at.
    let less =
        |a: &Way, b: &Way| a.first == b.first && a.does.iter().zip(&b.does).all(|(a, b)| *b || !*a);
    let mut order: Vec<usize> = (0..ways.len()).collect();
    order.sort_by(|a, b| much(&ways[*b]).total_cmp(&much(&ways[*a])));
    let mut kept: Vec<usize> = Vec::new();
    for n in order {
        if much(&ways[n]) > 0.0 && !kept.iter().any(|k| less(&ways[n], &ways[*k])) {
            kept.push(n);
        }
    }
    let whole = kept.len() <= WAYS;
    kept.truncate(WAYS);
    let mut work: Vec<Work> = Vec::new();
    let mut places = std::collections::BTreeMap::new();
    for (i, w) in weights.iter().enumerate() {
        let by = kept.iter().enumerate();
        let by = by.fold(0u64, |s, (bit, n)| s | (u64::from(ways[*n].does[i]) << bit));
        if by != 0 {
            let at = *places.entry(by).or_insert_with(|| {
                work.push(Work { by, much: 0.0 });
                work.len() - 1
            });
            work[at].much += w;
        }
    }
    work.sort_by(|a, b| a.much.total_cmp(&b.much));
    let mut gone = 0.0;
    work.retain(|w| {
        gone += w.much;
        gone > worth
    });
    let is_first = |bit: &usize| ways[kept[*bit]].first;
    let firsts = (0..kept.len())
        .filter(is_first)
        .fold(0u64, |s, bit| s | 1 << bit);
    if work.is_empty() {
        return Cover::default();
    }
    if firsts != 0 {
        // Nothing to do but to hold the blank once.
        work.push(Work {
            by: firsts,
            much: 0.0,
        });
    }
    let most = (0..kept.len()).map(|bit| {
        let own = work.iter().filter(|w| w.by & (1 << bit) != 0);
        own.map(|w| w.much).sum::<f64>()
    });
    let most = most.fold(f64::MIN_POSITIVE, f64::max);
    let mut search = Search {
        work: &work,
        firsts,
        most,
        best: Vec::new(),
        found: false,
        tries: 0,
    };
    let starts: Vec<Option<usize>> = match firsts {
        0 => vec![None],
        _ => bits(firsts).map(Some).collect(),
    };
    let tried = starts.into_iter().map(|f| search.greedy(f, kept.len()));
    let greedy = tried.min_by(|a, b| {
        let few = a.0.len().cmp(&b.0.len());
        a.1.total_cmp(&b.1).then(few)
    });
    let (best, left) = greedy.unwrap_or_default();
    if left <= 0.0 {
        (search.best, search.found) = (best.clone(), true);
    }
    let all = match kept.len() {
        64 => u64::MAX,
        n => (1u64 << n) - 1,
    };
    let bound = search.bound(0);
    search.go(&mut Vec::new(), 0, all);
    let proven = whole && search.found && search.tries <= TRIES;
    let mut own = if search.found { search.best } else { best };
    own.sort_by_key(|bit| !is_first(bit));
    Cover {
        least: if proven {
            own.len()
        } else {
            bound.min(own.len())
        },
        chosen: own.into_iter().map(|bit| kept[bit]).collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn way(does: &[usize], count: usize, first: bool) -> Way {
        Way {
            does: (0..count).map(|i| does.contains(&i)).collect(),
            first,
        }
    }

    /// A plate with a pocket on top (0) and work on its four edges (1, 2 along
    /// x, 3, 4 along y), on a tilting table: once held without looking at the
    /// jaws, twice in a vice.
    #[test]
    fn a_plate_takes_one_clamping_without_jaws_and_two_with_them() {
        let even = [1.0; 5];
        let free = fewest(&[way(&[0, 1, 2, 3, 4], 5, false)], &even, 1e-3);
        assert_eq!((free.chosen.len(), free.least), (1, 1));
        let vice = [way(&[0, 1, 2], 5, false), way(&[0, 3, 4], 5, false)];
        let held = fewest(&vice, &even, 1e-3);
        assert_eq!((held.chosen.len(), held.least), (2, 2));
    }

    /// The one that does most is not in the fewest: greedy takes three.
    #[test]
    fn the_fewest_are_found_where_the_largest_first_misses_them() {
        let ways = [
            way(&[1, 2, 3, 4], 6, false),
            way(&[0, 1, 2], 6, false),
            way(&[3, 4, 5], 6, false),
        ];
        let c = fewest(&ways, &[1.0; 6], 1e-3);
        assert_eq!((c.chosen.clone(), c.least), (vec![1, 2], 2));
        // Work of no worth asks for no clamping.
        let c = fewest(&ways, &[1e-6, 1.0, 1.0, 1.0, 1.0, 1e-6], 1e-3);
        assert_eq!(c.chosen, [0]);
    }

    #[test]
    fn the_blank_is_held_once_and_first() {
        let ways = [
            way(&[2, 3], 4, false),
            way(&[0, 1], 4, true),
            way(&[2, 3], 4, true),
            way(&[0], 4, false),
        ];
        // Both blanks together would do it, but the blank is gone after one.
        let c = fewest(&ways, &[1.0; 4], 1e-3);
        assert_eq!((c.chosen, c.least), (vec![1, 0], 2));
        // What nothing else holds is left; the most is done.
        let c = fewest(&ways[1..3], &[1.0, 1.0, 1.0, 2.0], 1e-3);
        assert_eq!(c.chosen, [1]);
        assert_eq!(fewest(&[], &[1.0], 1e-3), Cover::default());
    }
}
