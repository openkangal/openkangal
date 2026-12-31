// SPDX-License-Identifier: AGPL-3.0-or-later
//! Cross-sections of beams, shafts and columns.
//!
//! The part of a section that carries shear is after G. R. Cowper, The Shear
//! Coefficient in Timoshenko's Beam Theory, Journal of Applied Mechanics 33
//! (1966).

use crate::{choice, value, Given, Input, Proposed, Unit};
use std::f64::consts::PI;

pub(crate) const RECTANGLE: usize = 0;
const ROUND: usize = 1;

pub(crate) const SHAPE: Input = choice("section", "Section", &["Rectangle", "Round", "Tube"]);
pub(crate) const WIDTH: Input =
    value("width", "Width", Unit::Length, 20.0, Proposed::Middle).only("section", &[0]);
pub(crate) const HEIGHT: Input = value(
    "height",
    "Height, along the bending",
    Unit::Length,
    10.0,
    Proposed::Shortest,
)
.only("section", &[0]);
pub(crate) const OUTER: Input = value(
    "outer",
    "Outer diameter",
    Unit::Length,
    20.0,
    Proposed::Outside,
)
.only("section", &[1, 2]);
pub(crate) const INNER: Input = value(
    "inner",
    "Inner diameter",
    Unit::Length,
    10.0,
    Proposed::Bore,
)
.only("section", &[2]);

#[derive(Clone, Copy, Debug)]
pub(crate) struct Section {
    /// mm2.
    pub(crate) area: f64,
    /// Second moment of area of bending, mm4.
    pub(crate) inertia: f64,
    /// From the middle to the outermost point, mm.
    pub(crate) edge: f64,
    /// The largest size across, mm.
    pub(crate) size: f64,
    /// This part of the area carries shear.
    pub(crate) shear: f64,
}

/// The section with the inputs above.
pub(crate) fn section(g: &Given) -> Section {
    let nu = Some(g.get("poisson")).filter(|n| n.is_finite());
    let nu = nu.unwrap_or(0.3);
    let shape = g.choice("section");
    if shape == RECTANGLE {
        let (b, h) = (g.get("width"), g.get("height"));
        return Section {
            area: b * h,
            inertia: b * h.powi(3) / 12.0,
            edge: h / 2.0,
            size: h,
            shear: 10.0 * (1.0 + nu) / (12.0 + 11.0 * nu),
        };
    }
    let d = g.get("outer");
    let hole = if shape == ROUND { 0.0 } else { g.get("inner") };
    if hole >= d {
        return Section {
            area: f64::NAN,
            inertia: f64::NAN,
            edge: f64::NAN,
            size: d,
            shear: f64::NAN,
        };
    }
    let m = (hole / d).powi(2);
    let whole = (1.0 + m).powi(2);
    Section {
        area: PI / 4.0 * (d * d - hole * hole),
        inertia: PI / 64.0 * (d.powi(4) - hole.powi(4)),
        edge: d / 2.0,
        size: d,
        shear: 6.0 * (1.0 + nu) * whole / ((7.0 + 6.0 * nu) * whole + (20.0 + 12.0 * nu) * m),
    }
}
