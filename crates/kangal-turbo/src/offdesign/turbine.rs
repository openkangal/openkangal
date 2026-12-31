// SPDX-License-Identifier: AGPL-3.0-or-later
//! The flow through a turbine stage at any speed and pressure, by the mean
//! line: vanes, a wheel whose radius may change, and their throats, which
//! may choke.
//!
//! Dixon, Hall, *Fluid Mechanics and Thermodynamics of Turbomachinery*,
//! chapters 4 and 8. A row is an expansion with a loss coefficient on the
//! speed it ends with; behind a choked throat the flow goes on expanding and
//! turns away from the blades. The part of the relative inlet velocity
//! square to the blades is lost.

use crate::sizing::{Gas, Total};

/// Radii in m, areas in m², angles in rad from the meridional direction.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Turbine {
    /// Mean radius where the flow meets the wheel, and where it leaves it.
    pub inlet: f64,
    pub outlet: f64,
    /// Throat of the vanes and the annulus behind them.
    pub vane_throat: f64,
    pub inlet_area: f64,
    /// Angle of the relative flow the blades are made for, positive with
    /// the rotation.
    pub blade_in: f64,
    /// Throat of the wheel and the annulus behind it.
    pub throat: f64,
    pub outlet_area: f64,
    /// Loss over the energy of the speed a row ends with; with a `chord` that
    /// at a Reynolds number of 10⁵.
    pub vane_loss: f64,
    pub loss: f64,
    /// Of vanes and blades, m, where their loss changes with the Reynolds
    /// number (Soderberg: with its fourth root).
    pub chord: Option<f64>,
    /// The part of the work the gap over the blades leaves.
    pub kept: f64,
}

/// What the stage does.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Expansion {
    /// kg/s.
    pub flow: f64,
    /// J/kg; negative when the wheel has to be driven.
    pub work: f64,
    pub outlet: Total,
    /// Total pressure before over behind.
    pub ratio: f64,
    /// Total to total; 0 when it gives no work.
    pub efficiency: f64,
    /// Swirl angle behind the wheel, positive with the rotation.
    pub swirl: f64,
    /// Is a row choked?
    pub choked: bool,
}

/// The flow behind a row.
pub(super) struct Ended {
    pub speed: f64,
    pub t: f64,
    pub density: f64,
}

/// From `total` to the pressure `p` with the loss coefficient `loss`.
pub(super) fn expand(gas: &Gas, total: Total, p: f64, loss: f64) -> Ended {
    let left = (p / total.p).clamp(1e-6, 1.0).powf(gas.exponent());
    let square = 2.0 * gas.cp * total.t * (1.0 - left) / (1.0 + loss);
    let t = total.t - square / (2.0 * gas.cp);
    Ended {
        speed: square.sqrt(),
        t,
        density: p / (gas.r() * t),
    }
}

/// The loss coefficient of a row by the Reynolds number of the flow it ends
/// with at the pressure `p`. Below 10⁴ nothing is known, and it stays.
pub(super) fn lost(gas: &Gas, total: Total, p: f64, loss: f64, chord: Option<f64>) -> f64 {
    let Some(chord) = chord else { return loss };
    let e = expand(gas, total, p, loss);
    let reynolds = e.density * e.speed * chord / gas.viscosity(e.t);
    loss * (1e5 / reynolds.max(1e4)).powf(0.25)
}

/// The most of density times speed a row passes, and the pressure where.
fn most(gas: &Gas, total: Total, loss: f64) -> (f64, f64) {
    let carried = |p: f64| {
        let e = expand(gas, total, p, loss);
        e.density * e.speed
    };
    let (mut lo, mut hi) = (0.2 * total.p, total.p);
    for _ in 0..60 {
        let (a, b) = (lo + (hi - lo) / 3.0, hi - (hi - lo) / 3.0);
        if carried(a) > carried(b) {
            hi = b;
        } else {
            lo = a;
        }
    }
    (carried(lo), lo)
}

