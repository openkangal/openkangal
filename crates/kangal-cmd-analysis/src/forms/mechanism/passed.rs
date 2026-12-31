// SPDX-License-Identifier: AGPL-3.0-or-later
//! What teeth, belts and cams passed on, and what wore, as the tables, the
//! curves and the words of the study.

use super::outcome::{Found, Peak};
use super::passed_on::{loud_at, shape_of};
use crate::analysis::{FormCell, Line, Weight};
use glam::DVec3;
use kangal_motion::{pin_wears, Along, By, Flanks, Moment, OnCam};

const HOUR: f64 = 3600.0;
/// Pushes below this part of the largest are none.
const NONE: f64 = 1e-9;
/// Belts that slide faster than this, mm/s, are told.
const SLIDES: f64 = 1.0;

/// How much stop or contact `by` pushes on body `body` at `m`.
fn pushed(m: &Moment, by: By, body: usize) -> f64 {
    let own = (m.applied.iter()).filter(|a| a.by == by && a.body == body);
    own.map(|a| a.force).sum::<DVec3>().length()
}

/// The forces of teeth along their line of action, of cams, and of the stops of
/// slides and the contacts that were met.
pub(super) fn pushes(found: &Found) -> Vec<Line> {
    let model = &found.asked.model;
    let teeth = model.teeth.iter().enumerate();
    let teeth = teeth.map(|(i, t)| (t.name.clone(), found.over(|m| m.teeth[i])));
    let cams = model.cams.iter().enumerate();
    let cams = cams.map(|(i, c)| (c.name.clone(), found.over(|m| m.cams[i])));
    let stops = model.stops.iter().enumerate();
    let stops = stops.filter(|(_, s)| s.along == Along::Slide);
    let stops = stops.map(|(i, s)| {
        let body = model.joints[s.joint].bodies[1];
        let course = found.over(|m| pushed(m, By::Stop(i), body));
        (format!("{}, stop", model.joints[s.joint].name), course)
    });
    let contacts = model.contacts.iter().enumerate().map(|(i, c)| {
        let course = found.over(|m| pushed(m, By::Contact(i), c.bodies[1]));
        (c.name.clone(), course)
    });
    let met = stops.chain(contacts);
    let met = met.filter(|l: &Line| l.1.iter().any(|p| p[1] > 0.0));
    teeth.chain(cams).chain(met).collect()
}

/// The largest and the smallest pull of a belt at a moment.
fn ends(pulls: &[f64]) -> [f64; 2] {
    let most = pulls.iter().copied().fold(0.0, kangal_field::larger);
    [most, pulls.iter().copied().fold(f64::INFINITY, f64::min)]
}

pub(super) fn pulls(found: &Found) -> Vec<Line> {
    let mut out = Vec::new();
    for (i, b) in found.asked.model.belts.iter().enumerate() {
        for (k, word) in ["tight", "slack"].into_iter().enumerate() {
            let course = found.over(|m| ends(&m.belts[i].pulls)[k]);
            out.push((format!("{}, {word}", b.name), course));
        }
    }
    out
}

fn least(course: &[[f64; 2]]) -> f64 {
    course.iter().map(|p| p[1]).fold(f64::INFINITY, f64::min)
}

fn teeth(found: &Found) -> Vec<Vec<FormCell>> {
    let model = &found.asked.model;
    let row = |(i, t): (usize, &kangal_motion::Teeth)| {
        let peak = Peak::of(&found.over(|m| m.teeth[i]));
        let force = peak.value.abs();
        let (cos, sin) = (t.pressure.cos(), t.pressure.sin());
        let not = || FormCell::from("-".to_owned());
        let stiff = match &t.flanks {
            Flanks::Give { stiffness, .. } => FormCell::from(stiffness.mean()),
            Flanks::Exact { .. } => not(),
        };
        vec![
            FormCell::from(t.name.clone()),
            FormCell::from(peak.value),
            FormCell::from(peak.at),
            FormCell::from(force * cos * t.helix.cos()),
            FormCell::from(force * sin),
            FormCell::from(force * cos * t.helix.sin().abs()),
            stiff,
            t.own_swing(model).map_or_else(not, FormCell::from),
        ]
    };
    model.teeth.iter().enumerate().map(row).collect()
}

fn belts(found: &Found) -> Vec<Vec<FormCell>> {
    let row = |(i, b): (usize, &kangal_motion::Belt)| {
        let most = Peak::of(&found.over(|m| ends(&m.belts[i].pulls)[0]));
        vec![
            FormCell::from(b.name.clone()),
            FormCell::from(most.value),
            FormCell::from(most.at),
            FormCell::from(least(&found.over(|m| ends(&m.belts[i].pulls)[1]))),
            FormCell::from(slides(found, i)),
        ]
    };
    found
        .asked
        .model
        .belts
        .iter()
        .enumerate()
        .map(row)
        .collect()
}

