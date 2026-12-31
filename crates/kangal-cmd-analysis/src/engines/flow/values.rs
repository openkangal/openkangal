// SPDX-License-Identifier: AGPL-3.0-or-later
//! The numbers of a computed flow as the document keeps them, and its fields
//! for pictures.

use super::{BodyOf, Job};
use crate::analysis::{
    DropFilm, FieldValues, FireValues, FlowAverage, FlowCourse, FlowEnd, FlowGrade, FlowHeard,
    FlowPlace, FlowQualityValues, FlowSpectrum, FlowSteps, FlowSwing, FlowValues, GrainGroup,
    GrainValues, GrainWorn, GrainsDone, SolvedBody, StreamForce, Values, DROP_FILM, GRAIN_WORN,
};
use crate::analysis_fields::{Fields, Skin, Step};
use crate::analysis_sensors::ZERO_CELSIUS;
use glam::DVec3;
use kangal_analysis::flow::{
    Averaged, Course, Done, EndValue, FlowCase, FlowOutcome, FluidPlace, Grade, OnSkin, RoomGrid,
    Skins, Spectrum, Swing,
};
use std::sync::Arc;

/// Rounds kept for the chart, at most.
const CHARTED: usize = 400;

pub(super) fn values(job: &Job, case: &FlowCase, out: &FlowOutcome) -> Values {
    let density = case.fluid.density;
    let of_ends = job.study.loads.iter().filter(|l| l.what.is_of_flow());
    let end = |(item, e): (_, &EndValue)| FlowEnd {
        item,
        area: e.area,
        volume: e.volume,
        mass: e.mass,
        pressure: e.pressure,
        total_pressure: e.total_pressure,
        temperature: e.temperature,
        share: e.share,
        gases: e.gases,
    };
    let kelvin = &out.walls.temperature;
    let all = || kelvin.iter().copied().zip(&out.walls.pieces);
    let coldest = all().min_by(|a, b| a.0.total_cmp(&b.0));
    let warmest = all().max_by(|a, b| a.0.total_cmp(&b.0));
    let bodies = job.bodies().unwrap_or_default();
    // A wall that only closes the room must not pass for the part.
    let on = [coldest, warmest].into_iter().flatten();
    let on = on.filter_map(|(_, p)| Some(bodies.get(p.body as usize)?.name.to_owned()));
    let q = &out.quality;
    Values::Flow(FlowValues {
        ends: of_ends.map(|l| l.id).zip(&out.ends).map(end).collect(),
        stream: stream_force(job, case, out),
        force: out.force.into(),
        friction: out.friction.into(),
        moment: out.moment.into(),
        mach: out.mach,
        fastest: out.fastest,
        fastest_at: out.fastest_at.into(),
        pressures: out.pressure,
        heat: out.heat,
        temperatures: coldest
            .zip(warmest)
            .map(|(low, high)| [low, high].map(|t| t.0 - ZERO_CELSIUS)),
        temperatures_on: match bodies.len() {
            0 | 1 => Vec::new(),
            _ => on.collect(),
        },
        density,
        viscosity: case.fluid.viscosity,
        reynolds: out.reynolds,
        turbulent: out.stirred,
        quality: FlowQualityValues {
            grade: match q.grade {
                Grade::Good => FlowGrade::Good,
                Grade::Usable => FlowGrade::Usable,
                Grade::Doubtful => FlowGrade::Doubtful,
            },
            settled: q.settled,
            rounds: out.rounds.len() as u32,
            mass: q.mass,
            momentum: q.momentum,
            heat: q.heat,
            y_plus: q.y_plus,
        },
        rounds: charted(&out.rounds),
        course: (out.course.as_ref()).map(|c| course(c, case.time.and_then(|t| t.place))),
        fire: out.burnt.map(|b| FireValues {
            fed: b.fed,
            power: b.power,
            unburnt: b.unburnt,
            monoxide: b.monoxide,
            oxygen: b.oxygen,
            hottest: b.hottest,
            hottest_out: b.hottest_out,
            uneven: b.uneven,
        }),
        ice: out.ice.as_ref().map(super::ice::values),
        air: out.air.as_ref().map(super::air::values),
        grains: out.grains.as_ref().map(|g| GrainValues {
            caught: g.caught,
            left: g.left,
            lingers: g.lingers,
            dried: g.dried,
            done: g.done.as_ref().map(|d| grains_done(case, d)),
            hits: g.hits,
            stay: g.stay,
            bounces: g.bounces,
            by_size: (g.by_size.iter())
                .map(|g| GrainGroup {
                    sizes: g.sizes,
                    caught: g.caught,
                    left: g.left,
                })
                .collect(),
        }),
    })
}

