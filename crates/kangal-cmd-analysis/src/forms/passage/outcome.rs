// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the passage gave, as the numbers, the curves and the pictures of the study.

use super::{read, HOURS};
use crate::analysis::{FormCell, FormValues, Line, Load, SolvedBody, Values, Weight, PASSAGE};
use crate::analysis_fields::{Fields, Skin};
use crate::engines::{flow_step, Computed, Parts};
use kangal_analysis::flow::{
    Grade, OnSkin, RingCase, RingOutcome, RingPoint, RoomGrid, Skins, WallState,
};
use std::sync::Arc;

/// Of the power less than this found again, or so much more, is reported.
pub(super) const FOUND: f64 = 0.05;
/// Behind a wheel at a larger angle than this much of the head is swirl, rad.
const STEEP: f64 = 1.1;

pub(super) const SEEN: &str = "The flow is that of one passage, shown in all of them; speeds are \
                               those one sees who turns with the wheel";
pub(super) const FRICTION: &str = "Only the friction in the passage counts: what the outer side \
                                   of a disc and seals take is not in the power";

/// Which of `flows` is that of the study.
pub(super) fn asked(flows: impl Iterator<Item = f64>, flow: f64) -> usize {
    let off = |q: f64| (q - flow).abs();
    flows
        .enumerate()
        .min_by(|a, b| off(a.1).total_cmp(&off(b.1)))
        .map_or(0, |(i, _)| i)
}

pub(super) fn percent(part: Option<f64>) -> f64 {
    part.map_or(f64::NAN, |p| 100.0 * p)
}

/// J of a kg over the pull of the earth, m.
pub(super) fn head(rise: f64, density: f64) -> f64 {
    rise / (density * Load::GRAVITY)
}

/// A part in percent for a table.
pub(super) fn efficiency(part: Option<f64>) -> FormCell {
    part.map_or(FormCell::from("-".to_owned()), |e| {
        FormCell::from(100.0 * e)
    })
}

/// A point of the map of a machine.
pub(super) struct MapPoint {
    /// 1/min, and kg/s.
    pub speed: f64,
    pub mass: f64,
    /// Total pressure behind over that in front.
    pub ratio: f64,
    /// Given to the gas, W.
    pub power: f64,
    pub efficiency: Option<f64>,
}

/// The map in the columns a network takes: speed, mass flow, pressure ratio, efficiency
/// from 0 to 1. Of what takes power from the gas the ratio is that of the pressure in
/// front over that behind. Points without an efficiency are none of a machine.
pub(super) fn map(v: FormValues, points: &[MapPoint]) -> FormValues {
    let mut rows = Vec::new();
    let mut lines: Vec<Line> = Vec::new();
    for p in points {
        let Some(part) = p.efficiency else { continue };
        let ratio = if p.power < 0.0 {
            p.ratio.recip()
        } else {
            p.ratio
        };
        let good = [p.speed, p.mass, part].iter().all(|v| *v > 0.0);
        if !good || ratio.is_nan() || ratio < 1.0 {
            continue;
        }
        rows.push([p.speed, p.mass, ratio, part].map(FormCell::from).to_vec());
        let name = format!("{:.0} 1/min", p.speed);
        match lines.last_mut().filter(|l| l.0 == name) {
            Some(l) => l.1.push([p.mass, ratio]),
            None => lines.push((name, vec![[p.mass, ratio]])),
        }
    }
    if rows.is_empty() {
        return v;
    }
    lines
        .iter_mut()
        .for_each(|l| l.1.sort_by(|a, b| a[0].total_cmp(&b[0])));
    let is_drawn = lines.iter().any(|l| l.1.len() > 1);
    let v = v.table("map", rows);
    if is_drawn {
        v.chart("map", lines)
    } else {
        v
    }
}

fn values(case: &RingCase, flow: f64, out: &RingOutcome) -> FormValues {
    let density = case.fluid.density;
    let own = asked(out.points.iter().map(|p| p.flow), flow);
    let row = |p: &RingPoint| {
        vec![
            FormCell::from(p.flow * HOURS),
            FormCell::from(p.rise),
            FormCell::from(head(p.rise, density)),
            FormCell::from(p.power),
            efficiency(p.efficiency),
            FormCell::from(p.leaves_at),
        ]
    };
    let mut v = FormValues::of(&PASSAGE)
        .table("points", out.points.iter().map(row).collect())
        .first_shown(own);
    let Some(p) = out.points.get(own) else {
        return v;
    };
    v = v
        .number("rise", p.rise)
        .number("rise_static", p.rise_static)
        .number("head", head(p.rise, density))
        .number("power", p.power)
        .number("torque", p.torque)
        .number("efficiency", percent(p.efficiency))
        .number("leaves_at", p.leaves_at)
        .number("thrust", p.thrust)
        .number("tip_speed", 1e3 * out.tip_speed)
        .number("found_again", percent(p.found_again));
    v = read::numbers(v, density, out.radius, case.speed, p);
    v = read::by_rows(v, &[p]);
    if let Some(g) = p.pressed {
        v = v
            .number("mass", g.mass)
            .number("ratio", g.ratio)
            .number("warmer", g.total[1][1] - g.total[0][1])
            .number("heat", g.heat);
        let speed = case.speed.abs() * 30.0 / std::f64::consts::PI;
        let points = out.points.iter().filter_map(|p| {
            let g = p.pressed?;
            Some(MapPoint {
                speed,
                mass: g.mass,
                ratio: g.ratio,
                power: p.power,
                efficiency: p.efficiency,
            })
        });
        v = map(v, &points.collect::<Vec<_>>());
    }
    if out.points.len() > 1 {
        // By rising flow.
        let line = |name: &str, of: &dyn Fn(&RingPoint) -> Option<f64>| {
            let all = out.points.iter();
            let mut points: Vec<[f64; 2]> =
                all.filter_map(|p| Some([p.flow * HOURS, of(p)?])).collect();
            points.sort_by(|a, b| a[0].total_cmp(&b[0]));
            (name.to_owned(), points)
        };
        let rises = vec![
            line("total", &|p| Some(p.rise)),
            line("total to static", &|p| Some(p.rise_static)),
        ];
        let part = vec![line("total", &|p| p.efficiency.map(|e| 100.0 * e))];
        v = v.chart("rises", rises).chart("efficiencies", part);
    }
    said(v, p, out)
}

