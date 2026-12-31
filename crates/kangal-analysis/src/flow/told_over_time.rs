// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a reader must know of a flow over time: whether its start has died, whether the steps
//! and the time are enough, and how much of the swinging the cells see at all.

use super::begins::short;
use super::case::FluidPlace;
use super::compute::FlowRoom;
use super::course::{Course, CoursePoint, FlowTime};
use super::far_noise::heard;
use glam::DVec3;
use kangal_flow::{Flow, Marched};

/// Fewer steps in a swing than this smear it.
const STEPS_A_SWING: f64 = 40.0;
/// Fewer swings than this give no sure mean.
const SWINGS: f64 = 10.0;
/// Of the speed of sound.
const FAST: f64 = 0.3;

/// The force that swings most.
fn liveliest(course: &Course) -> usize {
    let half = |k: &usize| course.swing(|p| p.force[*k]).half;
    let most = (0..3).max_by(|a, b| half(a).total_cmp(&half(b)));
    most.unwrap_or(0)
}

pub(super) fn remarks(course: &Course, time: &FlowTime) -> Vec<String> {
    let mut out = Vec::new();
    let k = liveliest(course);
    let force = |p: &CoursePoint| p.force[k];
    let from = time.from();
    let still = course.swing(force).half == 0.0;
    match course.settles(force) {
        _ if still => {}
        Some(died) if died > from => out.push(format!(
            "The means begin at {} s, but the start of the flow is felt until about {} s: let them \
             begin then, and the flow run twice as long as that",
            short(from),
            short(died)
        )),
        Some(_) => {}
        None => out.push(format!(
            "The flow over time is too short for sure means: its force still creeps after half of \
             it. Let it run longer than {} s",
            short(2.0 * time.runs)
        )),
    }
    if let Some(beats) = course.swing(force).beats {
        let late: Vec<f64> = (course.points.iter())
            .map(|p| p.at)
            .filter(|at| *at > from)
            .collect();
        let whole = late.last().copied().unwrap_or(0.0) - from;
        let in_one = late.len() as f64 / (whole * beats);
        if in_one < STEPS_A_SWING {
            out.push(format!(
                "Only about {in_one:.0} steps follow each swing of {} Hz: at least {STEPS_A_SWING:.0} \
                 are wanted, or it comes out too weak and too slow. Take shorter steps, or let \
                 their error say how long they are",
                short(beats)
            ));
        }
        if whole * beats < SWINGS {
            out.push(format!(
                "The means are over {:.0} swings only: ten or more make them surer",
                whole * beats
            ));
        }
    }
    out
}

/// What the listener hears, into `course`, and what of it is to be known.
pub(super) fn heard_by(of: &FlowRoom, time: &FlowTime, course: &mut Course) -> Vec<String> {
    let Some(to) = &time.listener else {
        return Vec::new();
    };
    let nodes = of.skins.nodes.iter();
    let [low, high] = nodes.fold([DVec3::INFINITY, DVec3::NEG_INFINITY], |[l, h], p| {
        [l.min(*p), h.max(*p)]
    });
    let body = (0.5 * (low + high), (high - low).max_element());
    course.heard = heard(course, to, of.case.fluid.density, body);
    let Some(h) = &course.heard else {
        return vec![
            "No noise far away is told: the course is too short for eight pieces of a spectrum, \
             nothing swings towards the listener, or it sits at the body"
                .into(),
        ];
    };
    let mut out = vec![format!(
        "The noise far away is that of the force on the body in the open, without echoes. It holds \
         up to about {} Hz, where the body is a tenth of a wave; what broad noise small eddies \
         make is missing",
        short(h.holds_to)
    )];
    if h.tone.is_some_and(|t| t[0] > h.holds_to) {
        out.push("The strongest tone lies above that: the body is too large for this way".into());
    }
    let speed = match of.case.place {
        FluidPlace::Around(s) => s.velocity.length(),
        _ => 0.0,
    };
    if speed > FAST * to.sound {
        out.push("The stream is faster than 0.3 times the sound: its noise is told too low".into());
    }
    out
}

/// What the steps and the cells made of it.
pub(super) fn of_steps(of: &FlowRoom, ran: &Marched) -> Vec<String> {
    let mut out = Vec::new();
    if of.case.gas.is_some() {
        out.extend(of_gas(of, ran));
    } else if ran.forced > 0 {
        out.push(format!(
            "{} steps would have had to be shorter than a thousandth of the one typed: they were \
             taken with a larger error than wanted. Take larger cells where the flow is fastest, or \
             begin from the steady flow",
            ran.forced
        ));
    }
    let Some(means) = &ran.means else {
        return out;
    };
    let volume = &of.region.mesh.volume;
    let all = |v: &[f64]| v.iter().zip(volume).map(|(v, w)| v * w).sum::<f64>();
    let seen = all(&means.stir);
    let told = flow_model(&ran.flow).map_or(0.0, all);
    if seen > 1e-6 * all(&squares(&means.flow)) && told > 0.0 {
        out.push(format!(
            "Of the energy of all that swings the cells see {:.0} %, the rest is told by the \
             equations of the turbulence: these swallow eddies, so tones may be trusted, broad \
             noise and rare peaks may not",
            100.0 * seen / (seen + told)
        ));
    }
    out
}

/// Sound crosses no more cells than this in a step that shows its waves.
const WAVES: f64 = 1.5;

fn of_gas(of: &FlowRoom, ran: &Marched) -> Vec<String> {
    let mut out = vec![format!(
        "Sound crosses up to {:.1} cells in a step{}",
        ran.crossed,
        match ran.crossed > WAVES {
            true =>
                ": waves are smeared, and only what changes more slowly is right. For waves take \
                     so many more steps",
            false => ", so that waves are followed",
        }
    )];
    if ran.thrown > 0 {
        out.push(format!(
            "Steps did not settle and were halved, {} times in all: {} were made in place of those \
             typed{}",
            ran.thrown,
            ran.steps,
            match ran.forced {
                0 => String::new(),
                n => format!(
                    ", and {n} did not settle even at a sixteenth: take more steps, or larger cells \
                     where it is fastest"
                ),
            }
        ));
    }
    let quiet = of.case.gas.and_then(|g| g.quiet);
    out.push(match quiet {
        Some(part) if part < 0.05 => {
            "Open ends let waves out and hardly hold their pressure: the mean pressure may drift".into()
        }
        Some(part) => format!(
            "Open ends let waves out and hold their pressure by the factor {part}. No source confirms \
             the usual 0.25: compute with another when low tones matter"
        ),
        None if matches!(of.case.place, FluidPlace::Around(_)) => {
            "At the sides of the room the stream is that far away; waves leave there, but for a \
             small part"
                .into()
        }
        None => "Open ends hold their pressure and throw waves back, as the end of a pipe in the open \
                 does for low tones"
            .into(),
    });
    out
}

fn flow_model(flow: &Flow) -> Option<&[f64]> {
    flow.turbulence.as_ref().map(|t| &t.k[..])
}

/// Of the velocities, m²/s².
fn squares(flow: &Flow) -> Vec<f64> {
    flow.velocity.iter().map(|u| u.length_squared()).collect()
}

/// What of the settings does nothing where walls move.
pub(crate) fn where_walls_move(time: &FlowTime) -> Option<String> {
    let asked = time.by_error.is_some()
        || time.tone.is_some()
        || time.place.is_some()
        || time.listener.is_some();
    asked.then(|| {
        "Where parts move, all steps are alike, only the forces are followed, and no noise far away \
         is told"
            .to_owned()
    })
}
