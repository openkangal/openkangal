// SPDX-License-Identifier: AGPL-3.0-or-later
//! What melts under the beam, in words, tables and curves.

use super::{refuse, warmth, ZERO};
use crate::analysis::{FormCell, FormValues, Settings, Weight, MELTING};
use crate::material::Material;
use kangal_additive::formula::{Pool, PoolTracks, Shape};
use kangal_analysis::AnalysisError;

/// The largest unknown is how much of the power stays: also shown for these
/// parts of what was typed.
const STAYS: [f64; 3] = [0.7, 1.0, 1.3];
/// Deeper than half its width by this much, metal boils.
const BOILS: f64 = 1.5;

/// K at which `m` is all molten.
fn melts(s: &Settings, m: &Material) -> Result<f64, AnalysisError> {
    if s.chosen("melts_by") == "typed" {
        return Ok(s.get("melts"));
    }
    let own = m.full_data().melting_range();
    own.map(|(_, ends)| ends).map_err(|_| {
        refuse(format!(
            "{} does not say at what temperature it melts: type it",
            m.name
        ))
    })
}

pub(super) fn of(s: &Settings, m: &Material) -> Result<FormValues, AnalysisError> {
    let (plate, melts) = (s.get("plate"), melts(s, m)?);
    if melts <= plate {
        return Err(refuse(
            "the plate is as warm as the metal melts: nothing is left to melt",
        ));
    }
    let mean = 0.5 * (plate + melts);
    let [conducts, holds] = warmth(m, mean)?;
    let pool = |part: f64| Pool {
        power: s.get("power") * (0.01 * s.get("stays") * part).min(1.0),
        speed: s.get("speed"),
        conducts,
        holds,
        melts: melts - plate,
        // Four of them are the width of the spot.
        spot: 0.25 * s.get("spot"),
    };
    let tracks = PoolTracks {
        apart: s.get("apart"),
        layer: s.get("layer"),
    };
    let own = pool(1.0);
    let shape = own
        .shape()
        .ok_or_else(|| refuse("nothing melts: take more power, a smaller spot or a lower speed"))?;
    let row = |part: f64| {
        let pool = pool(part);
        let cells = pool.shape().map_or([f64::NAN; 5], |p| {
            [
                p.width,
                p.depth,
                p.behind,
                p.filled(&tracks),
                p.apart_at_most(tracks.layer),
            ]
        });
        let share = 100.0 * pool.power / s.get("power");
        let all = std::iter::once(share).chain(cells);
        // A pool there is none of has empty cells.
        let cell = |v: f64| match v.is_finite() {
            true => FormCell::from(v),
            false => FormCell::from("-".to_owned()),
        };
        all.map(cell).collect::<Vec<_>>()
    };
    let outline = |size: fn(&kangal_additive::formula::Edge) -> f64| {
        let ends = [[-shape.behind, 0.0], [shape.ahead, 0.0]];
        let inner = shape.edge.iter().map(|e| [e.x, size(e)]);
        std::iter::once(ends[0])
            .chain(inner)
            .chain([ends[1]])
            .collect::<Vec<_>>()
    };
    let values = FormValues::of(&MELTING)
        .number("width", shape.width)
        .number("depth", shape.depth)
        .number("behind", shape.behind)
        .number("gradient", shape.gradient)
        .number("cooling", shape.cooling)
        .number("filled", shape.filled(&tracks))
        .table("stays", STAYS.map(row).to_vec())
        .chart(
            "pool",
            vec![
                ("Half width".to_owned(), outline(|e| e.half_width)),
                ("Depth".to_owned(), outline(|e| -e.depth)),
            ],
        )
        .chart("sets", vec![("Cooling".to_owned(), sets(&shape))]);
    Ok(said(values, &shape, &tracks, &own, mean))
}

/// K/s where it sets behind its deepest place, over the depth.
fn sets(shape: &Shape) -> Vec<[f64; 2]> {
    let deepest = shape
        .edge
        .iter()
        .enumerate()
        .max_by(|a, b| a.1.depth.total_cmp(&b.1.depth))
        .map_or(0, |(k, _)| k);
    let behind = shape.edge[..=deepest].iter();
    let all = behind.map(|e| [e.depth, e.gradient * e.sets]);
    let mut out: Vec<[f64; 2]> = all.filter(|p| p[1] > 0.0).collect();
    out.sort_by(|a, b| a[0].total_cmp(&b[0]));
    out
}

fn said(
    values: FormValues,
    shape: &Shape,
    tracks: &PoolTracks,
    own: &Pool,
    mean: f64,
) -> FormValues {
    let filled = shape.filled(tracks);
    let most = shape.apart_at_most(tracks.layer);
    let values = match filled <= 1.0 {
        true => values.say(
            Weight::Good,
            format!(
                "The tracks melt into each other: they meet {:.3} mm deep, for a layer of {:.3} \
                 mm. Up to {most:.3} mm apart they still do.",
                shape.meets(tracks),
                tracks.layer
            ),
        ),
        false if most > 0.0 => values.say(
            Weight::Warning,
            format!(
                "Powder stays between the tracks: for this layer they may be {most:.3} mm apart \
                 at most, not {:.3} mm.",
                tracks.apart
            ),
        ),
        false => values.say(
            Weight::Warning,
            format!(
                "The pool is {:.3} mm deep and does not reach through a layer of {:.3} mm.",
                shape.depth, tracks.layer
            ),
        ),
    };
    let peak = own.above(glam::DVec3::ZERO);
    let values = match peak > BOILS * own.melts {
        true => values.say(
            Weight::Warning,
            "By heat conduction alone the middle gets far hotter than the metal melts. Where it \
             boils, the real pool is deeper than told here, and gas may stay in it.",
        ),
        false => values,
    };
    values
        .say(
            Weight::Note,
            format!(
                "Conduction alone in a thick plate: no flow in the pool, no heat of melting, and \
                 the values of the metal at {:.0} \u{b0}C everywhere.",
                mean - ZERO
            ),
        )
        .say(
            Weight::Note,
            "How much of the power stays is the least known value: the table shows what 30 % \
             less and more of it do. Measure the width of one track and set it so that both \
             agree.",
        )
}
