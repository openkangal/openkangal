// SPDX-License-Identifier: AGPL-3.0-or-later
//! Flat cells along the walls of a flow (docs/design/flow-layers.md): how high they are when
//! nobody types it, what became of them, and whether they were as low as wanted.

use super::case::{FlatCells, FlowCase, FluidPlace, Stirred};
use super::compute::{down, FlowRoom};
use super::conditions::Closed;
use super::skins::Rows;
use super::PER_MM;
use glam::DVec3;
use kangal_flow::{hand, Fineness, Flow, Fluid, Layers, Place, Region, Why};
use std::collections::BTreeMap;

/// No layer is more times as high as the one before when nobody types it.
const GROWTH: f64 = 1.2;
/// Of a passage, the part the layers reach into it from each side.
const INTO: f64 = 0.125;
/// How much higher than the layer that friction makes they are on a body.
const OVER: f64 = 1.2;
/// The part of the length of a body behind its front edge whose friction tells the first
/// height: farther behind there is less.
const FRONT: f64 = 0.1;
/// Reynolds number of the length of a body above which its layer counts as turbulent: the
/// model of the turbulence has it so from the front edge on.
const TURNS: f64 = 5e3;
/// Of the pieces of the walls, this part lies no higher than the wall distance told.
const MOST: f64 = 0.8;

/// Why a flow like this has none, whatever was asked for.
fn why_none(case: &FlowCase) -> Option<&'static str> {
    if case.gas.is_some() {
        Some("in a gas that is pressed together")
    } else if case.fire.is_some() {
        Some("where a fuel burns")
    } else if (case.warmth.heating()).is_some_and(|h| h.solid.is_some()) {
        Some("where the heat runs through the bodies too")
    } else if case.turbulence == Stirred::Frictionless {
        Some("without friction, which is all they are for")
    } else if !matches!(case.place, FluidPlace::Around(_)) && case.cells.section.is_none() {
        // In a round bore with five layers that run out before its ends the flow did not come to
        // rest, and its loss had the wrong sign. None at all is right to some per cent.
        Some(
            "in a hollow room in space yet: its flow would not come to rest where they run out \
             before the openings. The cells at the walls are cubes instead; a flat slice of it \
             can have thin layers",
        )
    } else {
        None
    }
}

/// The layers of `case`; `None`: it asks for none, or cannot have any.
pub(super) fn of(
    case: &FlowCase,
    closed: &Closed,
    rows: &Rows,
    (low, high): (DVec3, DVec3),
) -> Option<Layers> {
    let flat = case.cells.flat.as_ref()?;
    if why_none(case).is_some() {
        return None;
    }
    match flat {
        FlatCells::On {
            faces,
            first,
            growth,
            count,
        } => {
            let on = faces.iter().filter_map(|f| rows.wall(f.body, f.face));
            Some(Layers {
                first: first * PER_MM,
                growth: *growth,
                count: *count,
                faces: Some(on.collect()),
            })
            .filter(|l| l.faces.as_ref().is_some_and(|f| !f.is_empty()))
        }
        FlatCells::Found(units) => {
            let (kinematic, star, reach) = match case.place {
                FluidPlace::Around(s) => {
                    let speed = s.velocity.length();
                    let long = (high - low).dot(s.velocity.normalize_or_zero().abs());
                    on_body(case, speed, long)?
                }
                _ => in_passage(case, closed)?,
            };
            // The middle of the first is meant, so it is twice as high.
            let first = 2.0 * units * kinematic / star;
            (first < reach).then(|| Layers::up_to(first, reach, GROWTH))?
        }
    }
}

/// The fluid at this rate of shear, and its viscosity over its density.
fn fluid(case: &FlowCase, rate: f64) -> (Fluid, f64) {
    let own = case.fluid_of(0);
    let viscosity = own.viscosity(rate);
    let fluid = Fluid {
        viscosity,
        ..*own.fluid
    };
    (fluid, viscosity / own.fluid.density)
}

/// Viscosity over density, friction velocity and the height of all layers, in the narrowest
/// opening.
fn in_passage(case: &FlowCase, closed: &Closed) -> Option<(f64, f64, f64)> {
    let (re, bore) = (closed.reynolds(case), closed.narrowest());
    if !(re > 0.0 && bore.is_finite()) {
        return None;
    }
    let slow = re * fluid(case, 0.0).1 / bore;
    let (fluid, kinematic) = fluid(case, 8.0 * slow / bore);
    let star = hand::bore_star(&fluid, re * kinematic / bore, bore)?;
    Some((kinematic, star, INTO * bore))
}

/// The same on a body this long in a stream.
fn on_body(case: &FlowCase, speed: f64, long: f64) -> Option<(f64, f64, f64)> {
    let (fluid, kinematic) = fluid(case, speed / long.max(f64::MIN_POSITIVE));
    let turbulent = match case.turbulence {
        Stirred::Always => true,
        Stirred::Told => speed * long / kinematic > TURNS,
        Stirred::Never | Stirred::Frictionless => false,
    };
    let star = hand::plate_star(&fluid, speed, FRONT * long, turbulent)?;
    let layer = hand::plate_layer(&fluid, speed, long, turbulent)?;
    Some((kinematic, star, OVER * layer))
}