/// How far the numbers can be trusted.
pub(super) fn graded(v: FormValues, grade: Grade) -> FormValues {
    match grade {
        Grade::Good => v.say(Weight::Good, "The flow came to rest and is balanced."),
        Grade::Usable => v.say(
            Weight::Warning,
            "The numbers are fit for comparing wheels, not for a last value.",
        ),
        Grade::Doubtful => v.say(
            Weight::Critical,
            "The numbers are doubtful. A wheel far from the flow it is made for stalls and its flow \
             never comes to rest.",
        ),
    }
}

/// The most important first.
fn said(mut v: FormValues, p: &RingPoint, out: &RingOutcome) -> FormValues {
    v = graded(v, p.quality.grade);
    if let Some(found) = p.found_again.filter(|f| (f - 1.0).abs() > FOUND) {
        let text = format!(
            "{:.0} % of what the walls do to the fluid is found again behind the wheel: take \
             smaller cells.",
            100.0 * found
        );
        v = v.say(Weight::Warning, text);
    }
    if p.power > 0.0 && p.rise <= 0.0 {
        let text = "The wheel takes power and does not raise the pressure: look at the way it \
                    turns and where the fluid comes from.";
        v = v.say(Weight::Warning, text);
    }
    if p.leaves_at.abs() > STEEP {
        let text = "The fluid leaves more around the axis than on: the pressure of that motion \
                    is lost unless vanes or a scroll win it back.";
        v = v.say(Weight::Note, text);
    }
    v = read::holes_said(v, &[p]);
    for n in &out.notes {
        v = v.say(Weight::Warning, n.clone());
    }
    v
}

/// `flow`: that of the study, m³/s.
pub(super) fn computed(
    case: &RingCase,
    flow: f64,
    out: RingOutcome,
    bodies: Vec<SolvedBody>,
) -> Computed {
    let values = Values::Form(values(case, flow, &out));
    let mut notes = vec![SEEN.to_owned(), FRICTION.to_owned()];
    for p in &out.points {
        let doubts = p.quality.doubts.iter();
        notes.extend(doubts.map(|d| format!("{:.4} m³/h: {d}", p.flow * HOURS)));
    }
    let steps = out.points.into_iter();
    let steps = steps.map(|p| (p.flow * HOURS, p.on_skin, p.room, p.walls));
    Computed {
        values,
        elements: out.cells,
        meshes: Vec::new(),
        parts: Parts {
            bodies,
            joints: Vec::new(),
            notes,
        },
        fields: fields(out.skins, steps),
    }
}

/// The skin with a step for each point: its flow, m³/h, and its pictures.
pub(super) fn fields(
    skins: Skins,
    points: impl Iterator<Item = (f64, OnSkin, RoomGrid, Option<WallState>)>,
) -> Fields {
    let steps = points.map(|(at, on, room, walls)| {
        let mut step = flow_step(&skins, on, room, at);
        step.walls = walls.map(Arc::new);
        step
    });
    Fields {
        steps: steps.collect(),
        skin: Arc::new(Skin {
            nodes: skins.nodes.clone(),
            triangles: skins.triangles.clone(),
            parabolic: false,
            faces: skins.faces.clone(),
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What a network takes as the map of a machine comes out of the points, whichever way
    /// the power goes.
    #[test]
    fn a_map_has_ratios_above_one() {
        let of = |ratio: f64, power: f64, efficiency: Option<f64>| MapPoint {
            speed: 3000.0,
            mass: 0.2,
            ratio,
            power,
            efficiency,
        };
        let points = [
            of(1.5, 1e3, Some(0.8)),
            of(0.5, -1e3, Some(0.9)),
            of(0.9, 1e3, None),
        ];
        let v = map(FormValues::of(&PASSAGE), &points);
        let ratios: Vec<&FormCell> = v.tables["map"].iter().map(|r| &r[2]).collect();
        assert_eq!(ratios, [&FormCell::Number(1.5), &FormCell::Number(2.0)]);
        assert!(v.fits(&PASSAGE));
        assert!(map(FormValues::of(&PASSAGE), &[]).tables.is_empty());
    }
}
