// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the two fluids did, as numbers, curves, sentences and pictures.

use super::asked::Asked;
use super::seen;
use crate::analysis::{FormCell, FormValues, Line, SolvedBody, Values, Weight, FREE_SURFACE};
use crate::engines::{BodyOf, Computed, Parts};
use crate::forms::particles::told::largest_force;
use crate::forms::particles::{M, PA};
use glam::DVec3;
use kangal_analysis::flow::{FreeOutcome, FreePoint};

/// More of the liquid than this went astray, or a cell got so far beyond full.
const ASTRAY: f64 = 1e-3;

/// How often the middle of the liquid goes to and fro, 1/s, along the axis it goes furthest;
/// `None` when it does not do so at least twice.
fn sways(curves: &[FreePoint]) -> Option<f64> {
    let along = |k: usize| -> Vec<[f64; 2]> {
        curves
            .iter()
            .map(|p| [p.at, p.middle.to_array()[k]])
            .collect()
    };
    let span = |c: &[[f64; 2]]| {
        let values = || c.iter().map(|p| p[1]);
        let low = values().fold(f64::INFINITY, f64::min);
        (low, values().fold(f64::NEG_INFINITY, f64::max))
    };
    let mut all: Vec<Vec<[f64; 2]>> = (0..3).map(along).collect();
    all.sort_by(|a, b| {
        let wide = |c: &[[f64; 2]]| span(c).1 - span(c).0;
        wide(b).total_cmp(&wide(a))
    });
    let curve = &all[0];
    let (low, high) = span(curve);
    let size = high - low;
    let mean = curve.iter().map(|p| p[1]).sum::<f64>() / curve.len() as f64;
    // Through the mean from one side well to the other, so that ripples do not count.
    let mut side = 0.0;
    let mut turns = Vec::new();
    for p in curve {
        let off = p[1] - mean;
        if off.abs() > 0.1 * size && off.signum() != side {
            if side != 0.0 {
                turns.push(p[0]);
            }
            side = off.signum();
        }
    }
    let known = turns.len() > 3 && size > 0.0;
    known.then(|| (turns.len() - 1) as f64 / (2.0 * (turns[turns.len() - 1] - turns[0])))
}

/// In how many places gas was shut in, and how much of it at the end.
fn shut_in(curves: &[FreePoint]) -> String {
    let most = curves.iter().map(|p| p.pockets).max().unwrap_or(0);
    if most == 0 {
        return "no gas was shut in at any time".into();
    }
    let litres = curves.last().map_or(0.0, |p| 1e3 * p.shut);
    format!(
        "gas was shut in and pressed back, in {most} places at most; {litres:.3} litres of it at \
         the end"
    )
}