fn reason(why: Why) -> &'static str {
    match why {
        Why::Room => "corners and gaps leave them no room",
        Why::Opening => "inlets and openings end the wall",
        Why::Thin => "the wall is thinner than the cells",
        Why::Beside => "the face beside has none",
        Why::Turned => "their cells would have been turned over",
    }
}

/// What became of the flat cells that were asked for.
pub(super) fn told(case: &FlowCase, fine: &Fineness, region: &Region) -> Vec<String> {
    let Some(flat) = &case.cells.flat else {
        return Vec::new();
    };
    if let Some(why) = why_none(case) {
        return vec![format!(
            "The walls have no thin layers: a flow is not computed with them {why}"
        )];
    }
    let Some(own) = &fine.layers else {
        return vec![match flat {
            FlatCells::On { .. } => "The walls have no thin layers: none of the faces they are \
                                     on belongs to a body the flow meets"
                .to_owned(),
            FlatCells::Found(_) => "The walls have no thin layers: the flow is so slow that the \
                                    first would be higher than all of them should be, or its \
                                    speed is not known before"
                .to_owned(),
        }];
    };
    let Some(made) = &region.layers else {
        return vec![
            "The walls have no thin layers: not where walls move, nor where it is asked \
                     how a result changes with them"
                .to_owned(),
        ];
    };
    if made.given_up {
        return vec![
            "The walls have no thin layers: the cells did not close with them. Lower ones, or a \
             slightly different size of the cells, may do"
                .to_owned(),
        ];
    }
    let mut out = vec![format!(
        "Thin layers along the walls: {} of them, the first {} mm high, each next one {:.2} times \
         as high, {} mm together; {} flat cells",
        own.count,
        down(own.first / PER_MM),
        own.growth,
        down(own.total() / PER_MM),
        made.cells
    )];
    let all: f64 = made.faces.iter().map(|f| f.area).sum();
    let part = |of: &dyn Fn(&kangal_flow::LayeredFace) -> f64| -> f64 {
        made.faces.iter().map(|f| f.area * of(f)).sum::<f64>() / all.max(f64::MIN_POSITIVE)
    };
    let (full, lower) = (part(&|f| f.full), part(&|f| f.lower));
    if all > 0.0 && full < 0.99 {
        let mut why: BTreeMap<Why, f64> = BTreeMap::new();
        for (f, (w, share)) in (made.faces.iter()).flat_map(|f| f.why.iter().map(move |w| (f, w))) {
            *why.entry(*w).or_default() += f.area * share;
        }
        let mut why: Vec<(Why, f64)> = why.into_iter().collect();
        why.sort_by(|a, b| b.1.total_cmp(&a.1));
        let why: Vec<&str> = why.iter().take(3).map(|w| reason(w.0)).collect();
        let place = made.missing.first().map_or(String::new(), |(at, _)| {
            let at = *at / PER_MM;
            format!(", for one near ({:.1}, {:.1}, {:.1}) mm", at.x, at.y, at.z)
        });
        out.push(format!(
            "{:.0} % of the walls have all of the layers, {:.0} % lower ones and {:.0} % none{place}: \
             {}. Without them friction and heat are as good as the usual cells give them",
            100.0 * full,
            100.0 * lower,
            100.0 * (1.0 - full - lower).max(0.0),
            why.join(", ")
        ));
    }
    out
}

/// How far from the wall the first flat cells came to lie, in wall units, and how high the
/// first would have to be for what is wanted.
pub(super) fn found(of: &FlowRoom, flow: &Flow) -> Option<String> {
    let own = of.fine.fineness.layers.as_ref()?;
    let made = of.region.layers.as_ref().filter(|m| m.cells > 0)?;
    if !of.stirred {
        return None;
    }
    let on = |p: Place| matches!(p, Place::Wall(w) if made.faces.iter().any(|f| f.face == w && f.full > 0.5));
    let mut units: Vec<f64> = (flow.walls.iter())
        .filter(|w| on(w.place) && w.y_plus > 0.0)
        .map(|w| w.y_plus)
        .collect();
    units.sort_by(f64::total_cmp);
    let here = *units.get((MOST * units.len() as f64) as usize)?;
    let wanted = match of.case.cells.flat {
        Some(FlatCells::Found(units)) => units,
        // In the film, or well beyond it.
        _ if here < 10.0 => 1.0,
        _ => 40.0,
    };
    let said = format!(
        "On four fifths of the walls with thin layers the middle of the first is no farther than \
         y+ {here:.2}"
    );
    if (0.5..=2.0).contains(&(here / wanted)) {
        return Some(said);
    }
    Some(format!(
        "{said}; for {wanted:.0} the first would be {} mm high: type that in Thin Layers",
        down(own.first * wanted / here / PER_MM)
    ))
}