/// A row with its throat: the flow it passes and the flow behind it.
fn row(
    gas: &Gas,
    total: Total,
    p: f64,
    [loss, throat]: [f64; 2],
    chord: Option<f64>,
) -> (f64, Ended, bool) {
    let at = |p: f64| lost(gas, total, p, loss, chord);
    let mut own = at(p);
    let (mut most, critical) = self::most(gas, total, own);
    let choked = p <= critical;
    if choked && chord.is_some() {
        // Behind a choked throat nothing changes any more before it.
        own = at(critical);
        most = self::most(gas, total, own).0;
    }
    let behind = expand(gas, total, p, own);
    let carried = if choked {
        most
    } else {
        behind.density * behind.speed
    };
    (carried * throat, behind, choked)
}

/// Splits a velocity into the one through `area` that carries `flow` and
/// the one across.
fn split(e: &Ended, flow: f64, area: f64) -> (f64, f64) {
    let through = (flow / (e.density * area)).min(0.999 * e.speed);
    let across = (e.speed * e.speed - through * through).max(0.0).sqrt();
    (through, across)
}

struct Meeting {
    vanes: f64,
    wheel: f64,
    swirl: f64,
    behind: Ended,
    choked: bool,
}

impl Turbine {
    /// The rows when the pressure between them is `between`.
    fn meeting(&self, gas: &Gas, inlet: Total, speed: f64, between: f64, p: f64) -> Meeting {
        let (vanes, first, choked) = row(
            gas,
            inlet,
            between,
            [self.vane_loss, self.vane_throat],
            self.chord,
        );
        let (through, swirl) = split(&first, vanes, self.inlet_area);
        let (u, u_out) = (speed * self.inlet, speed * self.outlet);
        let relative = through.hypot(swirl - u);
        let off = ((swirl - u).atan2(through) - self.blade_in).clamp(-1.45, 1.45);
        let useful = (relative * off.cos()).powi(2) / (2.0 * gas.cp);
        // What the turning wheel sees; the change of radius adds to it.
        let seen = first.t + relative * relative / (2.0 * gas.cp);
        let moved = seen + (u_out * u_out - u * u) / (2.0 * gas.cp);
        let raise = |t: f64, from: f64| (t.max(0.05 * from) / from).powf(1.0 / gas.exponent());
        let total = Total {
            t: moved.max(0.05 * seen),
            p: between * raise(first.t + useful, first.t) * raise(moved, seen),
        };
        let (wheel, behind, also) = row(gas, total, p, [self.loss, self.throat], self.chord);
        Meeting {
            vanes,
            wheel,
            swirl,
            behind,
            choked: choked || also,
        }
    }

    /// At `speed`, rad/s, from the total state `inlet` to the static
    /// pressure `p` behind the wheel.
    pub fn expansion(&self, gas: &Gas, inlet: Total, speed: f64, p: f64) -> Expansion {
        let at = |between: f64| self.meeting(gas, inlet, speed, between, p);
        // The vanes pass more, the wheel less, the lower the pressure
        // between them.
        let (mut lo, mut hi) = (p.min(inlet.p), inlet.p);
        for _ in 0..70 {
            let mid = 0.5 * (lo + hi);
            let m = at(mid);
            if m.vanes > m.wheel {
                lo = mid;
            } else {
                hi = mid;
            }
        }
        let m = at(0.5 * (lo + hi));
        let flow = m.vanes.min(m.wheel);
        let (through, across) = split(&m.behind, flow, self.outlet_area);
        let u_out = speed * self.outlet;
        let leaving = u_out - across;
        let work = self.kept * (speed * self.inlet * m.swirl - u_out * leaving);
        let still = through.hypot(leaving).powi(2) / (2.0 * gas.cp);
        let raised = (1.0 + still / m.behind.t).powf(1.0 / gas.exponent());
        let outlet = Total {
            t: inlet.t - work / gas.cp,
            p: p * raised,
        };
        let ideal = gas.cp * inlet.t * (1.0 - (outlet.p / inlet.p).powf(gas.exponent()));
        Expansion {
            flow,
            work,
            outlet,
            ratio: inlet.p / outlet.p,
            efficiency: if ideal > 0.0 && work > 0.0 {
                (work / ideal).min(1.0)
            } else {
                0.0
            },
            swirl: leaving.atan2(through),
            choked: m.choked,
        }
    }
}
