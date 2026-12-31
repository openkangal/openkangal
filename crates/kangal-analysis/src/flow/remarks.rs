// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a reader of the numbers must know of the fluid and of the friction: where a value
//! is taken beyond the range it holds in.

use super::case::{FlowCase, FluidPlace, OneFluid, Stirred};
use super::compute::{down, FlowRoom};
use super::PER_MM;
use glam::DVec3;
use kangal_flow::{Flow, OverTemperature, Region};

/// A change of the viscosity or the density below this is not worth a word.
const WORTH: f64 = 0.05;
/// The Reynolds numbers of turbulent flow in passages between which the friction comes out
/// too high: docs/design/flow-core.md, "Measured".
const LOW: [f64; 2] = [2300.0, 2e4];

pub(super) fn remarks(of: &FlowRoom, flow: &Flow) -> Vec<String> {
    let mut out = Vec::new();
    // A gas that burns or is pressed together has laws of its own.
    if of.case.fire.is_none() && of.case.gas.is_none() {
        out.extend(warmth(of, flow));
        out.extend(boils(of, flow));
        out.extend(flow.pressed.map(pressed));
        out.extend(super::sheared::remarks(of, flow));
    }
    out.extend(friction(of));
    out.extend(super::layers::found(of, flow));
    out.extend(plate(of));
    out.extend(super::opinions::remarks(of, flow));
    out.extend(super::onset::remarks(of, flow));
    out.extend(super::dense::remarks(of, flow));
    out.extend(super::shine::remarks(of, flow));
    out
}

/// `turbulent-plate-liquid` and `plate-turns-by-stream` of the problems, worked out apart.
fn plate(of: &FlowRoom) -> Option<String> {
    let thin = of.stirred && of.case.cells.flat.is_some();
    (thin && matches!(of.case.place, FluidPlace::Around(_))).then(|| {
        "Friction of the turbulent layers on the bodies is off by 2 to 3 %, on a flat plate, where \
         the first cells lie at one wall unit: too low, by the quick equation too high"
            .to_owned()
    })
}

/// Within this factor of the Reynolds number at which a flow turns turbulent nobody knows
/// which it is.
const NEAR: f64 = 2.0;

/// What is to be known of the manner the flow was computed in: near the change from laminar to
/// turbulent (`most`), and without friction.
pub(super) fn manner(case: &FlowCase, reynolds: f64, most: f64) -> Option<String> {
    let near = reynolds > most / NEAR && reynolds < most * NEAR;
    match case.turbulence {
        Stirred::Told if near => Some(format!(
            "The Reynolds number is within a factor of two of {most:.0}, where such a flow turns \
             from laminar to turbulent; which of the two it is depends on how calm it arrives. \
             Compute it both ways and take the worse"
        )),
        Stirred::Frictionless => Some(
            "Computed without friction: walls let the fluid slide by. Pressures, lift and how the \
             flow divides are close where the layers at the walls are thin and it does not \
             separate; drag and losses are not told by it, and what it shows of them is the error \
             of the cells"
                .to_owned(),
        ),
        _ => None,
    }
}

/// A wall the cells do not know of: how thick it is, and what cells would know it.
pub(super) fn lost(region: &Region, what: &str) -> Option<String> {
    let t = region.thin.first()?;
    let (at, wall) = (t.at / PER_MM, down(t.wall / PER_MM));
    Some(format!(
        "{what} near ({:.1}, {:.1}, {:.1}) mm is missing in the flow, which passes where it \
         stands: it is {wall} mm thick there and the cells are {} mm. Take cells of {wall} mm",
        at.x,
        at.y,
        at.z,
        down(t.cell / PER_MM)
    ))
}

/// Holes in the flat face of an inlet or an opening that are none of it, by their middle, m.
pub(super) fn left_out(holes: &[DVec3]) -> Option<String> {
    let at = *holes.first()? / PER_MM;
    let many = match holes.len() {
        1 => "A hole in the face of an inlet or an opening leads".to_owned(),
        n => format!("{n} holes in the faces of inlets and openings lead"),
    };
    Some(format!(
        "{many} only from the outside to the outside, as the holes for bolts do, and nothing \
         flows there: near ({:.1}, {:.1}, {:.1}) mm",
        at.x, at.y, at.z
    ))
}

/// The coldest and the warmest fluid of number `number`, °C, walls included.
fn span(of: &FlowRoom, flow: &Flow, number: usize) -> Option<[f64; 2]> {
    let start = [f64::INFINITY, f64::NEG_INFINITY];
    let wider = |[l, h]: [f64; 2], t: f64| [l.min(t), h.max(t)];
    let several = !of.case.matter.others.is_empty();
    let cells = flow.temperature.iter().take(of.region.mesh.fluid);
    let out = if several {
        // By what passes: the rooms are known by their openings.
        let own = of.closed.openings.iter().filter(|o| o.fluid == number);
        let found = own.filter_map(|o| flow.opening(kangal_flow::Place::Opening(o.plane.id)));
        found.map(|v| v.temperature).fold(start, wider)
    } else {
        let walls = flow.walls.iter().map(|w| w.temperature);
        cells.copied().chain(walls).fold(start, wider)
    };
    (out[0].is_finite() && out[1].is_finite()).then_some(out)
}

