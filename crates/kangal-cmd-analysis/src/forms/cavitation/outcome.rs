// SPDX-License-Identifier: AGPL-3.0-or-later
//! What came through and how much vapour there is, as numbers, curves, sentences and pictures.

use super::asked::Asked;
use crate::analysis::{
    FieldValues, FormCell, FormValues, SolvedBody, Values, Weight, CAVITATION, VAPOUR_SHARE,
};
use crate::analysis_fields::{Fields, Skin};
use crate::engines::{flow_step, BodyOf, Computed, Parts};
use crate::forms::particles::{M, PA};
use kangal_analysis::flow::CavityOutcome;
use std::sync::Arc;

/// A cell with more vapour than this cavitates.
const SEEN: f64 = 0.05;
/// So much less than without vapour is held back, percent.
const HELD: f64 = 3.0;
/// The flow swings more than this about its mean.
const SWINGS: f64 = 0.02;

pub(super) fn computed(asked: &Asked, ran: CavityOutcome, bodies: &[BodyOf]) -> Computed {
    let nan = f64::NAN;
    let mass: f64 = ran.ends.iter().map(|m| m.max(0.0)).sum();
    let less = ran.without.map(|w| 100.0 * (1.0 - mass / w));
    let density = asked.case.fluid.density;
    let drop = ran.drop.map(|[low, high]| high - low);
    // m³/h of water at 1 bar.
    let kv = drop.map(|d| 3600.0 * mass / density * (1e5 / d * density / 1000.0).sqrt());
    // Of the pressure ahead: what it lies above that of the vapour, over the drop.
    let number = ran
        .drop
        .map(|[low, high]| (high - asked.vapour.boils) / (high - low));
    let rows = asked.ends.iter().zip(&ran.ends);
    let rows = rows.map(|(name, m)| vec![FormCell::from(name.clone()), FormCell::from(*m)]);
    let line = |k: usize| ran.history.iter().map(|p| [p[0], p[k]]).collect::<Vec<_>>();
    let mut values = FormValues::of(&CAVITATION)
        .number("mass", mass)
        .number("less", less.unwrap_or(nan))
        .number("vapour", ran.vapour)
        .number("largest", 100.0 * ran.largest)
        .number("discharge", ran.discharge.unwrap_or(nan))
        .number("kv", kv.unwrap_or(nan))
        .number("number", number.unwrap_or(nan))
        .number("lowest", (ran.lowest + asked.around) / PA)
        .number("fastest", ran.fastest / M)
        .table("ends", rows.collect())
        .chart("mass", vec![("in".to_owned(), line(1))])
        .chart("vapour", vec![("in the room".to_owned(), line(2))]);
    let at = ran.lowest_at;
    let place = format!("({:.1}, {:.1}, {:.1}) mm", at.x, at.y, at.z);
    if ran.largest > SEEN {
        let held = match less {
            Some(l) if l > HELD => format!(
                " It holds back {l:.0} % of the flow: a lower pressure behind brings little or \
                 nothing more."
            ),
            Some(_) => " It hardly holds the flow back.".into(),
            None => String::new(),
        };
        values = values.say(
            Weight::Warning,
            format!(
                "The liquid boils: up to {:.0} % vapour, {:.3} mm³ in all, the lowest pressure at \
                 {place}. Where the bubbles fall together they are loud and wear the wall.{held}",
                100.0 * ran.largest,
                ran.vapour
            ),
        );
    } else {
        values = values.say_good(
            "the speed of the liquid",
            ran.fastest,
            format!(
                "The liquid does not boil: the lowest pressure is {:.4} MPa at {place}, that of \
                 its vapour {:.4} MPa.",
                (ran.lowest + asked.around) / PA,
                asked.boils / PA
            ),
        );
    }
    if !ran.stands {
        values = values.say(
            Weight::Warning,
            "The flow did not come to rest in the time it was followed: the numbers are the mean \
             of the last filling of the room.",
        );
    } else if ran.swings > SWINGS {
        values = values.say(
            Weight::Note,
            format!(
                "The flow swings by {:.0} % about its mean.",
                100.0 * ran.swings
            ),
        );
    }
    let mut notes = ran.notes.clone();
    notes.push(format!(
        "{} cells, {} steps, Reynolds number {:.0}, {}",
        ran.cells,
        ran.steps,
        ran.reynolds,
        match ran.stirred {
            true => "turbulent: eddies by their distance from the wall",
            false => "laminar",
        }
    ));
    notes.push(
        "vapour and liquid move as one, bubbles have one size, air dissolved in the liquid and the \
         wear of the wall are left out; the loss of the passage far behind the narrowest place is \
         rough"
            .into(),
    );
    let solved = (bodies.iter().zip(&ran.skins.of_bodies))
        .filter_map(|(b, [nodes, skin])| {
            Some(SolvedBody {
                body: b.id?,
                nodes: *nodes,
                skin: *skin,
            })
        })
        .collect();
    let mut step = flow_step(&ran.skins, ran.seen.flow.on_skin, ran.seen.flow.room, 0.0);
    step.forms = vec![FieldValues::plain(&VAPOUR_SHARE, ran.seen.vapour)];
    step.walls = Some(Arc::new(ran.walls));
    let skin = Skin {
        nodes: ran.skins.nodes,
        triangles: ran.skins.triangles,
        parabolic: false,
        faces: ran.skins.faces,
    };
    Computed {
        values: Values::Form(values),
        elements: ran.cells,
        meshes: Vec::new(),
        parts: Parts {
            bodies: solved,
            joints: Vec::new(),
            notes,
        },
        fields: Fields {
            skin: Arc::new(skin),
            steps: vec![step],
        },
    }
}
