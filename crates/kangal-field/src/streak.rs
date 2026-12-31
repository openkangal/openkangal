// SPDX-License-Identifier: AGPL-3.0-or-later
//! What dye shows that is let into a flow at one place all the time: where all
//! the grains are now that went through it. In a flow that does not change it
//! is the line the fluid follows.

/// The places at time `until` of `grains` grains set free at `start` one after
/// the other from time `from` on, the last one set free first in the list.
/// `velocity` gives the way at a place and a time, in lengths a time, or none
/// outside the fluid: a grain that gets there is gone. No step takes longer
/// than `longest`; each is of fourth order (Runge-Kutta).
pub fn streak(
    velocity: &dyn Fn([f64; 3], f64) -> Option<[f64; 3]>,
    start: [f64; 3],
    [from, until]: [f64; 2],
    grains: usize,
    longest: f64,
) -> Vec<[f64; 3]> {
    let long = until - from;
    if grains < 2 || !(long > 0.0 && longest > 0.0) {
        return Vec::new();
    }
    let free = |i: usize| until - long * i as f64 / (grains - 1) as f64;
    let last = |i: usize| carried(velocity, start, [free(i), until], longest);
    // Behind one that is gone the line ends: what is beyond hangs together
    // with nothing.
    (0..grains).map_while(last).collect()
}

/// Where a grain set free at `p` at the first time is at the second.
fn carried(
    velocity: &dyn Fn([f64; 3], f64) -> Option<[f64; 3]>,
    mut p: [f64; 3],
    [from, until]: [f64; 2],
    longest: f64,
) -> Option<[f64; 3]> {
    /// More steps than any grain needs that still moves.
    const MOST: f64 = 20_000.0;
    let count = ((until - from) / longest).ceil().clamp(1.0, MOST);
    let h = (until - from) / count;
    let go = |p: [f64; 3], v: [f64; 3], h: f64| [0, 1, 2].map(|k| p[k] + h * v[k]);
    for i in 0..count as usize {
        let t = from + h * i as f64;
        let a = velocity(p, t)?;
        let b = velocity(go(p, a, 0.5 * h), t + 0.5 * h)?;
        let c = velocity(go(p, b, 0.5 * h), t + 0.5 * h)?;
        let d = velocity(go(p, c, h), t + h)?;
        p = [0, 1, 2].map(|k| p[k] + h / 6.0 * (a[k] + 2.0 * b[k] + 2.0 * c[k] + d[k]));
    }
    Some(p)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::TAU;

    /// Even along x, swinging along y: known in closed form.
    #[test]
    fn a_swinging_flow_leaves_its_known_streak() {
        let v = |_: [f64; 3], t: f64| Some([1.0, 0.2 * (TAU * t).sin(), 0.0]);
        let (from, now) = (0.75, 2.25);
        let all = streak(&v, [0.0; 3], [from, now], 7, 0.01);
        assert_eq!(all.len(), 7);
        for (i, p) in all.iter().enumerate() {
            let s = now - (now - from) * i as f64 / 6.0;
            let y = 0.2 / TAU * ((TAU * s).cos() - (TAU * now).cos());
            assert!((p[0] - (now - s)).abs() < 1e-9 && (p[1] - y).abs() < 1e-8);
        }
        // Set free at 1.5.
        assert!((all[3][0] - 0.75).abs() < 1e-9);
        assert!((all[3][1].abs() - 0.031_831_0).abs() < 1e-7);
    }

    #[test]
    fn grains_that_leave_are_gone() {
        let v = |p: [f64; 3], _: f64| (p[0] < 1.0).then_some([1.0, 0.0, 0.0]);
        let all = streak(&v, [0.0; 3], [0.0, 2.0], 21, 0.05);
        assert!(all.len() < 12 && all.len() > 8, "{}", all.len());
        assert!(streak(&v, [0.0; 3], [2.0, 2.0], 21, 0.05).is_empty());
    }
}
