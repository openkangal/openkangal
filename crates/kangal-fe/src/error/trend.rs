// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a watched value does as the elements get smaller: it settles, it
//! still changes, or it grows without limit; and the value it settles at.
//!
//! Everything rests on `v(h) = v0 + C h^p` through three steps. A value that
//! converges has a positive order `p`. A stress at a sharp inner corner or
//! the edge of a clamp has a negative one (or zero, for logarithmic growth):
//! there is no `v0` to wait for, however good the overall error looks.
//!
//! Design: `docs/design/error-estimate.md`.

/// A value followed through the steps.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Watched {
    pub value: f64,
    /// Where it was found; none for a value of the whole model.
    pub place: Option<[f64; 3]>,
    /// Element size there. Give it for a local value such as a peak stress;
    /// without it the number of nodes stands for the size.
    pub size: Option<f64>,
}

/// What a value does under refinement.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Behaviour {
    /// Fewer than two steps, or steps too alike to tell.
    Unknown,
    /// The last refinement changed it by less than the tolerance.
    Settled,
    /// It changes by more than the tolerance and nothing says it will not
    /// settle.
    Changing,
    /// It grows as the elements shrink, with no sign of an end: about as
    /// `size^-exponent`. No mesh gives a value here.
    Unbounded {
        place: Option<[f64; 3]>,
        exponent: f64,
    },
}

impl std::fmt::Display for Behaviour {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Behaviour::Unknown => write!(f, "not enough different meshes to judge the value"),
            Behaviour::Settled => write!(f, "the value has settled"),
            Behaviour::Changing => write!(f, "the value still changes with the mesh"),
            Behaviour::Unbounded { place, .. } => {
                write!(f, "the value grows without limit as the elements shrink")?;
                if let Some([x, y, z]) = place {
                    write!(f, ", at ({x:.4}, {y:.4}, {z:.4})")?;
                }
                write!(
                    f,
                    "; a sharp inner corner or the edge of a support does this"
                )
            }
        }
    }
}

/// The value expected on an infinitely fine mesh.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Extrapolation {
    pub value: f64,
    /// Half width of the band the value is expected in.
    pub uncertainty: f64,
    /// Observed order in the element size; none when the value swings and
    /// the last one is given with the range it swings in.
    pub order: Option<f64>,
}

/// Two steps count as different when the size changed by this factor.
const DIFFERENT: f64 = 1.12;
/// Below this order a rising value is taken to have no limit. Values that
/// converge do so with an order of one half or more, singular ones have an
/// order of zero or less.
pub(super) const NO_LIMIT_ORDER: f64 = 0.25;
/// Growth slower than `size^-0.1` (7 % per halving) is not called endless.
const LEAST_EXPONENT: f64 = 0.1;
/// Below this order the extrapolated value would be a guess.
const LEAST_ORDER: f64 = 0.5;
/// A higher observed order is an accident of the meshes.
const MOST_ORDER: f64 = 4.0;

/// Three steps, coarse to fine, as size and value.
pub(super) struct Triple {
    h: [f64; 3],
    pub(super) v: [f64; 3],
}

/// The element sizes that go with the values: the local ones if every step
/// has one and they shrink, else from the number of nodes.
fn sizes(steps: &[(usize, Watched)]) -> Vec<f64> {
    let global = || {
        steps
            .iter()
            .map(|(n, _)| (*n as f64).max(1.0).powf(-1.0 / 3.0))
            .collect::<Vec<_>>()
    };
    let local: Option<Vec<f64>> = steps
        .iter()
        .map(|(_, w)| w.size.filter(|h| *h > 0.0))
        .collect();
    match local {
        Some(h) if h.len() >= 2 && h[h.len() - 2] >= DIFFERENT * h[h.len() - 1] => h,
        _ => global(),
    }
}

/// The last step and the two before it whose sizes differ enough.
pub(super) fn triple(steps: &[(usize, Watched)]) -> Option<Triple> {
    let h = sizes(steps);
    let last = steps.len().checked_sub(1)?;
    let middle = (0..last).rev().find(|&i| h[i] >= DIFFERENT * h[last])?;
    let first = (0..middle).rev().find(|&i| h[i] >= DIFFERENT * h[middle])?;
    let at = [first, middle, last];
    Some(Triple {
        h: at.map(|i| h[i]),
        v: at.map(|i| steps[i].1.value),
    })
}