fn grains_done(case: &FlowCase, d: &Done) -> GrainsDone {
    let wear = case.grains.as_ref().and_then(|g| g.acts?.wear);
    GrainsDone {
        amount: d.amount,
        push: d.push.into(),
        heat: d.heat,
        vapour: d.vapour,
        mean_left: d.mean_left,
        worn: d.worn.zip(wear).map(|(w, of)| GrainWorn {
            volume: w.volume,
            deepest: w.deepest,
            at: w.at.into(),
            hardness: of.hardness,
        }),
        film: d.film.map(|f| DropFilm {
            lands: f.lands,
            gathers: f.gathers,
            thickest: f.thickest,
            fastest: f.fastest,
        }),
    }
}

/// `place`: the one that was followed, mm.
fn course(c: &Course, place: Option<DVec3>) -> FlowCourse {
    let force = [0, 1, 2].map(|k| swing(c.swing(|p| p.force[k])));
    let doubt = [0, 1, 2].map(|k| c.doubt(|p| p.force[k]));
    let steps = c.paced.map(|p| FlowSteps {
        taken: p.steps as u32,
        thrown: p.thrown as u32,
        shortest: p.shortest,
        longest: p.longest,
    });
    let points = c.points.iter();
    let points = points.map(|p| [p.at, p.force.x, p.force.y, p.force.z, p.loss]);
    FlowCourse {
        force,
        history: charted(&points.collect::<Vec<_>>()),
        moments: c.moments.iter().map(|m| m.at).collect(),
        averages: (c.averages.iter())
            .map(|a| match a.shows {
                Averaged::Mean => FlowAverage::Mean,
                Averaged::Swing => FlowAverage::Swing,
                Averaged::Tone(f) => FlowAverage::Tone(f),
            })
            .collect(),
        from: c.from,
        doubt: match doubt {
            [Some(x), Some(y), Some(z)] => Some([x, y, z]),
            _ => None,
        },
        steps,
        place: place.map(|at| FlowPlace {
            at: at.into(),
            pressure: swing(c.swing(|p| p.there[0])),
            speed: swing(c.swing(|p| p.there[1])),
        }),
        spectrum: spectrum(c),
        noise: c.heard.map(|h| FlowHeard {
            far: h.far,
            level: h.level,
            tone: h.tone,
            power: h.power,
            holds_to: h.holds_to,
        }),
    }
}

fn swing(s: Swing) -> FlowSwing {
    FlowSwing {
        mean: s.mean,
        half: s.half,
        beats: s.beats,
    }
}

/// Of the force and of the pressure at the place that is followed; `None`: too short.
fn spectrum(c: &Course) -> Option<FlowSpectrum> {
    let along = [0, 1, 2].map(|k| c.spectrum(|p| p.force[k]));
    let [Some(x), Some(y), Some(z)] = along else {
        return None;
    };
    let there = c.spectrum(|p| p.there[0])?;
    let tones = [&x, &y, &z].map(|s| s.tone());
    let tone = tones.into_iter().flatten();
    let line = |i: usize| {
        let of = |s: &Spectrum| s.density[i];
        [x.frequency(i), of(&x), of(&y), of(&z), of(&there)]
    };
    // The line of frequency 0 has no place on the axis. Of a long course the strongest of each
    // few lines stays, so that no tone gets lost.
    let all: Vec<[f64; 5]> = (1..x.density.len()).map(line).collect();
    let force = |l: &[f64; 5]| l[1] + l[2] + l[3];
    let strongest = |few: &[[f64; 5]]| {
        let most = few.iter().max_by(|a, b| force(a).total_cmp(&force(b)));
        most.copied()
    };
    Some(FlowSpectrum {
        width: x.width,
        doubt: x.doubt(),
        lines: (all.chunks(all.len().div_ceil(CHARTED).max(1)))
            .filter_map(strongest)
            .collect(),
        tone: tone
            .max_by(|a, b| a.strength.total_cmp(&b.strength))
            .map(|t| [t.frequency, t.strength]),
    })
}

/// Some of all rounds or steps, evenly, with the last one.
fn charted<const N: usize>(all: &[[f64; N]]) -> Vec<[f64; N]> {
    let each = all.len().div_ceil(CHARTED).max(1);
    let last = all.len().saturating_sub(1);
    let kept = all.iter().enumerate();
    kept.filter(|(i, _)| (last - i) % each == 0)
        .map(|(_, r)| *r)
        .collect()
}

