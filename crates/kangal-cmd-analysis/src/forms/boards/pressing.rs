// SPDX-License-Identifier: AGPL-3.0-or-later
//! Board Bending study: forces and holds as `kangal-boards` takes them, the
//! strain at each part as a table, and the bent board as a picture.

use super::body::{all_of, doubts, place, refused, BoardBody};
use super::picture::{at_corners, Drawn, On, Picture};
use super::shaking::{held, plate_of, text, under};
use crate::analysis::{
    FieldValues, FormCell, FormValues, Settings, Values, Weight, BOARD_NEEDLE, BOARD_PART,
    BOARD_PRESSED, BOARD_SAG, BOARD_SKIN,
};
use crate::analysis_fields::{Fields, Step};
use crate::engines::{BodyOf, Computed, Job, OnBodies, Outcome, Parts};
use kangal_analysis::{AnalysisError, Stage, Watch};
use kangal_boards::pressed::Press;
use std::sync::Arc;

pub(super) struct PressingEngine;

/// Strains are told in millionths.
const MILLION: f64 = 1e6;

fn press(s: &Settings) -> Press {
    Press {
        middle: [s.get("x"), s.get("y")],
        size: s.get("patch"),
        force: s.get("force"),
    }
}

/// `strains`: of each part, in millionths.
fn values(s: &Settings, names: &[&str], strains: &[f64], bent: f64, force: f64) -> FormValues {
    let allowed = s.get("allowed");
    let mut order: Vec<usize> = (0..names.len()).collect();
    order.sort_by(|a, b| strains[*b].total_cmp(&strains[*a]));
    let row = |i: &usize| -> Vec<FormCell> {
        let share = match allowed > 0.0 {
            true => (strains[*i] / allowed).into(),
            false => text("-"),
        };
        vec![text(names[*i]), strains[*i].into(), share]
    };
    let out = FormValues::of(&BOARD_PRESSED)
        .number("bent", bent)
        .number("pressed", force)
        .table("bent", order.iter().map(row).collect());
    let Some(&worst) = order.first() else {
        let text = "Add the parts of the board to see how much the bending strains their joints.";
        return out.say(Weight::Note, text);
    };
    let (name, strain) = (names[worst], strains[worst]);
    let out = out.number("strain", strain);
    if allowed <= 0.0 {
        let text = format!(
            "The board is strained most at {name}, by {strain:.0} millionths. How much a joint \
             bears depends on its size and on how fast the board is bent: type the limit of the \
             maker to have it judged."
        );
        return out.say(Weight::Note, text);
    }
    if strain > allowed {
        let text = format!(
            "The board is strained by {strain:.0} millionths at {name}, more than the {allowed:.0} \
             allowed: hold it closer to the forces, or press elsewhere."
        );
        return out.say(Weight::Critical, text);
    }
    let text = format!(
        "All joints bear it: the board is strained most at {name}, by {strain:.0} of the \
         {allowed:.0} millionths allowed."
    );
    out.say(Weight::Good, text)
}

