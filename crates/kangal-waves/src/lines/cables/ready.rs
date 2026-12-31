// SPDX-License-Identifier: AGPL-3.0-or-later
//! Pulses of common tests as published formulas, and a typed table. The standards
//! themselves set limits and a set-up besides; a formula stands for neither.

/// The two strokes of the current of a charged person at 4 kV: A, and s to rise and fall
/// (P. K. Katsivelis and others, Energies 3 (2010) 1728).
const STROKES: [[f64; 3]; 2] = [[16.6, 1.1e-9, 2e-9], [9.3, 12e-9, 37e-9]];
const STEEP: f64 = 1.8;
const CHARGED: f64 = 4000.0;
/// Of the surge that rises in 1.2 µs and is half in 50 µs: s, s, and what brings its
/// highest value to 1.
const SURGE: [f64; 3] = [68.2170e-6, 0.405_034e-6, 1.037_252];
/// Of the current that rises in 8 µs and is half in 20 µs: s, and 1/µs³.
const CURRENT: [f64; 2] = [3.911e-6, 0.012_435];

#[derive(Clone, Debug, PartialEq)]
pub enum Ready {
    /// Even up to a height in a time, s, then it stays.
    Ramp { height: f64, rise: f64 },
    /// The current, A, when a person charged to this voltage touches metal.
    Discharge { volts: f64 },
    /// The voltage of a surge on an open line, 1.2/50 µs, by its highest value.
    Surge { height: f64 },
    /// Its current into a short, 8/20 µs, A.
    SurgeCurrent { height: f64 },
    /// Rows of a time, s, and a value; before the first and after the last it stays.
    Table(Vec<[f64; 2]>),
}

fn stroke(t: f64, [current, rises, falls]: [f64; 3]) -> f64 {
    let top = (-(rises / falls) * (STEEP * falls / rises).powf(1.0 / STEEP)).exp();
    let x = (t / rises).powf(STEEP);
    current / top * x / (1.0 + x) * (-t / falls).exp()
}

impl Ready {
    /// At `t` s after its start; before it 0, of a table its first value.
    pub fn value(&self, t: f64) -> f64 {
        if let Ready::Table(rows) = self {
            let i = rows.partition_point(|r| r[0] <= t);
            return match (i.checked_sub(1).map(|k| rows[k]), rows.get(i)) {
                (Some([a, u]), Some([b, v])) => u + (v - u) * (t - a) / (b - a),
                (Some([_, v]), None) => v,
                (None, Some([_, v])) => *v,
                (None, None) => 0.0,
            };
        }
        if !(t > 0.0) {
            return 0.0;
        }
        match self {
            Ready::Ramp { height, rise } => height * (t / rise).min(1.0),
            Ready::Discharge { volts } => {
                volts / CHARGED * STROKES.iter().map(|s| stroke(t, *s)).sum::<f64>()
            }
            Ready::Surge { height } => {
                let [falls, rises, times] = SURGE;
                height * times * ((-t / falls).exp() - (-t / rises).exp())
            }
            Ready::SurgeCurrent { height } => {
                let [falls, times] = CURRENT;
                height * times * (t * 1e6).powi(3) * (-t / falls).exp()
            }
            Ready::Table(_) => 0.0,
        }
    }

    /// Is it a current, not a voltage?
    pub fn is_current(&self) -> bool {
        matches!(self, Ready::Discharge { .. } | Ready::SurgeCurrent { .. })
    }

    /// s: after this it changes slowly, or not at all.
    pub fn busy(&self) -> f64 {
        match self {
            Ready::Ramp { rise, .. } => *rise,
            Ready::Discharge { .. } => 100e-9,
            Ready::Surge { .. } => 10e-6,
            Ready::SurgeCurrent { .. } => 40e-6,
            Ready::Table(rows) => rows.last().map_or(0.0, |r| r[0]),
        }
    }

    /// s: about how long its fastest change takes.
    pub fn fastest(&self) -> f64 {
        match self {
            Ready::Ramp { rise, .. } => *rise,
            Ready::Discharge { .. } => 0.8e-9,
            Ready::Surge { .. } => 1.2e-6,
            Ready::SurgeCurrent { .. } => 8e-6,
            Ready::Table(rows) => {
                let steps = rows.windows(2).map(|w| w[1][0] - w[0][0]);
                steps.fold(f64::INFINITY, f64::min)
            }
        }
    }

