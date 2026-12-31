// SPDX-License-Identifier: AGPL-3.0-or-later
//! The part that goes out. The step after the last round is not judged by
//! any round, and a round may pass a limit that one before it met; so the
//! best part that was measured is kept.

/// A limit or volume missed by no more than this part of it counts as met.
pub(crate) const MET: f64 = 0.01;

struct Kept {
    x: Vec<f32>,
    missed: f64,
    volume: f64,
}

/// The lightest part that meets the limits; the one that misses them least
/// while none does.
#[derive(Default)]
pub(crate) struct Best(Option<Kept>);

impl Best {
    /// Takes the numbers `x` when they are better than those kept. `missed`:
    /// how far their part passes the worst limit, as a part of it.
    pub fn offer(&mut self, x: &[f32], missed: f64, volume: f64) {
        if missed.is_nan() {
            return;
        }
        let better = self.0.as_ref().is_none_or(|k| {
            if missed <= MET && k.missed <= MET {
                volume < k.volume
            } else {
                missed < k.missed
            }
        });
        if better {
            self.0 = Some(Kept {
                x: x.to_vec(),
                missed,
                volume,
            });
        }
    }

    pub fn take(&mut self) -> Option<Vec<f32>> {
        self.0.take().map(|k| k.x)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_part_that_gives_no_number_is_not_kept() {
        let mut best = Best::default();
        best.offer(&[0.1], f64::NAN, 1.0);
        best.offer(&[0.2], 0.5, 2.0);
        assert_eq!(best.take(), Some(vec![0.2]));
    }

    #[test]
    fn a_part_within_its_limits_goes_before_a_lighter_one_outside() {
        let mut best = Best::default();
        best.offer(&[0.1], 0.3, 0.4);
        best.offer(&[0.2], 0.1, 0.6);
        best.offer(&[0.3], 0.2, 0.2);
        best.offer(&[0.4], 0.0, 0.7);
        best.offer(&[0.5], MET, 0.65);
        best.offer(&[0.6], 0.06, 0.5);
        best.offer(&[0.7], -0.1, 0.66);
        assert_eq!(best.take(), Some(vec![0.5]));
        assert_eq!(best.take(), None);
    }
}