impl OnBodies for PressingEngine {
    fn compute(&self, job: &Job, bodies: &[BodyOf], watch: &mut Watch) -> Outcome {
        let own = job.study.kind.form();
        let own = own.filter(|f| f.of.id == BOARD_PRESSED.id);
        let s = own
            .ok_or(AnalysisError::BadInput("the settings of the bending"))?
            .settings;
        if !(watch.stage)(Stage::Mesh) {
            return Err(AnalysisError::Stopped);
        }
        let body = BoardBody::of(job, bodies)?;
        let grid = body.grid(job, bodies)?;
        let material = bodies[body.number].material.as_deref();
        let material = material.ok_or(AnalysisError::BadInput("the material"))?;
        let step = grid.step[0].min(grid.step[1]);
        let holds = held(job, bodies, &body, step, s.get("guide"))?;
        let presses: Vec<Press> = all_of(job, &BOARD_NEEDLE).map(|(_, s)| press(&s)).collect();
        let parts: Vec<(&str, Settings)> = all_of(job, &BOARD_PART).collect();
        if !(watch.stage)(Stage::Solve) {
            return Err(AnalysisError::Stopped);
        }
        let bent = plate_of(job, &body, &grid, material).pressed(&holds, &presses, &watch.stopped);
        let bent = bent.map_err(refused)?;

        let names: Vec<&str> = parts.iter().map(|(name, _)| *name).collect();
        let strains: Vec<f64> = (parts.iter())
            .map(|(_, s)| MILLION * bent.strain_at(&place(s)))
            .collect();
        let corners = bent.corners();
        let down = |c: usize| corners[c].unwrap_or(0.0);
        let largest = kangal_field::largest(corners.iter().flatten().map(|h| h.abs()));
        let force = presses.iter().map(|p| p.force).sum();
        let mut values = values(&s, &names, &strains, largest, force);
        for doubt in doubts(job, &grid) {
            values = values.say(Weight::Warning, doubt);
        }

        let drawn: Vec<Drawn> = (parts.iter())
            .map(|(_, s)| Drawn {
                place: place(s),
                side: s.count("side"),
                height: s.get("height"),
            })
            .collect();
        let picture = Picture::of(&body, &grid, &drawn);
        // The mean of the corners of each cell under the parts.
        let row = grid.count[0] + 1;
        let middles: Vec<f64> = (0..grid.inside.len())
            .map(|n| {
                let [i, j] = grid.cell(n);
                let c = j * row + i;
                [c, c + 1, c + row, c + row + 1]
                    .map(down)
                    .iter()
                    .sum::<f64>()
                    / 4.0
            })
            .collect();
        let places: Vec<_> = parts.iter().map(|(_, s)| place(s)).collect();
        let sag = under(&grid, &places, &middles);
        let skin = at_corners(&grid, &bent.strains());
        let height = |on: &On| match *on {
            On::Board(_, c) => down(c),
            On::Part(p) => sag[p],
        };
        let strain = |on: &On| match *on {
            On::Board(_, c) => MILLION * skin[c],
            On::Part(p) => strains[p],
        };
        let heights: Vec<f64> = picture.on.iter().map(height).collect();
        let field = |of, all: Vec<f64>| FieldValues::plain(of, all);
        let only = Step {
            displacement: heights.iter().map(|h| body.axes.up * *h).collect(),
            forms: vec![
                field(&BOARD_SAG, heights.iter().map(|h| h.abs()).collect()),
                field(&BOARD_SKIN, picture.on.iter().map(strain).collect()),
            ],
            ..Step::default()
        };
        Ok(Computed {
            values: Values::Form(values),
            elements: grid.cells().count(),
            meshes: Vec::new(),
            parts: Parts {
                bodies: picture.solved(bodies[body.number].id),
                ..Parts::default()
            },
            fields: Fields {
                skin: Arc::new(picture.skin),
                steps: vec![only],
            },
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analysis::Filled;

    #[test]
    fn a_limit_is_judged_only_when_it_is_known() {
        let usual = Filled::usual(&BOARD_PRESSED);
        let of = |s: &Settings| values(s, &["U1", "U2"], &[200.0, 600.0], 0.4, 20.0);
        let open = of(&usual.settings);
        assert!(open.fits(&BOARD_PRESSED));
        assert_eq!(open.tables["bent"][0][0], text("U2"));
        assert_eq!(open.tables["bent"][0][2], text("-"));
        assert_eq!(open.said[0].weight, Weight::Note);
        let weight = |limit: f64| {
            let s = usual.with("allowed", limit).unwrap().settings;
            of(&s).said[0].weight
        };
        assert_eq!(weight(500.0), Weight::Critical);
        assert_eq!(weight(700.0), Weight::Good);
    }
}