    pub fn is_usable(&self) -> bool {
        match self {
            Ready::Ramp { height, rise } => height.is_finite() && *rise > 0.0 && rise.is_finite(),
            Ready::Discharge { volts: v }
            | Ready::Surge { height: v }
            | Ready::SurgeCurrent { height: v } => v.is_finite(),
            Ready::Table(rows) => {
                rows.len() > 1
                    && rows[0][0] >= 0.0
                    && rows.iter().flatten().all(|v| v.is_finite())
                    && rows.windows(2).all(|w| w[1][0] > w[0][0])
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Where `pulse` passes `value` between two times.
    fn passes(pulse: &Ready, value: f64, [mut a, mut b]: [f64; 2]) -> f64 {
        let up = pulse.value(b) > pulse.value(a);
        for _ in 0..200 {
            let m = 0.5 * (a + b);
            if (pulse.value(m) < value) == up {
                a = m;
            } else {
                b = m;
            }
        }
        0.5 * (a + b)
    }

    #[test]
    fn a_discharge_has_its_peak_and_its_charge() {
        let own = Ready::Discharge { volts: 4000.0 };
        let step = 1e-13;
        let top = (1..100_000).map(|i| i as f64 * step);
        let top = top.max_by(|a, b| own.value(*a).total_cmp(&own.value(*b)));
        let at = top.unwrap();
        let peak = own.value(at);
        assert!((peak - 14.9213).abs() < 1e-4 && (at - 1.460e-9).abs() < 1e-12);
        let [low, high] = [0.1, 0.9].map(|p| passes(&own, p * peak, [0.0, at]));
        assert!((high - low - 0.8110e-9).abs() < 1e-13);
        assert!((own.value(low + 30e-9) - 8.0112).abs() < 1e-4);
        assert!((own.value(low + 60e-9) - 4.0177).abs() < 1e-4);
        let n = 200_000;
        let h = 200e-9 / f64::from(n);
        let sum: f64 = (0..n).map(|i| own.value((f64::from(i) + 0.5) * h)).sum();
        assert!((sum * h - 581.2e-9).abs() < 0.05e-9, "{}", sum * h);
        assert!(own.is_current() && own.value(-1.0) == 0.0);
    }

    #[test]
    fn surges_rise_and_fall_as_their_names_say() {
        let own = Ready::Surge { height: 1.0 };
        let [falls, rises, _] = SURGE;
        let at = (falls / rises).ln() / (1.0 / rises - 1.0 / falls);
        assert!((own.value(at) - 1.0).abs() < 1e-6);
        let [low, high] = [0.3, 0.9].map(|p| passes(&own, p, [0.0, at]));
        let front = (high - low) / 0.6;
        let start = low - 0.3 * front;
        assert!((front - 1.2e-6).abs() < 1e-10, "{front}");
        let half = passes(&own, 0.5, [at, 1e-3]) - start;
        assert!((half - 50e-6).abs() < 1e-8, "{half}");

        let own = Ready::SurgeCurrent { height: 1.0 };
        let at = 3.0 * CURRENT[0];
        assert!((own.value(at) - 1.0).abs() < 2e-4);
        let [low, high] = [0.1, 0.9].map(|p| passes(&own, p * own.value(at), [0.0, at]));
        let front = 1.25 * (high - low);
        let start = low - 0.1 * (high - low) / 0.8;
        let half = passes(&own, 0.5 * own.value(at), [at, 1e-3]) - start;
        assert!((front - 8.023e-6).abs() < 1e-9 && (half - 19.938e-6).abs() < 2e-9);
    }

    #[test]
    fn a_table_is_followed() {
        let own = Ready::Table(vec![[1.0, 2.0], [3.0, 6.0]]);
        assert!(own.is_usable());
        let found = [0.0, 1.0, 2.0, 3.0, 9.0].map(|t| own.value(t));
        assert_eq!(found, [2.0, 2.0, 4.0, 6.0, 6.0]);
        assert!(!Ready::Table(vec![[1.0, 2.0], [1.0, 6.0]]).is_usable());
    }
}
