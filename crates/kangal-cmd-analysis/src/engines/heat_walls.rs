// SPDX-License-Identifier: AGPL-3.0-or-later
//! Blown Surface, Turning Surface and Cooled Wall as convection given by place and time
//! (docs/design/heat.md): what the document says goes into the formulas of
//! `kangal_analysis::heat`.

use super::heat_loads::{Site, PER_AREA};
use super::turning_axis::line;
use super::Job;
use crate::analysis::{Filled, Item, Load, LoadForm, Settings};
use crate::analysis::{BLOWN_SURFACE, COOLED_WALL, TURNING_SURFACE};
use crate::analysis_case::per_second;
use glam::DVec3;
use kangal_analysis::course::sampled;
use kangal_analysis::flow::Fluid;
use kangal_analysis::heat::{
    air_above_sea, pressed_air, reach_along, water, Blown, BlownShape, Coefficient, CooledWall,
    Covering, FaceAction, FilmField, HoleRows, Turning, TurningShape,
};
use kangal_analysis::structure::BodyFace;
use kangal_analysis::AnalysisError;

/// Steps between two rows of a schedule: a film does not follow a speed evenly.
pub(super) const PIECES: usize = 8;

/// A film by place at one time, W/(m²·K) and K, and whether it is known there.
type Seen = dyn Fn(DVec3) -> ([f64; 2], bool) + Send + Sync;

fn refused<T>(name: &str, why: &str) -> Result<T, AnalysisError> {
    Err(AnalysisError::Condition(format!("{name}: {why}")))
}

/// What `l` does to `faces`, and what is to be said about it; `None` when it is
/// another load.
pub(super) fn action(
    job: &Job,
    site: &Site,
    l: &Item<Load>,
    faces: &[BodyFace],
) -> Result<Option<(FaceAction, Option<String>)>, AnalysisError> {
    let Load::Form(form) = l.what else {
        return Ok(None);
    };
    if form.of.id == BLOWN_SURFACE.id {
        return blown(&l.name, &form.settings).map(Some);
    }
    if form.of.id != TURNING_SURFACE.id && form.of.id != COOLED_WALL.id {
        return Ok(None);
    }
    let states = states(l, &form);
    if states.is_empty() {
        return refused(&l.name, "its table over time is empty");
    }
    let make: Box<dyn Fn(&[f64]) -> Box<Seen>> = if form.of.id == TURNING_SURFACE.id {
        let axis = line(&l.name, &form.settings, &site.shapes, faces)?;
        Box::new(move |row| turning(&form.settings, axis, row))
    } else {
        let from = first_row(site, l, &form.settings, faces)?;
        Box::new(move |row| cooled(&form.settings, from, row))
    };
    let over_time = job.study.kind.about().over_time;
    // Without time the part is as it ends up: under the last row.
    let used = match over_time {
        true => sampled(&states, PIECES),
        false => states[states.len() - 1..].to_vec(),
    };
    let known = used.iter().all(|row| {
        let seen = make(row);
        corners(site, faces).into_iter().all(|p| seen(p).1)
    });
    let note = (!known).then(|| {
        format!(
            "{}: the formula of its film was measured for other speeds or sizes; compare with a \
             flow case or a test before you rely on it",
            l.name
        )
    });
    let mut fields = used.iter().map(|row| (row[0], field(make(row))));
    let action = match (over_time && used.len() > 1, fields.next()) {
        (true, Some(first)) => {
            FaceAction::ConvectionOver([first].into_iter().chain(fields).collect())
        }
        (_, Some((_, only))) => FaceAction::ConvectionBy(only),
        (_, None) => return Ok(None),
    };
    Ok(Some((action, note)))
}

pub(super) fn known_water(name: &str, kelvin: f64) -> Result<Fluid, AnalysisError> {
    match water(kelvin) {
        Some(water) => Ok(water),
        None => refused(name, "water is known from 0 to 100 \u{b0}C only"),
    }
}

/// One film for all the faces, and its numbers in words.
fn blown(name: &str, s: &Settings) -> Result<(FaceAction, Option<String>), AnalysisError> {
    let (around, wall) = (s.get("around"), s.get("wall"));
    let at = |kelvin: f64| match s.chosen("fluid") {
        "air" => Ok(air_above_sea(kelvin, s.get("above_sea"))),
        "water" => known_water(name, kelvin),
        _ => Ok(fluid(s, kelvin, 0.0)),
    };
    let (shape, size) = match s.chosen("shape") {
        "plate" => (BlownShape::Plate, "along"),
        "stirred" => (BlownShape::StirredPlate, "along"),
        "rod" => (BlownShape::Rod, "diameter"),
        "ball" => (BlownShape::Ball, "diameter"),
        _ => (BlownShape::Bore, "diameter"),
    };
    let fluid = at(shape.taken_at(around, wall))?;
    let at_face = match shape {
        BlownShape::Ball => at(wall)?.viscosity,
        _ => fluid.viscosity,
    };
    let state = Blown {
        shape,
        speed: s.get("speed"),
        size: s.get(size),
        length: s.get("length"),
        fluid,
        at_face,
    };
    let found = match state.film() {
        Ok(found) => found,
        Err(why) => return refused(name, &why),
    };
    let note = format!(
        "{name}: a film of {:.1} W/(m\u{b2}\u{b7}K), at a Reynolds number of {:.0} and a Prandtl number of \
         {:.2}; such formulas are good to some 20 %",
        found.film, found.reynolds, found.prandtl
    );
    let action = FaceAction::Convection {
        film: Coefficient::OverTime((found.film * PER_AREA).into()),
        around: around.into(),
    };
    Ok((action, Some(note)))
}