impl Triple {
    /// The order `p` with which `v0 + C h^p` passes through the three
    /// steps; `None` when the value turns back.
    pub(super) fn order(&self) -> Option<f64> {
        let [d1, d2] = [self.v[1] - self.v[0], self.v[2] - self.v[1]];
        let least = 1e-10 * self.v.iter().fold(0.0f64, |m, v| m.max(v.abs()));
        if d1 * d2 <= 0.0 || d1.abs() <= least || d2.abs() <= least {
            return None;
        }
        let (a, b) = ((self.h[0] / self.h[1]).ln(), (self.h[1] / self.h[2]).ln());
        // Ratio of the two changes; rises with p.
        let ratio = |p: f64| {
            if p.abs() < 1e-9 {
                a / b
            } else {
                (p * a).exp_m1() / -(-p * b).exp_m1()
            }
        };
        let (mut lo, mut hi) = (-10.0, 20.0);
        for _ in 0..80 {
            let mid = 0.5 * (lo + hi);
            if ratio(mid) < d1 / d2 {
                lo = mid;
            } else {
                hi = mid;
            }
        }
        Some(0.5 * (lo + hi))
    }

    /// `s` if the value grows about as `h^-s` from the second to the third
    /// step.
    fn exponent(&self) -> f64 {
        let [first, middle, last] = self.v.map(f64::abs);
        if first < middle && middle < last && first > 0.0 {
            (last / middle).ln() / (self.h[1] / self.h[2]).ln()
        } else {
            0.0
        }
    }

    fn unbounded(&self) -> Option<f64> {
        let exponent = self.exponent();
        let endless = self.order().is_some_and(|p| p < NO_LIMIT_ORDER);
        (endless && exponent >= LEAST_EXPONENT).then_some(exponent)
    }
}

/// Judge a value from its steps, `(nodes, value)`, oldest first. It counts
/// as settled when the last refinement changed it by at most
/// `tolerance_percent`.
pub fn behaviour(steps: &[(usize, Watched)], tolerance_percent: f64) -> Behaviour {
    if let Some(exponent) = triple(steps).and_then(|t| t.unbounded()) {
        return Behaviour::Unbounded {
            place: steps.last().and_then(|s| s.1.place),
            exponent,
        };
    }
    let h = sizes(steps);
    let Some(last) = steps.len().checked_sub(1) else {
        return Behaviour::Unknown;
    };
    let Some(before) = (0..last).rev().find(|&i| h[i] >= DIFFERENT * h[last]) else {
        return Behaviour::Unknown;
    };
    let (old, new) = (steps[before].1.value, steps[last].1.value);
    if (new - old).abs() <= tolerance_percent / 100.0 * new.abs() {
        Behaviour::Settled
    } else {
        Behaviour::Changing
    }
}

/// The value at element size zero, from the last three different steps.
/// `None` with fewer steps, and when the value has no limit or approaches it
/// too slowly to say.
pub fn extrapolate(steps: &[(usize, Watched)]) -> Option<Extrapolation> {
    let mut out = extrapolate_once(steps)?;
    // An older estimate that disagrees widens the band.
    if let Some(older) = extrapolate_once(&steps[..steps.len() - 1]) {
        if out.order.is_some() && older.order.is_some() {
            out.uncertainty =
                kangal_field::larger(out.uncertainty, (out.value - older.value).abs());
        }
    }
    Some(out)
}

fn extrapolate_once(steps: &[(usize, Watched)]) -> Option<Extrapolation> {
    let t = triple(steps)?;
    let Some(p) = t.order() else {
        let lo = t.v.iter().copied().fold(f64::INFINITY, f64::min);
        let hi = t.v.iter().copied().fold(f64::NEG_INFINITY, f64::max);
        return Some(Extrapolation {
            value: t.v[2],
            uncertainty: hi - lo,
            order: None,
        });
    };
    if p < LEAST_ORDER {
        return None;
    }
    let used = p.min(MOST_ORDER);
    let rest = (t.v[2] - t.v[1]) / ((t.h[1] / t.h[2]).powf(used) - 1.0);
    // Safety factors of the grid convergence index: 1.25 when the order is
    // believable, 3 when it is not.
    let safety = if (1.0..=MOST_ORDER).contains(&p) {
        1.25
    } else {
        3.0
    };
    Some(Extrapolation {
        value: t.v[2] + rest,
        uncertainty: safety * rest.abs(),
        order: Some(p),
    })
}
