// SPDX-License-Identifier: AGPL-3.0-or-later
//! Where the bricks end along an axis.

/// Neighbours differ in size by this factor at most.
const NEIGHBOURS: f64 = 1.3;
/// Bricks of a room grow by this from one to the next.
const GROWTH: f64 = 1.2;
/// Bricks of a layer in which waves die out, and between it, the source and a plane at
/// which the wave is read.
pub(crate) const LAYER: usize = 10;
const APART: usize = 3;

/// Bricks of `size` mm at most that end on each of `planes`, whatever order these have.
/// Planes nearer to each other than a hundredth of `size` count as one.
pub fn divided(planes: &[f64], size: f64) -> Vec<f64> {
    let mut at: Vec<f64> = planes.iter().copied().filter(|p| p.is_finite()).collect();
    at.sort_by(f64::total_cmp);
    at.dedup_by(|next, kept| *next - *kept < 0.01 * size);
    if at.len() < 2 || !(size > 0.0) {
        return at;
    }
    let long: Vec<f64> = at.windows(2).map(|w| w[1] - w[0]).collect();
    let mut wanted = vec![size; long.len()];
    let parts = |long: f64, size: f64| (long / size - 1e-9).ceil().max(1.0);
    // Each change makes sizes smaller, and less so each time.
    for _ in 0..100 {
        let own: Vec<f64> = long
            .iter()
            .zip(&wanted)
            .map(|(l, s)| l / parts(*l, *s))
            .collect();
        let mut done = true;
        for i in 0..own.len() {
            let beside = [i.checked_sub(1), Some(i + 1)];
            for next in beside.into_iter().flatten().filter_map(|n| own.get(n)) {
                if own[i] > NEIGHBOURS * next * (1.0 + 1e-9) {
                    wanted[i] = wanted[i].min(NEIGHBOURS * next);
                    done = false;
                }
            }
        }
        if done {
            break;
        }
    }
    let mut out = vec![at[0]];
    for (i, l) in long.iter().enumerate() {
        let n = parts(*l, wanted[i]) as usize;
        out.extend((1..n).map(|k| at[i] + l * k as f64 / n as f64));
        out.push(at[i + 1]);
    }
    out
}

/// The way of a wave: the bricks of the bodies with room before and behind them, and an
/// open end at each side. The numbers are those of planes between bricks.
#[derive(Clone, Debug, PartialEq)]
pub struct Stretch {
    pub lines: Vec<f64>,
    pub source: usize,
    /// Where is read what comes back.
    pub before: usize,
    pub front: usize,
    pub back: usize,
    /// Where is read what gets through.
    pub after: usize,
}

impl Stretch {
    /// Around `bodies`, two planes or more: `room` mm on each side, in bricks that grow to
    /// `size` mm.
    pub fn around(bodies: &[f64], room: f64, size: f64) -> Stretch {
        let last = bodies.len() - 1;
        let side = |first: f64| {
            let (mut own, mut far, mut one) = (Vec::new(), 0.0, first.min(size));
            while far < room || own.len() < APART {
                far += one;
                own.push(far);
                one = (GROWTH * one).min(size);
            }
            let read = own.len();
            for _ in 0..2 * APART + LAYER {
                far += one;
                own.push(far);
            }
            (own, read)
        };
        let (low, low_read) = side(bodies[1] - bodies[0]);
        let (high, high_read) = side(bodies[last] - bodies[last - 1]);
        let mut lines: Vec<f64> = low.iter().rev().map(|d| bodies[0] - d).collect();
        let front = lines.len();
        lines.extend(bodies);
        let back = front + last;
        lines.extend(high.iter().map(|d| bodies[last] + d));
        Stretch {
            lines,
            source: front - low_read - APART,
            before: front - low_read,
            front,
            back,
            after: back + high_read,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bricks_end_on_planes_and_neighbours_are_alike() {
        let lines = divided(&[0.0, 10.0, 10.2, 30.0, 10.0 + 1e-6], 1.0);
        for p in [0.0, 10.0, 10.2, 30.0] {
            assert!(lines.iter().any(|l| (l - p).abs() < 1e-12), "{p}");
        }
        let own: Vec<f64> = lines.windows(2).map(|w| w[1] - w[0]).collect();
        assert!(own.iter().all(|s| *s > 0.0 && *s <= 1.0 + 1e-9));
        let steps = own.windows(2).map(|w| (w[0] / w[1]).max(w[1] / w[0]));
        assert!(steps.into_iter().all(|r| r <= 1.31), "{own:?}");
        assert_eq!(divided(&[0.0, 1.0], 0.25).len(), 5);
    }

    #[test]
    fn a_wave_has_its_room() {
        let s = Stretch::around(&[0.0, 0.5, 1.0], 20.0, 2.0);
        assert_eq!((s.lines[s.front], s.lines[s.back]), (0.0, 1.0));
        assert!(s.lines[s.before] <= -20.0 && s.lines[s.after] >= 21.0);
        assert_eq!(s.source, LAYER + APART);
        assert!(s.lines.windows(2).all(|w| w[1] > w[0]));
    }
}
