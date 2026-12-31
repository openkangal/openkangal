// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a ball leaves standing between two lines (docs/design/
//! tool-paths-forms.md, "Ridge"). `bend` is the radius of the skin across the
//! lines: above 0 raised, below 0 hollow, endless for a flat one.

/// How high the ridge is between two lines whose places of touch lie `step`
/// apart along the skin. `None`: the ball does not fit into the hollow, or the
/// lines are so far apart that a strip is left untouched.
pub fn height(ball: f64, bend: f64, step: f64) -> Option<f64> {
    let good = ball > 0.0 && step >= 0.0 && bend != 0.0 && !bend.is_nan();
    if !good {
        return None;
    }
    if bend.is_infinite() {
        let half = 0.5 * step;
        return (half <= ball).then(|| ball - (ball * ball - half * half).sqrt());
    }
    let round = bend.abs();
    let f = step / (2.0 * round);
    if f > std::f64::consts::FRAC_PI_2 {
        return None;
    }
    let middle = if bend > 0.0 {
        round + ball
    } else {
        round - ball
    };
    if middle <= 0.0 {
        return None;
    }
    let under = ball * ball - (middle * f.sin()).powi(2);
    let across = (under >= 0.0).then(|| under.sqrt())?;
    Some(match bend > 0.0 {
        true => middle * f.cos() - across - round,
        false => round - middle * f.cos() - across,
    })
}

/// How far apart lines may lie for a ridge no higher than `ridge`.
pub fn step(ball: f64, bend: f64, ridge: f64) -> Option<f64> {
    let good = ridge > 0.0 && height(ball, bend, 0.0).is_some();
    if !good {
        return None;
    }
    let fits = |s: f64| height(ball, bend, s).is_some_and(|h| h <= ridge);
    let (mut lo, mut hi) = (0.0, 2.0 * ball);
    // In a hollow the lines may lie farther apart than the ball is wide.
    while fits(hi) && hi < 1e6 * ball {
        (lo, hi) = (hi, 2.0 * hi);
    }
    for _ in 0..80 {
        let m = 0.5 * (lo + hi);
        match fits(m) {
            true => lo = m,
            false => hi = m,
        }
    }
    Some(lo)
}

/// Between lines that lie `pitch` apart seen from above, on a flat slope of
/// `angle` across them.
pub fn of_lines(ball: f64, pitch: f64, angle: f64) -> Option<f64> {
    height(ball, f64::INFINITY, pitch / angle.cos())
}

/// Between ways at heights `down` apart on such a slope.
pub fn of_heights(ball: f64, down: f64, angle: f64) -> Option<f64> {
    height(ball, f64::INFINITY, down / angle.sin())
}

#[cfg(test)]
mod tests {
    use super::*;

    const FLAT: f64 = f64::INFINITY;

    #[test]
    fn ridges_as_worked_out_by_hand() {
        for (bend, at_one, apart) in [
            (FLAT, 0.025_062_81, 0.632_139),
            (20.0, 0.031_396_00, 0.565_266),
            (-20.0, 0.018_766_65, 0.730_124),
            (-6.0, 0.004_163_10, 1.550_789),
        ] {
            let h = height(5.0, bend, 1.0).unwrap();
            assert!((h - at_one).abs() < 1e-8, "{bend}: {h}");
            let s = step(5.0, bend, 0.01).unwrap();
            assert!((s - apart).abs() < 1e-6, "{bend}: {s}");
        }
        assert_eq!(height(5.0, -5.0, 1.0), None);
        assert_eq!(height(5.0, FLAT, 10.1), None);
    }

    #[test]
    fn a_slope_pulls_lines_apart_and_heights_together() {
        let near = |h: Option<f64>, want: f64| assert!((h.unwrap() - want).abs() < 5e-6, "{h:?}");
        for (angle, want) in [
            (0.0, 0.00625),
            (45.0, 0.01252),
            (60.0, 0.02506),
            (75.0, 0.09419),
        ] {
            near(of_lines(5.0, 0.5, f64::to_radians(angle)), want);
        }
        for (angle, want) in [(45.0, 0.01252), (60.0, 0.00834), (75.0, 0.00670)] {
            near(of_heights(5.0, 0.5, f64::to_radians(angle)), want);
        }
    }
}
