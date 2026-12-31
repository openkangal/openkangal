// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a fatigue case gives.

use crate::rainflow::Cycle;
use glam::DVec3;

/// How the life at a node came out.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    /// No cycle does damage.
    Endless,
    /// A life within the curve.
    Finite,
    /// A cycle lies above the first point of the S-N curve; its first slope
    /// goes on, so the life is a guess.
    AboveCurve,
    /// The mean stress alone reaches the strength: life 0.
    Broken,
}

/// Something to know about the whole result.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Note {
    /// The curve or the strain life values were estimated from the tensile
    /// strength, not measured.
    Estimated,
    /// The S-N curve does not say what holds below its last point; its last
    /// slope goes on there, on the safe side.
    CurveGoesOn,
    /// Cycles below the endurance limit do not count although larger ones do
    /// damage at this many nodes ([`crate::Below`] can change that).
    SmallCyclesFree(usize),
    /// The largest stress is above the yield strength at this many nodes:
    /// stress life does not hold there, strain life does.
    Yielding(usize),
    /// See [`State::AboveCurve`].
    AboveCurve(usize),
    /// See [`State::Broken`].
    Broken(usize),
    /// The largest pull is above the tensile strength at this many other
    /// nodes: they break at once, whatever the life says.
    AboveTensile(usize),
    /// At so many nodes in nearly pure shear the stress counts as a push, by
    /// very little. As a pull, the least safety among them would be this one,
    /// lower than that of the result, with this life.
    PushOrPull {
        nodes: usize,
        safety: f64,
        life: f64,
    },
}

/// The node with the smallest safety.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Worst {
    pub node: usize,
    pub life: f64,
    pub damage: f64,
    pub safety: f64,
}

/// One value for each node.
#[derive(Clone, Debug, PartialEq)]
pub struct FatigueResult {
    /// Repeats of the loading until failure; infinite: endless.
    pub life: Vec<f64>,
    /// The share of the life used after the wanted repeats; failure at 1.
    pub damage: Vec<f64>,
    /// The factor on the loads at which the wanted life is just reached;
    /// infinite without stress. When planes were searched, the least of all
    /// planes: with larger loads another one than `plane` can be the worst.
    pub safety: Vec<f64>,
    pub state: Vec<State>,
    /// The cycle that does the most damage: of the counted stress; with
    /// [`crate::Measure::CriticalShear`] of the shear on the plane.
    pub cycle: Vec<Cycle>,
    /// The normal of the plane with the most damage under the loads as they
    /// are, when planes were searched.
    pub plane: Option<Vec<DVec3>>,
    pub worst: Worst,
    pub notes: Vec<Note>,
}
