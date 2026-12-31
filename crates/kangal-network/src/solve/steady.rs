// SPDX-License-Identifier: AGPL-3.0-or-later
//! The steady state: at once from a near one, else by a time made up for it
//! that runs faster and faster (pseudo-transient continuation, C. T. Kelley,
//! D. E. Keyes, SIAM J. Numer. Anal. 35, 1998). What comes to rest that way
//! is a state the network can really keep; a compressor and a turbine on
//! one shaft may balance in others it cannot.

use super::newton::{Newton, Wanted};
use super::system::{Now, Stage, System};
use crate::curve::Curve;
use crate::error::NetworkError;

const FINE: Wanted = Wanted {
    error: 1e-8,
    steps: 25,
};
const ROUGH: Wanted = Wanted {
    error: 1e-6,
    steps: 20,
};
/// Seconds of the made-up time after which everything has come to rest.
const REST: f64 = 1e9;
const MOST_STEPS: usize = 400;

pub(super) fn settle(
    s: &System,
    newton: &mut Newton,
    start: &[f64],
    time: f64,
    near: bool,
    go_on: &mut dyn FnMut() -> bool,
) -> Result<Vec<f64>, NetworkError> {
    let still = Now {
        time,
        stage: Stage::Still,
    };
    if near {
        if let Ok((x, _)) = newton.solve(s, start, &still, FINE) {
            return Ok(x);
        }
    }
    let mut x = start.to_vec();
    let mut step = 1e-3;
    let mut worst = 0;
    for _ in 0..MOST_STEPS {
        if !go_on() {
            return Err(NetworkError::Stopped);
        }
        let now = Now {
            time,
            stage: Stage::Creep { from: &x, step },
        };
        match newton.solve(s, &x, &now, ROUGH) {
            Ok((next, taken)) => {
                x = next;
                step *= if taken > 5 { 2.0 } else { 5.0 };
            }
            Err(lost) => {
                worst = lost.0;
                step /= 5.0;
            }
        }
        if step > REST {
            let found = newton.solve(s, &x, &still, FINE);
            return found
                .map(|f| f.0)
                .map_err(|l| NetworkError::NotSettled(s.at.name(s.net, l.0)));
        }
        if step < 1e-10 {
            break;
        }
    }
    Err(NetworkError::NotSettled(s.at.name(s.net, worst)))
}

/// Where the search starts: tanks and shafts as they are said to start,
/// joints like the open ends and tanks of their circuit, nothing flowing.
pub(super) fn beginning(s: &System) -> Vec<f64> {
    use super::layout::{PRESSURE, SPEED, TEMPERATURE};
    let net = s.net;
    let mut x = vec![0.0; s.at.size];
    // Pressure and the second unknown.
    let known = |n: usize| {
        let (p, t) = s.starts(n)?;
        Some((p, s.second_unknown(n, p, t)))
    };
    for group in crate::check::circuits(net) {
        let all: Vec<_> = group.iter().filter_map(|n| known(*n)).collect();
        let count = all.len().max(1) as f64;
        let p = all.iter().map(|k| k.0).sum::<f64>() / count;
        let t = all.iter().map(|k| k.1).sum::<f64>() / count;
        // Mixed as the ends and tanks are in the mean.
        let open: Vec<usize> = (group.iter().copied())
            .filter(|n| known(*n).is_some())
            .collect();
        for n in &group {
            let first = s.at.shares[*n];
            for k in 0..s.brought(*n).len() {
                let sum: f64 = open.iter().map(|o| s.brought(*o)[k]).sum();
                x[first + k] = match open.contains(n) {
                    true => s.brought(*n)[k],
                    false => sum / count,
                };
            }
        }
        for n in group {
            let (p, t) = known(n).unwrap_or((p, t));
            x[n] = p / PRESSURE;
            x[s.at.nodes + n] = t;
        }
    }
    for (k, shaft) in net.shafts.iter().enumerate() {
        let held = shaft.held.as_ref().map(|c: &Curve| c.at(0.0));
        x[s.at.shafts + k] = held.unwrap_or(shaft.start) / SPEED;
    }
    for (b, body) in net.bodies.iter().enumerate() {
        x[s.at.bodies + b] = body.start / TEMPERATURE;
    }
    for (c, control) in net.controls.iter().enumerate() {
        let kept = s.at.controls + 2 * c;
        x[kept] = control.start;
        x[kept + 1] = control.start;
    }
    for (m, mover) in net.movers.iter().enumerate() {
        x[s.at.movers + 2 * m] = mover.start() / s.units(m).0;
    }
    x
}
