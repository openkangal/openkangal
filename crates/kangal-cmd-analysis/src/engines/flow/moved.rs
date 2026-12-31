// SPDX-License-Identifier: AGPL-3.0-or-later
//! Flows with parts that move in them, as told or as the flow pushes them (`Moved Part`,
//! docs/design/flow-structure.md).

use super::pushed_part::{at_rest, last_of, pushed, STAND_STAGES};
use super::{input, values, BodyOf, Computed, Job, Outcome, Parts};
use crate::analysis::{Item, Load, Settings, Study, MOVED_PART};
use crate::analysis_case::per_second;
use crate::build::Shape;
use crate::engines::turning_axis::line;
use crate::units::{NumberFormat, Quantity};
use glam::DVec3;
use kangal_analysis::flow::{FlowCase, FlowOutcome, Seal};
use kangal_analysis::flow_structure::{
    moving, pulses, stands, Mover, MoverPoint, Moves, MovingWalls, Way,
};
use kangal_analysis::structure::BodyFace;
use kangal_analysis::{AnalysisError, Watch};

fn moved(study: &Study) -> impl Iterator<Item = (&Item<Load>, Settings)> {
    study.loads.iter().filter_map(|l| match l.what {
        Load::Form(f) if f.of.id == MOVED_PART.id => Some((l, f.settings)),
        _ => None,
    })
}

/// Steps of the progress, when parts move.
pub(super) fn steps(study: &Study) -> Option<usize> {
    moved(study).next()?;
    match study.kind.flowing()?.time {
        Some(time) => Some(1 + time.steps as usize),
        None => Some(STAND_STAGES),
    }
}

/// How a part moves.
fn mover(
    l: &Item<Load>,
    s: &Settings,
    (on, density): (&[BodyFace], f64),
    (walls, shapes): (&[BodyOf], &[&Shape]),
) -> Result<Mover, AnalysisError> {
    let mut bodies: Vec<usize> = on.iter().map(|f| f.body).collect();
    bodies.sort_unstable();
    bodies.dedup();
    if bodies.is_empty() {
        return Err(input::refused(format!(
            "{} is on no face of a part",
            l.name
        )));
    }
    let turns = s.chosen("how") == "turns";
    let free = s.chosen("how") == "free";
    if free && s.chosen("course") != "flow" {
        return Err(input::refused(format!(
            "{}: a part that is free to move in all ways moves as the flow pushes it: choose that",
            l.name
        )));
    }
    let moves = match turns {
        _ if free => Moves::Freely,
        true => {
            let (through, along) = line(&l.name, s, shapes, on)?;
            Moves::About(through, along)
        }
        false => Moves::Along(match s.chosen("along") {
            "y" => DVec3::Y,
            "z" => DVec3::Z,
            _ => DVec3::X,
        }),
    };
    let course = match s.chosen("course") {
        "table" => {
            if l.rows.is_empty() {
                return Err(input::refused(format!(
                    "{} has no table of times yet",
                    l.name
                )));
            }
            // Degrees are typed.
            let unit = if turns { 1f64.to_radians() } else { 1.0 };
            Way::Told(l.rows.iter().map(|r| [r[0], unit * r[1]]).collect())
        }
        "steady" => Way::Steady(match turns {
            true => per_second(s.get("rate")),
            false => s.get("speed"),
        }),
        "flow" => Way::Pushed(pushed((&l.name, s), &bodies, walls, density)?),
        _ => {
            let far = s.get(if turns { "angle" } else { "way" });
            Way::Swings(far, s.get("frequency"))
        }
    };
    let seals = match s.is_on("shuts") {
        true => (bodies.iter())
            .map(|b| Seal {
                body: *b,
                faces: (on.iter().filter(|f| f.body == *b))
                    .map(|f| f.face)
                    .collect(),
                gap: s.get("gap"),
            })
            .collect(),
        false => Vec::new(),
    };
    Ok(Mover {
        bodies,
        moves,
        course,
        seals,
    })
}

