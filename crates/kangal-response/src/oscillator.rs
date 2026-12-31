// SPDX-License-Identifier: AGPL-3.0-or-later
//! One mass on a spring under a force that changes evenly with time: the
//! exact motion, whatever the length of the step.

/// Displacement and velocity.
pub(crate) type State = [f64; 2];

/// The natural frequency (rad/s, zero for a mass without a spring) and the
/// viscous ratio.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Oscillator {
    pub omega: f64,
    pub ratio: f64,
}

impl Oscillator {
    /// The state `time` after `state` under the force `force + slope t` on a
    /// mass of 1.
    pub fn after(&self, [x, v]: State, force: f64, slope: f64, time: f64) -> State {
        let (w, z) = (self.omega, self.ratio);
        if w == 0.0 {
            return [
                x + time * (v + time * (force / 2.0 + time * slope / 6.0)),
                v + time * (force + time * slope / 2.0),
            ];
        }
        // The motion that follows the force, and the free one that takes up
        // the difference at the start.
        let speed = slope / (w * w);
        let place = |t: f64| (force + slope * t) / (w * w) - 2.0 * z * speed / w;
        let (x0, v0) = (x - place(0.0), v - speed);
        let decay = z * w;
        let (c, s) = if z > 1.0 {
            crept(w * (z * z - 1.0).sqrt(), decay, time)
        } else {
            let (c, s) = swing(w * (1.0 - z * z).sqrt(), time);
            let fade = (-decay * time).exp();
            (c * fade, s * fade)
        };
        [
            place(time) + x0 * c + (v0 + decay * x0) * s,
            speed + v0 * c - (w * w * x0 + decay * v0) * s,
        ]
    }
}

/// `cos(d t)` and `sin(d t) / d`.
fn swing(d: f64, time: f64) -> (f64, f64) {
    if d * time < 1e-6 {
        (1.0, time)
    } else {
        ((d * time).cos(), (d * time).sin() / d)
    }
}

/// `cosh(d t)` and `sinh(d t) / d`, both times `exp(-decay t)`: put together
/// before they grow too large and too small for numbers.
fn crept(d: f64, decay: f64, time: f64) -> (f64, f64) {
    let slow = ((d - decay) * time).exp();
    let fast = ((-d - decay) * time).exp();
    let sine = if d == 0.0 {
        time * slow
    } else if d * time < 1.0 {
        // The difference of the two would lose digits.
        (-decay * time).exp() * (d * time).sinh() / d
    } else {
        (slow - fast) / (2.0 * d)
    };
    ((slow + fast) / 2.0, sine)
}
