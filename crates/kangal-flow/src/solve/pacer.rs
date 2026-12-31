// SPDX-License-Identifier: AGPL-3.0-or-later
//! How long the next step in time is, by what the last one did wrong
//! (docs/design/flow-over-time.md): a filter over two errors and two ratios, so that the
//! steps do not chatter, after Söderlind.

/// How strongly the ratios are smoothed.
const SMOOTH: f64 = 4.0;
/// No step is more times as long as the one before.
const GROWS: f64 = 1.5;
/// A step whose error is more than twice what is wanted is thrown away.
const AGAIN: f64 = 0.5;
/// The last steps before a time that has to be met are stretched evenly over this many.
const STRETCHED: f64 = 3.0;

#[derive(Clone, Debug)]
pub(super) struct Pacer {
    wanted: f64,
    next: f64,
    /// What was wanted over what came out, and the ratio of the steps, both of the last step.
    before: [f64; 2],
    taken: usize,
}

impl Pacer {
    pub fn new(wanted: f64, first: f64) -> Pacer {
        Pacer {
            wanted,
            next: first,
            before: [1.0; 2],
            taken: 0,
        }
    }

    pub fn wanted(&self) -> f64 {
        self.wanted
    }

    /// No step to try is shorter than `least`.
    pub fn lengthen(&mut self, least: f64) {
        self.next = self.next.max(least);
    }

    /// The step to try, `most` at most and so that a time `left` from now is met without a
    /// crumb before it.
    pub fn step(&self, left: f64, most: f64) -> f64 {
        let step = self.next.min(most);
        let count = (left / step - 1e-9).ceil().max(1.0);
        match count <= STRETCHED {
            true => left / count,
            false => step,
        }
    }

    /// Takes note of the `error` a step of `step` made; `None`: nobody knows. False: it has to
    /// be tried again with a shorter one.
    pub fn after(&mut self, step: f64, error: Option<f64>) -> bool {
        // The step that is second order has an error of the third.
        let order = if self.taken < 2 { 2.0 } else { 3.0 };
        let good = error.map_or(1e4, |e| (self.wanted / e.max(1e-300)).clamp(1e-4, 1e4));
        if good < AGAIN {
            self.next = step * (0.9 * good.powf(1.0 / order)).max(0.2);
            return false;
        }
        let part = 1.0 / (SMOOTH * order);
        let [last, ratio] = self.before;
        let own = good.powf(part) * last.powf(part) * ratio.powf(-1.0 / SMOOTH);
        let own = (1.0 + (own - 1.0).atan()).min(GROWS);
        self.before = [good, own];
        self.next = step * own;
        self.taken += 1;
        true
    }

    /// The step did not settle: another with half of it.
    pub fn halve(&mut self, step: f64) {
        self.next = 0.5 * step;
    }
}

/// How much each of the last values counts for the one at `at`, carried on through up to three
/// of them. `times`: theirs, the last one first.
pub(super) fn forecast(times: &[f64], at: f64) -> Vec<f64> {
    let known = times.len().min(3);
    (0..known)
        .map(|i| {
            let others = (0..known).filter(|j| *j != i);
            others
                .map(|j| (at - times[j]) / (times[i] - times[j]))
                .product()
        })
        .collect()
}

/// The error of a step to `at` over how far the value lies off its [`forecast`]; `None` with
/// less than two values, where nothing is carried on.
pub(super) fn part_of_error(times: &[f64], at: f64) -> Option<f64> {
    let [last, before, rest @ ..] = times else {
        return None;
    };
    let Some(first) = rest.first() else {
        return Some(1.0 / 3.0);
    };
    let (h, two) = (at - last, at - before);
    Some(h * two / ((h + two) * (at - first)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_time_is_met_without_a_crumb() {
        let p = Pacer::new(1e-3, 0.1);
        assert_eq!(p.step(1.0, 1.0), 0.1);
        assert!((p.step(0.21, 1.0) - 0.07).abs() < 1e-15);
        assert_eq!(p.step(0.03, 1.0), 0.03);
        assert_eq!(p.step(1.0, 0.02), 0.02);
        assert_eq!(p.step(0.2, 1.0), 0.1, "two whole ones");
    }

    #[test]
    fn a_parabola_is_carried_on_exactly() {
        let of = |t: f64| 2.0 - 3.0 * t + 0.5 * t * t;
        let times = [0.4, 0.3, 0.05];
        let all = forecast(&times, 0.55).into_iter().zip(times);
        let found: f64 = all.map(|(w, t)| w * of(t)).sum();
        assert!((found - of(0.55)).abs() < 1e-12);
        assert_eq!(forecast(&[1.0], 2.0), [1.0]);
    }

    /// `y' = -50 (y - cos t)` from 1.5 to t = 6, against a computation written apart: 67, 117
    /// and 225 steps, one of them thrown away, off by 2.39e-3, 6.70e-4 and 1.67e-4 at most.
    #[test]
    fn steps_follow_the_error() {
        let exact = |t: f64| {
            (2500.0 * t.cos() + 50.0 * t.sin()) / 2501.0
                + (1.5 - 2500.0 / 2501.0) * (-50.0 * t).exp()
        };
        for (wanted, steps, off) in [
            (1e-3, 67, 2.39e-3),
            (1e-4, 117, 6.7e-4),
            (1e-5, 225, 1.67e-4),
        ] {
            let mut pacer = Pacer::new(wanted, 1e-5);
            // The last ones first.
            let (mut times, mut values) = (vec![0.0], vec![1.5]);
            let (mut taken, mut back, mut worst) = (0, 0, 0.0f64);
            while times[0] < 6.0 - 1e-9 {
                let h = pacer.step(6.0 - times[0], 1.0);
                let at = times[0] + h;
                let before = times.get(1).map_or(h, |t| times[0] - t);
                let (new, old) = super::super::weights(values.len(), h, before);
                let load: f64 = values.iter().zip(old).map(|(v, w)| v * w).sum();
                let y = (load + 50.0 * at.cos()) / (new + 50.0);
                let carried = forecast(&times, at).into_iter().zip(&values);
                let guess: f64 = carried.map(|(w, v)| w * v).sum();
                let error = match part_of_error(&times, at) {
                    Some(part) => part * (y - guess).abs(),
                    None => {
                        let slope = -50.0 * (values[0] - times[0].cos());
                        0.5 * (y - guess - h * slope).abs()
                    }
                };
                if !pacer.after(h, Some(error)) {
                    back += 1;
                    continue;
                }
                times.insert(0, at);
                values.insert(0, y);
                times.truncate(3);
                values.truncate(3);
                taken += 1;
                worst = kangal_field::larger(worst, (y - exact(at)).abs());
            }
            println!("{wanted}: {taken} steps, {back} back, off {worst:.2e}");
            assert!(
                (taken as f64 / f64::from(steps) - 1.0).abs() < 0.1,
                "{taken}"
            );
            assert!(
                back <= 2 && (worst / off - 1.0).abs() < 0.15,
                "{back} {worst}"
            );
        }
    }
}