/// A part that moves, with what else is told of it.
pub(super) struct Named {
    name: String,
    mover: Mover,
    /// Blades of a wheel that turns evenly.
    blades: Option<u32>,
}

/// The parts of `walls` that move, in a fluid of `density`, kg/m³.
pub(super) fn movers(
    job: &Job,
    walls: &[BodyOf],
    density: f64,
) -> Result<Vec<Named>, AnalysisError> {
    let shapes: Vec<&Shape> = walls.iter().map(|b| b.solid).collect();
    let one = |(l, s): (&Item<Load>, Settings)| {
        let on = input::faces(walls, &job.a.with_groups(&l.supports, &l.groups));
        let wheel = s.chosen("how") == "turns" && s.chosen("course") == "steady";
        Ok(Named {
            name: l.name.clone(),
            mover: mover(l, &s, (&on, density), (walls, &shapes))?,
            blades: wheel.then(|| s.count("blades") as u32),
        })
    };
    moved(job.study).map(one).collect()
}

/// A number in a sentence.
pub(super) fn short(v: f64) -> String {
    NumberFormat::default().result(Quantity::Real, v)
}

/// The largest of a number over time, without its sign.
fn most(all: &[MoverPoint], of: fn(&MoverPoint) -> f64) -> f64 {
    all.iter()
        .map(|p| of(p).abs())
        .fold(0.0, kangal_field::larger)
}

/// What comes again as the blades of a wheel pass, in words.
fn beats(n: &Named, all: &[MoverPoint]) -> Vec<String> {
    let (Some(blades), Way::Steady(rate)) = (n.blades, &n.mover.course) else {
        return Vec::new();
    };
    let [first, ..] = all else { return Vec::new() };
    let turns = rate.abs() / std::f64::consts::TAU;
    let of = |v: fn(&MoverPoint) -> f64| {
        let all: Vec<f64> = all.iter().map(v).collect();
        pulses(&all, first.at, turns, blades)
    };
    let name = &n.name;
    let Some(moment) = of(|p| p.turning) else {
        return vec![format!(
            "{name} has not turned once: a mean, and what swings as its blades pass, need a whole \
             turn, better two"
        )];
    };
    let told = |what: &str, unit: &str, p: &kangal_analysis::flow_structure::Pulses| {
        let [a, b, c] = p.beats.map(|b| short(b.strength));
        format!(
            "{what} {} {unit} in the mean, swinging by {a}, {b} and {c} {unit}",
            short(p.mean)
        )
    };
    let mut parts = vec![told("moment", "N·m", &moment)];
    let along: [fn(&MoverPoint) -> f64; 3] = [|p| p.push.x, |p| p.push.y, |p| p.push.z];
    for (way, v) in ["X", "Y", "Z"].iter().zip(along) {
        parts.extend(of(v).map(|p| told(&format!("force along {way}"), "N", &p)));
    }
    let mut out = vec![format!(
        "{name}, over its last turn: {}. The swings are those once, twice and three times as often \
         as a blade passes, {} Hz",
        parts.join("; "),
        short(turns * f64::from(blades))
    )];
    match moment.drifts {
        Some(d) if d > 0.02 => out.push(format!(
            "{name}: from the turn before to the last one the mean moment still changed by {} %: \
             let it turn longer",
            short(100.0 * d)
        )),
        None => out.push(format!(
            "{name} has turned less than twice: whether its mean has settled is not known"
        )),
        _ => {}
    }
    if moment.steps < 40.0 {
        out.push(format!(
            "{name}: only {} steps for each blade that passes: with 60 the swings come out within \
             1 %, with 20 they are 4 % too small",
            short(moment.steps)
        ));
    }
    out
}