fn field(seen: Box<Seen>) -> FilmField {
    FilmField::new(move |_, place| {
        let ([film, around], _) = seen(place.into());
        Some([film * PER_AREA, around])
    })
}

/// The rows of its schedule, or one at time 0 with the numbers typed, in the
/// columns of the schedule.
fn states(l: &Item<Load>, form: &Filled<LoadForm>) -> Vec<Vec<f64>> {
    let s = &form.settings;
    if s.is_on("over_time") {
        return l.rows.clone();
    }
    let get = |ids: &[&str]| ids.iter().map(|id| s.get(id)).collect::<Vec<f64>>();
    let mut row = vec![0.0];
    row.extend(match form.of.id == COOLED_WALL.id {
        true => get(&["gas_film", "gas", "coolant", "flux"]),
        false if s.chosen("shape") == "bore" => get(&["flow", "around", "pressure"]),
        false => get(&["speed", "around", "pressure"]),
    });
    vec![row]
}

pub(super) fn fluid(s: &Settings, kelvin: f64, pressure: f64) -> Fluid {
    if s.chosen("fluid") == "air" {
        return pressed_air(kelvin, pressure);
    }
    Fluid {
        density: s.get("density"),
        viscosity: 1e-3 * s.get("viscosity"),
        conductivity: s.get("conductivity"),
        heat_capacity: s.get("capacity"),
        expansion: 0.0,
    }
}

fn turning(s: &Settings, (point, along): (DVec3, DVec3), row: &[f64]) -> Box<Seen> {
    // With own values of the fluid the table has no pressure.
    let pressure = row.get(3).copied().unwrap_or_else(|| s.get("pressure"));
    let gap = s.get("gap");
    let (shape, speed) = match s.chosen("shape") {
        "disc" => (TurningShape::Disc, row[1]),
        "facing" => (TurningShape::Facing { gap }, row[1]),
        "shaft" => (TurningShape::Shaft, row[1]),
        "gap" => (TurningShape::Annulus { gap }, row[1]),
        _ => {
            let length = s.get("length");
            (
                TurningShape::Bore {
                    flow: row[1],
                    length,
                },
                0.0,
            )
        }
    };
    let state = Turning {
        shape,
        speed: per_second(speed),
        fluid: fluid(s, row[2], pressure),
        around: row[2],
        least: s.get("least"),
    };
    Box::new(move |p| {
        let film = state.film((p - point).cross(along).length());
        ([film.film, film.around], film.known)
    })
}

fn cooled(s: &Settings, (toward, from): (DVec3, f64), row: &[f64]) -> Box<Seen> {
    let state = CooledWall {
        gas_film: row[1],
        gas: row[2],
        coolant: row[3],
        flux: row[4],
        fluid: fluid(s, row[3], s.get("pressure")),
        holes: HoleRows {
            bore: s.get("bore"),
            length: s.get("length"),
            apart: s.get("apart"),
        },
        covering: match s.chosen("covering") {
            "rows" => Covering::Rows {
                mixing: s.get("mixing"),
                gas_flux: s.get("gas_flux"),
            },
            "given" => Covering::Given(s.get("share")),
            "even" => Covering::Even,
            _ => Covering::None,
        },
    };
    let known = state.picked_up().1;
    Box::new(move |p| (state.seen(p.dot(toward) - from), known))
}

/// The direction chosen as `toward`.
pub(super) fn toward(s: &Settings) -> DVec3 {
    match s.count("toward") {
        i @ 0..=2 => DVec3::AXES[i],
        i => -DVec3::AXES[(i - 3).min(2)],
    }
}

/// The way the gas goes, and where the faces begin along it.
fn first_row(
    site: &Site,
    l: &Item<Load>,
    s: &Settings,
    faces: &[BodyFace],
) -> Result<(DVec3, f64), AnalysisError> {
    let along = toward(s);
    let mut lowest = f64::MAX;
    for (body, meshed) in site.meshed.iter().enumerate() {
        let own: Vec<BodyFace> = faces.iter().filter(|f| f.body == body).copied().collect();
        if own.is_empty() {
            continue;
        }
        let Some([low, _]) = reach_along(meshed, &own, along) else {
            return refused(&l.name, "one of its faces is not on the mesh");
        };
        lowest = lowest.min(low);
    }
    Ok((along, lowest))
}

/// Places on the faces, enough to see whether a formula holds on them: the ends
/// of the edges around each.
fn corners(site: &Site, faces: &[BodyFace]) -> Vec<DVec3> {
    let of = |f: &BodyFace| {
        let solid = &site.shapes.get(f.body)?.solid;
        let edges = solid.faces.get(f.face)?.loops.iter().flatten();
        let ends = edges.map(|c| {
            let e = &solid.edges[c.edge];
            e.eval(e.t0)
        });
        Some(ends.collect::<Vec<DVec3>>())
    };
    faces.iter().filter_map(of).flatten().collect()
}
