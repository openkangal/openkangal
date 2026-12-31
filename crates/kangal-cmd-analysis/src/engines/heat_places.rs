// SPDX-License-Identifier: AGPL-3.0-or-later
//! Temperatures, heat and films that differ from place to place
//! (docs/design/values-by-place.md, "Heat").

use super::heat_loads::{amount, kelvin, refused, Site, PER_AREA};
use super::Job;
use crate::analysis::{Item, Load, Ready};
use crate::build::Shape;
use crate::values_by_place::of_heat;
use glam::DVec3;
use kangal_analysis::heat::{Amount, FaceAction, FilmField, HeatStructure, Moment, PlaceField};
use kangal_analysis::structure::BodyFace;
use kangal_analysis::AnalysisError;
use std::sync::Arc;

/// What `l` does to `faces`; `None`: it is the same everywhere on them.
pub(super) fn action(
    job: &Job,
    site: &Site,
    l: &Item<Load>,
    faces: &[BodyFace],
) -> Result<Option<FaceAction>, AnalysisError> {
    let on: Vec<(BodyFace, &Shape)> = (faces.iter())
        .filter_map(|f| Some((*f, *site.shapes.get(f.body)?)))
        .collect();
    let Some(ready) = of_heat(l, &on)? else {
        return Ok(None);
    };
    let per_area = |v: f64| v * PER_AREA;
    let field = |ready: Ready| PlaceField::new(move |p| ready.at(DVec3::from(p)));
    Ok(Some(match l.what {
        // The values are K above its own temperature.
        Load::FixedTemperature(t) => {
            FaceAction::TemperatureBy(field(ready), amount(job, l, t, kelvin))
        }
        Load::HeatFlux(times) => FaceAction::FluxBy(field(ready), amount(job, l, times, per_area)),
        Load::Convection {
            film,
            around,
            film_over_time,
        } => match film_over_time {
            true => films(
                &l.name,
                ready,
                amount(job, l, film, per_area),
                kelvin(around).into(),
            )?,
            false => films(
                &l.name,
                ready,
                per_area(film).into(),
                amount(job, l, around, kelvin),
            )?,
        },
        _ => return refused(&l.name, "it cannot differ from place to place"),
    }))
}

/// So many `times` the films of `ready`, mW/(mm²·K) for each of its units, in a
/// fluid at `around`, K. One of the two at most changes over time.
fn films(
    name: &str,
    ready: Ready,
    times: Amount,
    around: Amount,
) -> Result<FaceAction, AnalysisError> {
    let ready = Arc::new(ready);
    let field = |times: f64, around: f64| {
        let ready = ready.clone();
        FilmField::or_why(move |_, p| Ok([times * ready.at(DVec3::from(p))?, around]))
    };
    let start = |a: &Amount| a.at(Moment::From(0.0));
    let rows = match (&times, &around) {
        (Amount::Table(rows), _) | (_, Amount::Table(rows)) => rows,
        (Amount::Constant(times), Amount::Constant(around)) => {
            return Ok(FaceAction::ConvectionBy(field(*times, *around)));
        }
    };
    if rows.windows(2).any(|w| w[1][0] <= w[0][0]) {
        return refused(
            name,
            "its film differs from place to place: its table over time cannot jump then, give the \
             two values at times a little apart",
        );
    }
    let of_row = |row: &[f64; 2]| {
        let film = match &times {
            Amount::Table(_) => field(row[1], start(&around)),
            Amount::Constant(times) => field(*times, row[1]),
        };
        (row[0], film)
    };
    Ok(FaceAction::ConvectionOver(
        rows.iter().map(of_row).collect(),
    ))
}

/// Refuses temperatures by place on `structure`, whose walls a flow takes with
/// one temperature each.
pub(super) fn refuse_beside_a_flow(structure: &HeatStructure) -> Result<(), AnalysisError> {
    let by_place = |a: &FaceAction| matches!(a, FaceAction::TemperatureBy(..));
    match structure.conditions.iter().find(|c| by_place(&c.action)) {
        Some(c) => refused(
            &c.name,
            "its temperature differs from place to place, which a flow computed in turns with the \
             part does not know",
        ),
        None => Ok(()),
    }
}