/// What the flow did to a part, in words.
fn told(name: &str, m: &Mover, all: &[MoverPoint]) -> String {
    let mut before = 0.0;
    let mut work = 0.0;
    for p in all {
        work += p.power * (p.at - before);
        before = p.at;
    }
    let turning = match m.moves {
        Moves::About(..) => format!(
            ", a turning moment of {} N·m at most about its axis",
            short(most(all, |p| p.turning))
        ),
        Moves::Along(_) | Moves::Freely => String::new(),
    };
    format!(
        "{name}: the flow pushes with {} N at most{turning}. Moving it takes {} W at most \
         and {} J in all",
        short(most(all, |p| p.push.length())),
        short(most(all, |p| p.power)),
        short(work)
    )
}

pub(super) fn computed(
    job: &Job,
    walls: &[BodyOf],
    case: FlowCase,
    named: Vec<Named>,
    watch: &mut Watch,
) -> Outcome {
    let movers = named.iter().map(|n| n.mover.clone()).collect();
    let case = MovingWalls { flow: case, movers };
    let looks = |n: &Named| matches!(n.mover.course, Way::Pushed(_));
    if case.flow.time.is_none() && named.iter().any(looks) {
        let found = stands(&case, watch)?;
        let mut notes = at_rest(&named[0].name, &named[0].mover, &found.stand);
        notes.push(STIFF.into());
        return packed(
            job,
            walls,
            &case.flow,
            found.flow,
            (notes, vec![found.displacement]),
        );
    }
    let found = moving(&case, watch)?;
    let mut notes = Vec::new();
    for ((n, all), lacks) in named.iter().zip(&found.movers).zip(&found.lacks) {
        // A wrong number is not told: the doubts of the flow say why.
        if *lacks {
            notes.push(format!(
                "{}: the push on it, its moment and its work are not given, for too much of its \
                 skin is missing among the cells",
                n.name
            ));
            continue;
        }
        notes.push(told(&n.name, &n.mover, all));
        notes.extend(beats(n, all));
        if looks(n) {
            notes.push(last_of(&n.name, &n.mover, all));
        }
    }
    if found.apart > 0 {
        notes.push(format!(
            "In {} steps the flow and the parts it moves did not come to agree within {} tries: \
             take shorter steps before you trust the motion",
            found.apart, found.tries
        ));
    }
    if found.shut > 0 {
        notes.push(format!(
            "A gap was shut in {} steps: nothing passes there, not even a thin film",
            found.shut
        ));
    }
    notes.push("The force over time is that on the parts that move alone".into());
    let v = &found.volumes;
    notes.push(format!(
        "The parts sweep {} cm³. Of it {:.3} % got lost or was made where cells open and \
         close; in every step the fluid balances within {:.1e} of what passes",
        short(1e6 * v.swept),
        100.0 * v.part_lost(),
        found.mass
    ));
    if found.open > 0 {
        notes.push(format!(
            "In {} steps the flow did not come quite to rest within its rounds: more steps make \
             each easier",
            found.open
        ));
    }
    notes.push(STIFF.into());
    packed(
        job,
        walls,
        &case.flow,
        found.flow,
        (notes, found.displacement),
    )
}

const STIFF: &str = "The parts are stiff and the fluid cannot be pressed together: a valve that \
                     shuts at once gives a higher push than a real pipe, which gives way";

/// `displacement`: of each picture.
fn packed(
    job: &Job,
    walls: &[BodyOf],
    case: &FlowCase,
    out: FlowOutcome,
    (mut notes, displacement): (Vec<String>, Vec<Vec<DVec3>>),
) -> Outcome {
    notes.extend(out.notes.iter().cloned());
    notes.extend(input::remarks(job, case));
    notes.extend(out.quality.doubts.iter().cloned());
    let values = values::values(job, case, &out);
    let bodies = values::ranges(walls, &out);
    let elements = out.cells;
    let mut fields = values::fields(out);
    for (step, moved) in fields.steps.iter_mut().zip(displacement) {
        step.displacement = moved;
    }
    Ok(Computed {
        values,
        elements,
        meshes: Vec::new(),
        parts: Parts {
            bodies,
            joints: Vec::new(),
            notes,
        },
        fields,
    })
}
