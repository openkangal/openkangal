// SPDX-License-Identifier: AGPL-3.0-or-later
//! Motions with known answers, for tests and for checking a mechanism by
//! hand.

use std::f64::consts::TAU;

/// How long a pendulum swings to and fro that is let go at `swing` radians
/// from its lowest position; `inertia` about its pivot, `pull` the moment of
/// its weight when it lies flat. Exact at any swing (Gauss: the mean of 1 and
/// cos(swing / 2) that is arithmetic and geometric at once).
pub fn pendulum_period(inertia: f64, pull: f64, swing: f64) -> f64 {
    let (mut a, mut g) = (1.0, (0.5 * swing).cos());
    for _ in 0..40 {
        (a, g) = (0.5 * (a + g), (a * g).sqrt());
    }
    TAU * (inertia / pull).sqrt() / a
}

/// A crank that turns evenly, a rod and a slider whose way goes through the
/// axis of the crank. Nothing else acts on it.
#[derive(Clone, Copy, Debug)]
pub struct SliderCrank {
    pub crank: f64,
    pub rod: f64,
    /// Of the crank, rad/s.
    pub speed: f64,
    pub slider_mass: f64,
    pub rod_mass: f64,
    /// Of the rod about its centre of mass, which is in its middle.
    pub rod_inertia: f64,
}

impl SliderCrank {
    /// The angle of the rod with its speed and acceleration, at crank angle
    /// `at`: `rod sin(b) = -crank sin(a)`.
    fn leaning(&self, at: f64) -> [f64; 3] {
        let ratio = self.crank / self.rod;
        let sine = -ratio * at.sin();
        let b = sine.asin();
        let faster = -ratio * at.cos() * self.speed / b.cos();
        let bend = (faster * faster * sine + ratio * at.sin() * self.speed.powi(2)) / b.cos();
        [b, faster, bend]
    }

    /// The speed and the acceleration (x, y) of the point of the rod that is
    /// `s` from the crank pin.
    fn point(&self, at: f64, s: f64) -> [[f64; 2]; 2] {
        let [b, db, ddb] = self.leaning(at);
        let (r, w) = (self.crank, self.speed);
        let speed = [
            -r * w * at.sin() - s * db * b.sin(),
            r * w * at.cos() + s * db * b.cos(),
        ];
        let faster = [
            -r * w * w * at.cos() - s * (ddb * b.sin() + db * db * b.cos()),
            -r * w * w * at.sin() + s * (ddb * b.cos() - db * db * b.sin()),
        ];
        [speed, faster]
    }

    /// How far the slider is from the axis of the crank.
    pub fn slider(&self, at: f64) -> f64 {
        self.crank * at.cos() + self.rod * self.leaning(at)[0].cos()
    }

    pub fn slider_acceleration(&self, at: f64) -> f64 {
        self.point(at, self.rod)[1][0]
    }

    /// The torque that keeps the crank even: the power that changes the
    /// energy of the motion, over the speed.
    pub fn torque(&self, at: f64) -> f64 {
        let power = |mass: f64, s: f64| {
            let [v, a] = self.point(at, s);
            mass * (v[0] * a[0] + v[1] * a[1])
        };
        let [_, db, ddb] = self.leaning(at);
        let all = power(self.slider_mass, self.rod)
            + power(self.rod_mass, 0.5 * self.rod)
            + self.rod_inertia * db * ddb;
        all / self.speed
    }
}

/// The slower even precession, rad/s, of a top on its tip: `about_tip` its
/// inertia across the axis through the tip, `about_axis` that about its axis,
/// `spin` its turning along the axis, `pull` the moment of its weight when it
/// lies flat, `lean` the angle from upright. From
/// `about_tip cos(lean) p² - about_axis spin p + pull = 0`; `None` when it is
/// too slow for one.
pub fn slow_precession(
    about_tip: f64,
    about_axis: f64,
    spin: f64,
    pull: f64,
    lean: f64,
) -> Option<f64> {
    let (a, b) = (about_tip * lean.cos(), about_axis * spin);
    let root = b * b - 4.0 * a * pull;
    (root >= 0.0).then(|| 2.0 * pull / (b + root.sqrt()))
}

/// Where a damped oscillator is that starts at `from` at rest: `rate` the
/// frequency without damping, rad/s, `damping` a part of the critical one,
/// below 1.
pub fn damped(from: f64, rate: f64, damping: f64, t: f64) -> f64 {
    let swings = rate * (1.0 - damping * damping).sqrt();
    let (s, c) = (swings * t).sin_cos();
    from * (-damping * rate * t).exp() * (c + damping * rate / swings * s)
}

/// How far a body slides that starts at `speed` against friction.
pub fn sliding_distance(speed: f64, friction: f64, gravity: f64) -> f64 {
    speed * speed / (2.0 * friction * gravity)
}

/// The angle of the rocker of a four-bar linkage at crank angle `at`, both
/// from the line of the frame; the rocker's pivot is `frame` away from the
/// crank's, the coupler lies above. The two circles about the crank pin and
/// the rocker's pivot cross where the coupler and the rocker meet.
pub fn rocker_angle(frame: f64, crank: f64, coupler: f64, rocker: f64, at: f64) -> f64 {
    let (x, y) = (crank * at.cos() - frame, crank * at.sin());
    let way = x.hypot(y);
    let turn = (rocker * rocker + way * way - coupler * coupler) / (2.0 * rocker * way);
    y.atan2(x) - turn.clamp(-1.0, 1.0).acos()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::{FRAC_PI_2, PI};

    #[test]
    fn known_periods() {
        // The ratios to the small swing: 1.18034 at 90°, 1.00430 at 15°.
        let small = pendulum_period(1.0, 1.0, 0.0);
        assert!((small - TAU).abs() < 1e-14);
        let of = |swing: f64| pendulum_period(1.0, 1.0, swing) / small;
        assert!((of(FRAC_PI_2) - 1.180_340_6).abs() < 1e-6);
        assert!((of(PI / 12.0) - 1.004_300_7).abs() < 1e-6);
    }

    #[test]
    fn the_slider_crank_agrees_with_its_own_differences() {
        let m = SliderCrank {
            crank: 30.0,
            rod: 100.0,
            speed: 20.0,
            slider_mass: 1e-3,
            rod_mass: 0.0,
            rod_inertia: 0.0,
        };
        let h = 1e-4;
        for at in [0.0, 0.7, 2.0, 4.5] {
            let bend = (m.slider(at + h) - 2.0 * m.slider(at) + m.slider(at - h)) / (h * h);
            let want = bend * m.speed * m.speed;
            assert!((m.slider_acceleration(at) - want).abs() < 1e-3 * 12_000.0);
        }
        // At the dead points the slider pushes through the axis.
        assert!(m.torque(0.0).abs() < 1e-9 && m.torque(PI).abs() < 1e-6);
    }
}