/// The fastest belt `i` slides on a wheel.
fn slides(found: &Found, i: usize) -> f64 {
    let fast = |m: &kangal_motion::Moment| {
        let all = m.belts[i].slides.iter().map(|v| v.abs());
        kangal_field::largest(all)
    };
    Peak::of(&found.over(fast)).value
}

fn cams(found: &Found) -> Vec<Vec<FormCell>> {
    let row = |(i, c): (usize, &kangal_motion::Cam)| {
        let course = found.over(|m| m.cams[i]);
        let most = Peak::of(&course);
        let [lean, sharpest] = shape_of(c, found.asked.acting.rollers[i]);
        vec![
            FormCell::from(c.name.clone()),
            FormCell::from(most.value),
            FormCell::from(most.at),
            FormCell::from(least(&course)),
            FormCell::from(lean),
            FormCell::from(sharpest),
        ]
    };
    found.asked.model.cams.iter().enumerate().map(row).collect()
}

fn wear(found: &Found) -> Vec<Vec<FormCell>> {
    let lasted = found.ran.moments.last().map_or(0.0, |m| m.time);
    let row = |&(j, pin, wears): &(usize, [f64; 2], f64)| {
        let worn = pin_wears(found.ran, j, pin, wears);
        // mm to µm.
        let depth = 1000.0 * worn.depth;
        let hour = if lasted > 0.0 {
            depth * HOUR / lasted
        } else {
            0.0
        };
        vec![
            FormCell::from(found.asked.model.joints[j].name.clone()),
            FormCell::from(worn.way),
            FormCell::from(depth),
            FormCell::from(hour),
        ]
    };
    found.asked.wears.iter().map(row).collect()
}

pub(super) fn tables(found: &Found) -> [(&'static str, Vec<Vec<FormCell>>); 4] {
    [
        ("teeth", teeth(found)),
        ("belts", belts(found)),
        ("cams", cams(found)),
        ("wear", wear(found)),
    ]
}

/// What it means.
pub(super) fn said(found: &Found) -> Vec<(Weight, String)> {
    let model = &found.asked.model;
    let mut out = Vec::new();
    for (i, t) in model.teeth.iter().enumerate() {
        let Some(loud) = loud_at(t, model) else {
            continue;
        };
        out.push((
            Weight::Note,
            format!(
                "{}: the teeth meet as often as the pair swings by itself at {loud:.0} turns a \
                 minute of the first wheel; how strongly they knock follows from the typed speed \
                 kept in a blow, which is a guess.",
                t.name
            ),
        ));
        let course = found.over(|m| m.teeth[i]);
        let most = Peak::of(&course).value.abs();
        let sign = |v: f64| {
            if v.abs() <= NONE * most {
                0.0
            } else {
                v.signum()
            }
        };
        let changes = course.windows(2);
        let changes = changes.filter(|w| sign(w[0][1]) != sign(w[1][1])).count();
        if changes > 1 {
            let text = format!("{}: its flanks part and meet again: it rattles.", t.name);
            out.push((Weight::Warning, text));
        }
    }
    for (i, b) in model.belts.iter().enumerate() {
        let fast = slides(found, i);
        if fast > SLIDES {
            let text = format!(
                "{} slides on a wheel, by up to {fast:.0} mm/s: it carries no more torque than \
                 its pull and its friction hold.",
                b.name
            );
            out.push((Weight::Warning, text));
        }
    }
    for (i, c) in model.cams.iter().enumerate() {
        let course = found.over(|m| m.cams[i]);
        let most = Peak::of(&course).value.abs();
        let left = course.iter().skip(1).find(|p| p[1] <= NONE * most);
        let pulls = course.iter().find(|p| p[1] < -NONE * most);
        let text = match (c.held, left, pulls) {
            (OnCam::Pushed { .. }, Some([t, _]), _) => {
                format!("{}: the roller leaves the cam at {t:.4} s.", c.name)
            }
            (OnCam::Both, _, Some([t, _])) => format!(
                "{} pulls its roller back at {t:.4} s: without a groove it would leave there.",
                c.name
            ),
            _ => continue,
        };
        out.push((Weight::Warning, text));
    }
    if !found.asked.wears.is_empty() {
        let text = "Wear is told as spread all around the pin; the play it makes does not come \
                    back into the motion: type a larger one and compute again.";
        out.push((Weight::Note, text.to_owned()));
    }
    out
}
