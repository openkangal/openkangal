// SPDX-License-Identifier: AGPL-3.0-or-later
//! Load events: histories that each come so many times in one repeat, and what
//! they do to each other (docs/design/fatigue.md, "Events").
//!
//! Nobody knows in what order events come. At worst the highest top of all
//! follows the lowest bottom of all, as often as both are there. The largest
//! cycle of each event is therefore taken apart, and tops and bottoms are put
//! together anew, the highest with the lowest. What an event closes inside
//! that cycle stays its own. Events mixed evenly come to the same by rainflow.

use crate::rainflow::{repeating, Cycle};

/// Steps that follow each other, each with a factor for every static case.
#[derive(Clone, Debug, PartialEq)]
pub struct Event {
    pub steps: Vec<Vec<f64>>,
    /// How often it comes in one repeat of the loading.
    pub times: f64,
}

/// What events do to each other.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Meeting {
    /// The top of one follows the bottom of another as often as it can: the
    /// worst order there is.
    #[default]
    Worst,
    /// Never: each is counted by itself. On the unsafe side when they pull
    /// and press.
    Never,
    /// In the order they stand, each as often as it comes before the next.
    InOrder,
}

/// A cycle and the two events its top and its bottom come from.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Met {
    pub cycle: Cycle,
    pub from: [usize; 2],
}

/// An end of the largest cycle of an event, and how often it is still free.
struct End {
    event: usize,
    value: f64,
    left: f64,
}

/// The cycles of events with the counted `values`, each coming so many
/// `times`, when they meet as badly as they can.
pub(crate) fn meet(values: &[Vec<f64>], times: &[f64]) -> Vec<Met> {
    let mut out = Vec::new();
    let (mut tops, mut bottoms) = (Vec::new(), Vec::new());
    for (event, (own, times)) in values.iter().zip(times).enumerate() {
        let mut cycles = repeating(own);
        let largest =
            (0..cycles.len()).reduce(|a, b| match cycles[b].range() > cycles[a].range() {
                true => b,
                false => a,
            });
        // An event that changes nothing here still stands at its value.
        let whole = match (largest, own.first()) {
            (Some(i), _) => cycles.swap_remove(i),
            (None, Some(v)) => Cycle::between(*v, *v, 1.0),
            (None, None) => continue,
        };
        for (ends, value) in [(&mut tops, whole.max), (&mut bottoms, whole.min)] {
            ends.push(End {
                event,
                value,
                left: *times,
            });
        }
        out.extend(cycles.into_iter().map(|c| Met {
            cycle: Cycle {
                count: c.count * times,
                ..c
            },
            from: [event; 2],
        }));
    }
    tops.sort_by(|a, b| b.value.total_cmp(&a.value));
    bottoms.sort_by(|a, b| a.value.total_cmp(&b.value));
    let (mut tops, mut bottoms) = (tops.into_iter(), bottoms.into_iter());
    let (mut top, mut bottom) = (tops.next(), bottoms.next());
    while let (Some(t), Some(b)) = (&mut top, &mut bottom) {
        if t.value <= b.value {
            break;
        }
        let both = t.left.min(b.left);
        out.push(Met {
            cycle: Cycle::between(t.value, b.value, both),
            from: [t.event, b.event],
        });
        t.left -= both;
        b.left -= both;
        let (up, down) = (t.left <= 0.0, b.left <= 0.0);
        if up {
            top = tops.next();
        }
        if down {
            bottom = bottoms.next();
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn counted(events: &[(&[f64], f64)]) -> Vec<(f64, f64, f64)> {
        let values: Vec<_> = events.iter().map(|e| e.0.to_vec()).collect();
        let times: Vec<_> = events.iter().map(|e| e.1).collect();
        let all = meet(&values, &times);
        let mut out: Vec<_> = (all.iter())
            .map(|m| (m.cycle.min, m.cycle.max, m.cycle.count))
            .collect();
        out.sort_by(|a, b| (b.1 - b.0).total_cmp(&(a.1 - a.0)));
        out
    }

    /// One that pulls 1000 times and one that presses 10000 times.
    #[test]
    fn a_pull_meets_a_push() {
        let (pull, push): (&[f64], &[f64]) = (&[0.0, 200.0, 0.0], &[0.0, -150.0, 0.0]);
        assert_eq!(
            counted(&[(pull, 1000.0), (push, 10_000.0)]),
            [(-150.0, 200.0, 1000.0), (-150.0, 0.0, 9000.0)]
        );
        // A cycle inside the pull stays its own.
        let inner: &[f64] = &[0.0, 200.0, 50.0, 120.0, 0.0];
        assert_eq!(
            counted(&[(inner, 1000.0), (push, 10_000.0)]),
            [
                (-150.0, 200.0, 1000.0),
                (-150.0, 0.0, 9000.0),
                (50.0, 120.0, 1000.0)
            ]
        );
        assert_eq!(
            counted(&[(inner, 7.0)]),
            [(0.0, 200.0, 7.0), (50.0, 120.0, 7.0)]
        );
    }

    /// Counted by rainflow over the whole history, with ten pushes after each
    /// pull.
    #[test]
    fn mixed_evenly_the_whole_history_counts_the_same() {
        let mut history = Vec::new();
        for _ in 0..20 {
            history.extend([0.0, 200.0]);
            (0..10).for_each(|_| history.extend([0.0, -150.0]));
        }
        let whole = repeating(&history);
        let of = |min: f64, max: f64| {
            whole
                .iter()
                .filter(|c| (c.min, c.max) == (min, max))
                .count()
        };
        assert_eq!((of(-150.0, 200.0), of(-150.0, 0.0)), (20, 180));
        let met = counted(&[(&[0.0, 200.0], 20.0), (&[0.0, -150.0], 200.0)]);
        assert_eq!(met, [(-150.0, 200.0, 20.0), (-150.0, 0.0, 180.0)]);
    }

    /// One that never comes back to nothing: its way up is there once.
    #[test]
    fn a_state_that_only_stands_is_met_too() {
        assert_eq!(
            counted(&[(&[100.0, 100.0], 5.0), (&[0.0, -20.0], 5.0)]),
            [(-20.0, 100.0, 5.0)]
        );
    }
}