/// The force beside the pressure of the motion and the area in its way.
fn stream_force(job: &Job, case: &FlowCase, out: &FlowOutcome) -> Option<StreamForce> {
    let FluidPlace::Around(s) = case.place else {
        return None;
    };
    let seen = out.seen?;
    let push = 0.5 * case.fluid.density * s.velocity.length_squared() * seen;
    if push <= 0.0 {
        return None;
    }
    // Of a flow that swings the mean.
    let force = out.course.as_ref().map_or(out.force, |c| {
        DVec3::from_array([0, 1, 2].map(|k| c.swing(|p| p.force[k]).mean))
    });
    let way = s.velocity.normalize_or_zero();
    let up = -DVec3::from(job.study.kind.flowing()?.down.direction());
    let across = force.reject_from_normalized(way);
    let lift = match way.cross(up).length() > 0.5 {
        // Square to the stream, however it is turned.
        true => across.dot(up.reject_from_normalized(way).normalize_or_zero()),
        // Along the pull there is no up beside the stream.
        false => across.length(),
    };
    Some(StreamForce {
        seen,
        drag: force.dot(way) / push,
        lift: lift / push,
    })
}

/// Which nodes and triangles belong to which body; none for a single solid.
pub(super) fn ranges(bodies: &[BodyOf], out: &FlowOutcome) -> Vec<SolvedBody> {
    let all = bodies.iter().zip(&out.skins.of_bodies);
    all.filter_map(|(b, [nodes, skin])| {
        Some(SolvedBody {
            body: b.id?,
            nodes: *nodes,
            skin: *skin,
        })
    })
    .collect()
}

/// The skin with one step, or with one for each picture of the course.
pub(super) fn fields(out: FlowOutcome) -> Fields {
    let skins = out.skins;
    let mut steps: Vec<Step> = match out.course {
        Some(c) => {
            let first = c.averages.into_iter();
            let first = first.map(|a| step(&skins, a.on_skin, a.room, Step::OF_ALL));
            let then = c.moments.into_iter();
            let then = then.map(|m| step(&skins, m.on_skin, m.room, m.at));
            // The end last: others begin from it.
            first.chain(then).collect()
        }
        None => vec![step(&skins, out.on_skin, out.room, 0.0)],
    };
    if let Some(last) = steps.last_mut() {
        last.walls = Some(Arc::new(out.walls));
        let grains = out.grains.unwrap_or_default();
        let done = grains.done.unwrap_or_default();
        let on = [(&GRAIN_WORN, done.worn_on), (&DROP_FILM, done.film_on)];
        let known = on.into_iter().filter(|(_, all)| !all.is_empty());
        (last.forms).extend(known.map(|(form, all)| FieldValues::plain(form, all)));
        last.grains = grains.lines;
        let ice = out.ice.map(super::ice::fields).into_iter().flatten();
        let known = ice.filter(|(_, all)| !all.is_empty());
        (last.forms).extend(known.map(|(form, all)| FieldValues::plain(form, all)));
    }
    Fields {
        skin: Arc::new(Skin {
            nodes: skins.nodes,
            triangles: skins.triangles,
            parabolic: false,
            faces: skins.faces,
        }),
        steps,
    }
}

pub(crate) fn step(skins: &Skins, on: OnSkin, room: RoomGrid, at: f64) -> Step {
    let mut flux = Vec::with_capacity(on.flux.len());
    for (t, own) in skins.triangles.iter().zip(on.flux.chunks_exact(3)) {
        let [a, b, c] = t.map(|n| skins.nodes[n as usize]);
        let outward = (b - a).cross(c - a).normalize_or_zero();
        flux.extend(own.iter().map(|q| outward * *q));
    }
    Step {
        at,
        pressure: on.pressure,
        shear: on.shear,
        temperature: on.temperature,
        flux,
        film: on.film,
        room: Some(Arc::new(room)),
        ..Step::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_chart_keeps_the_last_round() {
        let all: Vec<[f64; 3]> = (0..1003).map(|i| [f64::from(i), 0.0, 0.0]).collect();
        let kept = charted(&all);
        assert!(kept.len() <= CHARTED && kept.len() > CHARTED / 2);
        assert_eq!(kept[kept.len() - 1][0], 1002.0);
        assert_eq!(charted(&all[..5]).len(), 5);
        assert!(charted::<3>(&[]).is_empty());
    }
}
