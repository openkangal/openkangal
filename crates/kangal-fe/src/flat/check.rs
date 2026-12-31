// SPDX-License-Identifier: AGPL-3.0-or-later
//! Refuses what cannot be computed, in words.

use super::{At, End, FlatCase, FlatError, FlatLoad, Slice, P2};

type Checked = Result<(), FlatError>;

fn value(good: bool, words: &str) -> Checked {
    match good {
        true => Ok(()),
        false => Err(FlatError::BadValue(words.into())),
    }
}

fn finite(all: &[f64]) -> bool {
    all.iter().all(|v| v.is_finite())
}

pub(super) fn check(case: &FlatCase) -> Checked {
    let round = case.slice == Slice::Round;
    match round {
        true => case.mesh.check_round()?,
        false => case.mesh.check()?,
    }
    let count = case.mesh.body_count();
    if case.bodies.len() < count {
        return Err(FlatError::BadReference(format!(
            "the material of body {}",
            case.bodies.len()
        )));
    }
    let positive = |v: f64| v > 0.0 && v.is_finite();
    match &case.slice {
        Slice::FlatStress { thickness } => value(
            thickness.len() == case.bodies.len() && thickness.iter().all(|t| positive(*t)),
            "each body needs a thickness above zero",
        )?,
        Slice::FlatStrain { depth } => value(positive(*depth), "the depth must be above zero")?,
        Slice::FlatEnds { depth, ends } => {
            value(positive(*depth), "the depth must be above zero")?;
            let given = ends.all().map(|e| match e {
                End::Held(v) | End::Loaded(v) => v,
            });
            let good = finite(&given) && finite(&ends.about);
            value(good, "the motion of the ends is not a number")?;
        }
        Slice::Round => {}
    }
    for b in &case.bodies {
        value(finite(&b.expansion), "the expansion is not a number")?;
        let good = b.density.is_none_or(|d| d >= 0.0 && d.is_finite());
        value(good, "the density of a material cannot be used")?;
        value(
            b.expansion[3] == 0.0 || !round,
            "a round body cannot shear by its warmth",
        )?;
    }
    if let Some(w) = &case.warmth {
        let fits = w.nodes.len() == case.mesh.nodes.len();
        value(fits, "there is not one temperature for each node")?;
        let good = finite(&w.nodes) && w.start.is_finite();
        value(good, "a temperature is not a number")?;
    }
    if let Some(all) = &case.grown {
        let fits = all.len() == case.mesh.triangles.len();
        value(fits, "there is not one free strain for each triangle")?;
        value(finite(all.as_flattened()), "a free strain is not a number")?;
    }
    for hold in &case.holds {
        match &hold.at {
            At::Line(name) => line(case, name)?,
            At::Node(n) => node(case, *n)?,
        }
        let good = hold.moves.iter().flatten().all(|v| v.is_finite());
        value(good, "a given displacement is not a number")?;
    }
    case.loads.iter().try_for_each(|l| load(case, l, round))
}

fn line(case: &FlatCase, name: &str) -> Checked {
    match case.mesh.sides.get(name) {
        Some(sides) if !sides.is_empty() => Ok(()),
        _ => Err(FlatError::BadReference(format!("the line {name}"))),
    }
}

fn node(case: &FlatCase, n: u32) -> Checked {
    match (n as usize) < case.mesh.nodes.len() {
        true => Ok(()),
        false => Err(FlatError::BadReference(format!("node {n}"))),
    }
}

fn load(case: &FlatCase, load: &FlatLoad, round: bool) -> Checked {
    let along = |force: &P2| {
        value(finite(force), "a load is not a number")?;
        value(
            !round || force[0] == 0.0,
            "on a round body a force outwards has no sum; give it as a pressure or a force \
             per area",
        )
    };
    let dense = || {
        let used = case.mesh.bodies.iter();
        let mut used = used.map(|b| case.bodies[*b as usize].density);
        value(
            used.all(|d| d.is_some()),
            "a load by mass needs the density of every material",
        )
    };
    match load {
        FlatLoad::Traction { line: name, force } => {
            line(case, name)?;
            value(finite(force), "a load is not a number")
        }
        FlatLoad::Pressure {
            line: name,
            pressure,
        } => {
            line(case, name)?;
            value(pressure.is_finite(), "a load is not a number")
        }
        FlatLoad::Force { line: name, force } => {
            line(case, name)?;
            along(force)
        }
        FlatLoad::Point { node: n, force } => {
            node(case, *n)?;
            along(force)
        }
        FlatLoad::Turning { about, speed } => {
            let good = speed.is_finite() && finite(about);
            value(good, "the turning is not a number")?;
            let axis = !round || *about == [0.0; 2];
            value(axis, "a round body turns about its own axis only")?;
            dense()
        }
        FlatLoad::Weight(force) => {
            value(finite(force), "a load is not a number")?;
            let axis = !round || force[0] == 0.0;
            value(
                axis,
                "the weight of a round body acts along its axis only; across it the load is not \
                 round",
            )?;
            dense()
        }
    }
}