fn warmth(of: &FlowRoom, flow: &Flow) -> Vec<String> {
    let matter = &of.case.matter;
    let count = 1 + matter.others.len();
    let own = |k: usize| {
        let name = match k {
            0 => "The fluid".to_owned(),
            k => matter.others[k - 1].name.clone(),
        };
        let span = span(of, flow, k)?;
        let fluid = of.case.fluid_of(k);
        match &fluid.changes.warmth {
            Some(w) => beyond(&name, w, span),
            None if k == 0 => matter.known.as_ref().and_then(|w| even(w, span, &fluid)),
            None => None,
        }
    };
    (0..count).filter_map(own).collect()
}

/// It gets colder or warmer than its values are known.
fn beyond(name: &str, w: &OverTemperature, [cold, warm]: [f64; 2]) -> Option<String> {
    let [low, high] = w.range();
    // Rounding is no reason.
    let off = (low - cold).max(warm - high);
    (off > 0.5).then(|| {
        format!(
            "{name} gets as cold as {cold:.0} °C and as warm as {warm:.0} °C, but its values are \
             known from {low:.0} to {high:.0} °C only: beyond that those of the end are taken"
        )
    })
}

/// It is computed with values of one temperature, though they differ.
fn even(w: &OverTemperature, [cold, warm]: [f64; 2], own: &OneFluid) -> Option<String> {
    let viscosity = [cold, warm].map(|t| w.viscosity(t));
    let density = [cold, warm].map(|t| w.density(t));
    let apart = |[a, b]: [f64; 2]| a.max(b) / a.min(b) - 1.0;
    if apart(viscosity).max(apart(density)) < WORTH {
        return None;
    }
    let holds = |t: f64| (w.viscosity(t) / own.fluid.viscosity - 1.0).abs() < WORTH;
    let within = range(holds, w.range(), own.fluid.viscosity, w);
    Some(format!(
        "The values of the fluid are taken at one temperature. Between {cold:.0} and {warm:.0} °C, \
         as it gets here, its viscosity differs by {:.0} % and its density by {:.0} %: loss and heat \
         are off by a part of that. The number holds within 5 % of the viscosity{within}; let the \
         values follow the temperature",
        100.0 * apart(viscosity),
        100.0 * apart(density),
    ))
}

/// The temperatures around that of the case at which `holds`, in words.
fn range(
    holds: impl Fn(f64) -> bool,
    [low, high]: [f64; 2],
    viscosity: f64,
    w: &OverTemperature,
) -> String {
    const STEPS: i32 = 400;
    let at = |i: i32| low + (high - low) * f64::from(i) / f64::from(STEPS);
    let off = |i: &i32| (w.viscosity(at(*i)) / viscosity).ln().abs();
    let nearest = (0..=STEPS).min_by(|a, b| off(a).total_cmp(&off(b)));
    let Some(middle) = nearest.filter(|i| holds(at(*i))) else {
        return String::new();
    };
    let first = (0..=middle).rev().take_while(|i| holds(at(*i))).last();
    let last = (middle..=STEPS).take_while(|i| holds(at(*i))).last();
    match first.zip(last) {
        Some((a, b)) => format!(" from {:.0} to {:.0} °C", at(a), at(b)),
        None => String::new(),
    }
}

/// The pressure of a closed room of gas.
fn pressed(by: f64) -> String {
    format!(
        "The room is closed, so the warm gas cannot leave it: its pressure rises to {by:.3} times \
         that of the study"
    )
}

/// A liquid under less than its vapour pressure would boil.
fn boils(of: &FlowRoom, flow: &Flow) -> Option<String> {
    let boils = of.case.matter.boils?;
    let cells = flow.pressure.iter().enumerate();
    let (cell, least) = cells.min_by(|a, b| a.1.total_cmp(b.1))?;
    let absolute = least + boils.around;
    let limit = boils.below.unwrap_or(0.0);
    if absolute >= limit {
        return None;
    }
    let at = of.region.mesh.centre[cell] / PER_MM;
    let place = format!("({:.1}, {:.1}, {:.1}) mm", at.x, at.y, at.z);
    let bar = |v: f64| format!("{:.3} bar", v / 1e5);
    let what = match boils.below {
        Some(below) => format!(
            "falls to {} absolute near {place}, below the {} at which the liquid boils",
            bar(absolute),
            bar(below)
        ),
        None => format!(
            "falls to {} absolute near {place}, less than nothing",
            bar(absolute)
        ),
    };
    Some(format!(
        "The pressure {what}, with {} around: there would be bubbles, which are not computed. Loss, \
         forces and flow hold only while all of the liquid stays above that pressure",
        bar(boils.around)
    ))
}

fn friction(of: &FlowRoom) -> Option<String> {
    let inside = !matches!(of.case.place, FluidPlace::Around(_));
    let low = (LOW[0]..LOW[1]).contains(&of.reynolds);
    (inside && of.stirred && low).then(|| {
        "At so low a Reynolds number the friction of a turbulent flow comes out too high: by 13 to \
         17 % at 10 000 in a smooth pipe. From 30 000 to a million it is within 3 %. Below about \
         4000 a flow may as well be laminar"
            .to_owned()
    })
}
