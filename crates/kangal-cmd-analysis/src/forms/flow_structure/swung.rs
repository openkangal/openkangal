// SPDX-License-Identifier: AGPL-3.0-or-later
//! What flow and parts did together over time: how far a part swings and how often, what
//! the flow pushes with, and how well each step was agreed upon.

use super::outcome::short;
use crate::analysis::{FormCell, FormValues, ItemId, Values, Weight, FLOW_STRUCTURE};
use crate::analysis_fields::{Fields, Skin, Step};
use crate::analysis_structure::solved_bodies;
use crate::engines::{Computed, Job, Parts};
use glam::DVec3;
use kangal_analysis::flow::{Course, CoursePoint, Swing};
use kangal_analysis::flow_structure::{Swung, SwungMoment, SwungPoint};
use kangal_post::von_mises;
use std::sync::Arc;

/// Steps in a swing below which its frequency is off by more than about a percent.
const FEW: f64 = 40.0;
/// A swing that is larger at the end than in the middle by this part grows.
const GROWS: f64 = 1.1;

fn most(all: impl Iterator<Item = f64>) -> f64 {
    all.fold(0.0, kangal_field::larger)
}

/// The displacement of the place watched along the way it goes farthest.
fn along(points: &[SwungPoint]) -> (DVec3, Vec<[f64; 2]>) {
    let far = |p: &&SwungPoint| p.place.length();
    let way = points.iter().max_by(|a, b| far(a).total_cmp(&far(b)));
    let way = way.map_or(DVec3::X, |p| p.place.normalize_or(DVec3::X));
    let line = points.iter().map(|p| [p.at, p.place.dot(way)]).collect();
    (way, line)
}

fn swing(line: &[[f64; 2]]) -> Swing {
    let point = |p: &[f64; 2]| CoursePoint {
        at: p[0],
        force: DVec3::X * p[1],
        loss: 0.0,
        there: [0.0; 2],
    };
    let course = Course {
        points: line.iter().map(point).collect(),
        moments: Vec::new(),
        averages: Vec::new(),
        from: None,
        paced: None,
        heard: None,
    };
    course.swing(|p| p.force.x)
}

/// Half the way between the extremes in a part of the run.
fn half(line: &[[f64; 2]]) -> f64 {
    let all = || line.iter().map(|p| p[1]);
    let high = all().fold(f64::MIN, f64::max);
    let low = all().fold(f64::MAX, f64::min);
    match line.is_empty() {
        true => 0.0,
        false => 0.5 * (high - low),
    }
}

fn values(found: &Swung) -> FormValues {
    let points = &found.points;
    let stress = |m: &SwungMoment| most(m.stress.iter().map(von_mises));
    let (way, line) = along(points);
    let own = swing(&line);
    let with_loss = points.iter().any(|p| p.passes.0 != 0.0);
    let last = points.last().copied().unwrap_or_default();
    let mut out = FormValues::of(&FLOW_STRUCTURE)
        .number(
            "max_displacement",
            most(points.iter().map(|p| p.displacement)),
        )
        .number("max_von_mises", most(found.moments.iter().map(stress)))
        .number("force", most(points.iter().map(|p| p.force.length())))
        .number("force_stiff", found.first.force.length())
        .number("left", most(points.iter().map(|p| p.left)))
        .number("beats", own.beats.unwrap_or(f64::NAN))
        .number("mean", own.mean)
        .number("half", own.half);
    if with_loss {
        out = out.number("loss", last.passes.0);
    }
    let rows = found.moments.iter().map(|m| {
        let p = points.iter().find(|p| p.at >= m.at - 1e-12);
        let p = p.copied().unwrap_or_default();
        [m.at, p.displacement, stress(m), p.force.length()]
            .map(FormCell::from)
            .to_vec()
    });
    out = out.table("moments", rows.collect());
    let over = |of: &dyn Fn(&SwungPoint) -> f64| points.iter().map(|p| [p.at, of(p)]).collect();
    let axes = [("X", 0), ("Y", 1), ("Z", 2)];
    let force = axes.map(|(name, k)| (name.to_owned(), over(&|p| p.force[k])));
    out = out
        .chart("place", vec![(String::new(), line.clone())])
        .chart("force", force.to_vec());
    if with_loss {
        out = out.chart("loss", vec![(String::new(), over(&|p| p.passes.0))]);
    }
    said(out, found, (way, &line), own)
}