pub(super) fn computed(asked: &Asked, ran: FreeOutcome, bodies: &[BodyOf]) -> Computed {
    let density = asked.case.liquid.density;
    let curves = &ran.curves;
    let line = |name: &str, of: &dyn Fn(&FreePoint) -> f64| -> Line {
        let points = curves.iter().map(|p| [p.at, of(p)]);
        (name.to_owned(), points.collect())
    };
    let names: Vec<&str> = asked.kept.iter().map(|b| bodies[*b].name).collect();
    let forces: Vec<Line> = (names.iter().enumerate())
        .map(|(b, name)| line(name, &|p| p.pushes[b][0].length()))
        .collect();
    let highest = |p: &FreePoint| p.highest.map(|h| [p.at, h]);
    let heights: Vec<[f64; 2]> = curves.iter().filter_map(highest).collect();
    let middles = [("along X", 0), ("along Y", 1), ("along Z", 2)]
        .map(|(name, k)| line(name, &|p| p.middle.to_array()[k]));
    let mut mass = vec![line("inside", &|p| density * p.liquid)];
    for (k, name) in asked.ends.iter().enumerate() {
        let mut sum = 0.0;
        let mut before: Option<[f64; 2]> = None;
        let points = curves.iter().map(|p| {
            if let Some([at, rate]) = before {
                sum += 0.5 * (rate + p.leaves[k]) * (p.at - at) * density;
            }
            before = Some([p.at, p.leaves[k]]);
            [p.at, sum]
        });
        mass.push((format!("left by {name}"), points.collect()));
    }
    let rows = names.iter().enumerate().map(|(b, name)| {
        let mean = curves.iter().map(|p| p.pushes[b][0]).sum::<DVec3>() / curves.len() as f64;
        let largest = forces[b].1.iter().map(|p| p[1]);
        let largest = largest.fold(0.0, kangal_field::larger);
        let mut row: Vec<FormCell> = vec![(*name).to_owned().into()];
        row.extend([mean.x, mean.y, mean.z, largest].map(FormCell::from));
        row
    });
    let nan = f64::NAN;
    let last = curves.last();
    let fastest = curves.iter().map(|p| p.fastest);
    let hardest = ran.hardest.iter().copied().filter(|p| p.is_finite());
    let mut values = FormValues::of(&FREE_SURFACE)
        .number(
            "highest",
            heights.iter().map(|p| p[1]).reduce(f64::max).unwrap_or(nan),
        )
        .number("fastest", fastest.fold(0.0, kangal_field::larger) / M)
        .number("hardest_push", hardest.reduce(f64::max).unwrap_or(nan) / PA)
        .number("largest_force", largest_force(&forces, 0.0))
        .number("inside", last.map_or(nan, |p| density * p.liquid))
        .number("filled", last.map_or(nan, |p| 100.0 * p.liquid / ran.room))
        .number("sways", sways(curves).unwrap_or(nan))
        .number("lost", 1e6 * ran.lost)
        .table("parts", rows.collect())
        .chart("height", vec![("surface".to_owned(), heights)])
        .chart("middle", middles.into())
        .chart("mass", mass);
    values = values.chart("force", forces);
    let pressed = |p: &FreePoint| p.pressed.map(|v| [p.at, v / PA]);
    let pockets: Vec<[f64; 2]> = curves.iter().filter_map(pressed).collect();
    if let Some(most) = pockets.iter().map(|p| p[1]).reduce(f64::max) {
        values = values
            .number("pocket", most)
            .chart("pockets", vec![("highest of all".to_owned(), pockets)]);
    }
    if ran.lost > ASTRAY || ran.beyond > ASTRAY {
        values = values.say(
            Weight::Warning,
            format!(
                "The amount of liquid is off by {:.2} % and a cell got {:.2} % beyond full or \
                 empty: take smaller cells, or do not trust the pressures.",
                100.0 * ran.lost,
                100.0 * ran.beyond
            ),
        );
    }
    let mut notes = asked.notes.clone();
    notes.extend(ran.notes.iter().cloned());
    notes.push(format!(
        "{} cells of {:.3} mm, {} steps; the walls bore most at {:.4} s",
        ran.cells, ran.cell, ran.steps, ran.strongest.0
    ));
    notes.push("eddies smaller than a cell are left out".into());
    notes.push(match &asked.case.cushion {
        Some(_) => shut_in(curves),
        None => "gas that is shut in keeps its volume, so a hit on it has no cushion".into(),
    });
    if asked.case.tension.is_none() {
        notes.push("surface tension is left out".into());
    }
    let bodies = (asked.kept.iter().zip(&ran.skins.of_bodies))
        .filter_map(|(b, [nodes, skin])| {
            Some(SolvedBody {
                body: bodies[*b].id?,
                nodes: *nodes,
                skin: *skin,
            })
        })
        .collect();
    let elements = ran.cells;
    let mut ran = ran;
    // The walls know the bodies as they take part in the study.
    for piece in &mut ran.strongest.1.pieces {
        piece.body = asked.kept[piece.body as usize] as u32;
    }
    let fields = seen::fields(ran, &mut notes);
    let last = fields.steps.len().saturating_sub(1);
    Computed {
        values: Values::Form(values.first_shown(last)),
        elements,
        meshes: Vec::new(),
        parts: Parts {
            bodies,
            joints: Vec::new(),
            notes,
        },
        fields,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sway_is_counted_and_ripples_are_not() {
        let at = |k: usize| {
            let t = 0.01 * k as f64;
            let turns = std::f64::consts::TAU * t;
            let ripple = 0.02 * (37.0 * turns).sin();
            FreePoint {
                at: t,
                middle: DVec3::new(5.0, 3.0 + (1.6 * turns).cos() + ripple, 0.0),
                ..FreePoint::default()
            }
        };
        let curve: Vec<FreePoint> = (0..400).map(at).collect();
        let told = sways(&curve).unwrap();
        assert!((told - 1.6).abs() < 0.03, "{told}");
        assert!(sways(&curve[..60]).is_none(), "less than two turns");
    }
}
