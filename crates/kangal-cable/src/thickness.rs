// SPDX-License-Identifier: AGPL-3.0-or-later
//! How thick a run is, and the tape round it.

use std::f64::consts::PI;

/// The diameter of a bundle of wires of the diameters `wires`. `packing` is
/// its diameter over the root of the sum of their squares: 1.25 holds every
/// bundle of 3 to 20 equal wires laid as tightly as can be; laid by hand it is
/// looser.
pub fn of_wires(wires: &[f64], packing: f64) -> f64 {
    let mut sorted = wires.to_vec();
    sorted.sort_by(|a, b| b.total_cmp(a));
    let two: f64 = sorted.iter().take(2).sum();
    if sorted.len() < 3 {
        return two;
    }
    let squares: f64 = sorted.iter().map(|d| d * d).sum();
    two.max(packing * squares.sqrt())
}

/// Tape wound round a run.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tape {
    pub width: f64,
    pub thickness: f64,
    /// The part of a turn that lies on the one before, 0 to below 1.
    pub overlap: f64,
}

impl Tape {
    /// The turns and the length of tape on `length` of a bundle of the
    /// diameter `around`.
    pub fn on(&self, around: f64, length: f64) -> [f64; 2] {
        let advance = self.width * (1.0 - self.overlap);
        let turns = length / advance;
        [
            turns,
            turns * (PI * (around + self.thickness)).hypot(advance),
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bundles_by_hand() {
        let mut wires = vec![1.0; 12];
        wires.extend([2.5; 3]);
        assert!((of_wires(&wires, 1.25) - 6.9316).abs() < 1e-4);
        assert_eq!(of_wires(&[2.0], 1.25), 2.0);
        assert_eq!(of_wires(&[2.0, 1.5], 1.25), 3.5);
        // The two largest decide.
        assert_eq!(of_wires(&[1.0, 2.0, 1.5], 1.25), 3.5);
    }

    #[test]
    fn tape_half_over() {
        let tape = Tape {
            width: 19.0,
            thickness: 0.5,
            overlap: 0.5,
        };
        let [turns, length] = tape.on(12.0, 300.0);
        assert!((turns - 31.579).abs() < 1e-3 && (length - 1275.87).abs() < 0.01);
    }
}