fn said(
    mut out: FormValues,
    found: &Swung,
    (way, line): (DVec3, &[[f64; 2]]),
    own: Swing,
) -> FormValues {
    let steps = found.points.len();
    let at = found.watched;
    out = out.say(
        Weight::Good,
        format!(
            "The place at ({:.1}, {:.1}, {:.1}) mm moves along ({:.2}, {:.2}, {:.2}); {}.",
            at.x,
            at.y,
            at.z,
            way.x,
            way.y,
            way.z,
            match own.beats {
                Some(f) => format!(
                    "in the later half it swings {} times a second by {} mm about {} mm",
                    short(f),
                    short(own.half),
                    short(own.mean)
                ),
                None => format!(
                    "in the later half it stands at {} mm on the average",
                    short(own.mean)
                ),
            }
        ),
    );
    let (middle, end) = (
        half(&line[steps / 3..2 * steps / 3]),
        half(&line[2 * steps / 3..]),
    );
    if middle > 0.0 && end > GROWS * middle {
        out = out.say(
            Weight::Critical,
            format!(
                "The swing grows, from {} to {} mm to each side in the last two \
                 thirds: the part may flutter in this flow. Follow it for longer.",
                short(middle),
                short(end)
            ),
        );
    }
    if let Some(f) = own.beats {
        let each = steps as f64 / (f * found.points[steps - 1].at);
        if each < FEW {
            out = out.say(
                Weight::Warning,
                format!(
                    "Only {each:.0} steps go into a swing: it dies away faster and is slower than \
                     in truth. {FEW:.0} or more tell it well."
                ),
            );
        }
    }
    if found.open > 0 {
        out = out.say(
            Weight::Critical,
            format!(
                "Not reached: in {} of {steps} steps flow and part did not agree within the \
                 rounds allowed. Allow more rounds or take shorter steps.",
                found.open
            ),
        );
    }
    let tries: usize = found.points.iter().map(|p| p.tries).sum();
    let v = &found.volumes;
    out = out.say(
        Weight::Note,
        format!(
            "Flow and part were asked {:.1} times a step. The walls swept {} cm³; {:.2} % of \
             it differs from what the cells opened and closed. The fluid itself balances within \
             {:.1e} of what passes.",
            tries as f64 / steps.max(1) as f64,
            short(1e6 * v.swept),
            100.0 * v.part_lost(),
            found.mass
        ),
    );
    out.say(
        Weight::Note,
        "The parts are held at rest in the steady flow past them and let go at time 0. They are \
         elastic, bend little and have no damping of their own; connections that can open stay \
         closed.",
    )
}

pub(super) fn computed(found: Swung, job: &Job, bodies: &[ItemId]) -> Computed {
    let values = Values::Form(values(&found));
    let steps = found.moments.into_iter().map(|m| Step {
        at: m.at,
        von_mises: m.stress.iter().map(von_mises).collect(),
        displacement: m.displacement,
        stress: m.stress,
        pressure: m.pressure,
        shear: m.shear,
        room: Some(Arc::new(m.room)),
        ..Step::default()
    });
    let steps = steps.collect();
    Computed {
        values,
        elements: found.elements,
        meshes: Vec::new(),
        parts: Parts {
            bodies: solved_bodies(bodies, &found.skins.bodies),
            joints: Vec::new(),
            notes: found.notes,
        },
        fields: Fields {
            steps,
            skin: Arc::new(Skin {
                nodes: found.skins.nodes,
                triangles: found.skins.triangles,
                parabolic: job.parabolic(),
                faces: Vec::new(),
            }),
        },
    }
}
