// SPDX-License-Identifier: AGPL-3.0-or-later
//! Bent Light Path study (docs/design/bent-light.md): light over mirrors,
//! through prisms and off ruled gratings, wherever they stand.

mod beam;
mod face;
mod found;
mod help;
mod outcome;
mod text;

use super::asked;
use super::given::{condition, placed, Placed};
use super::path::axis::Axis;
use crate::analysis::{Settings, LIGHT_BENT, LIGHT_IN, RULED_LINES, TURNING_MIRROR};
use crate::engines::{BodyOf, Engine, Job, OnBodies, Outcome};
use crate::forms::{load, study, Window};
use beam::Beam;
use found::{End, Finder, Way};
use glam::DVec3;
use kangal_analysis::{AnalysisError, Stage, Watch};
use kangal_optics::path::{frame, Near, Walk};
use kangal_optics::surface::Ray;

pub(in crate::forms) static WINDOW: Window = Window {
    form: &LIGHT_BENT,
    engine: Engine::Own(&BentEngine),
    entries: None,
    create: |_| study(&LIGHT_BENT),
    // The others are those of the Light Path study.
    loads: &[|_| load(&RULED_LINES), |_| load(&TURNING_MIRROR)],
    group: "tb_ana_light_bent",
    texts: text::TEXT,
    help: help::HELP,
    icons: help::ICONS,
};

struct BentEngine;

/// Rays sent without the list of faces, to see which go another way.
const FREE_RINGS: usize = 4;
/// A ray starts so far before the first face, mm.
const BEFORE: f64 = 0.01;
/// Light that comes together farther away than this, mm, stays even.
const EVEN: f64 = 1e6;
/// Where even light is looked at, mm behind the last face.
const LOOKED_AT: f64 = 100.0;

/// What is known once the way of the base ray is.
struct Known<'a> {
    s: Settings,
    finder: Finder<'a>,
    way: Way,
    base: Ray,
    walk: Walk,
    near: Near,
    beam: Beam,
    /// How far behind the last face it is looked at.
    plane: f64,
    /// Part of the rays that go another way than the base ray.
    astray: f64,
    notes: Vec<String>,
}

/// The base ray: from the middle of the face light goes into.
fn base(
    finder: &Finder,
    bodies: &[BodyOf],
    light: &Placed,
    s: &Settings,
) -> Result<Ray, AnalysisError> {
    let face = light.faces[0];
    let axis = Axis::of(bodies[face.0].solid, face.1)?;
    let [left, up] = frame(axis.z);
    let along = axis.z + up * s.get("lean_up").tan() - left * s.get("lean_side").tan();
    let ray = Ray::new(axis.at, along);
    let at = finder.entry(&ray, face).ok_or_else(|| {
        condition("the light does not meet the face it goes into: pick a face without a hole in its middle, or let it lean less")
    })?;
    Ok(Ray::new(at, along))
}

/// Where the spots of a beam that comes together are smallest.
fn plane_of(s: &Settings, ends: &[beam::End], notes: &mut Vec<String>) -> f64 {
    if s.chosen("plane") == "given" {
        return s.get("behind");
    }
    let best = beam::sharpest(ends);
    if best.is_finite() && best.abs() < EVEN {
        return best;
    }
    notes.push(format!(
        "the light leaves even: it is looked at {LOOKED_AT} mm behind the last face"
    ));
    LOOKED_AT
}

fn known<'a>(job: &'a Job<'a>, bodies: &'a [BodyOf<'a>]) -> Result<Known<'a>, AnalysisError> {
    let s = asked(job.study, &LIGHT_BENT)?;
    let lights = placed(job, bodies, &LIGHT_IN);
    let light = lights.iter().find(|l| !l.faces.is_empty());
    let light = light.ok_or_else(|| condition("no Light In stands on a face"))?;
    let finder = Finder::of(job, bodies, s.get("main"))?;
    let base = base(&finder, bodies, light, &s)?;
    // Just before the face, so that it is met.
    let start = Ray::new(base.at - base.along * BEFORE, base.along);
    let mut way = finder.way(&start)?;
    let mut notes = Vec::new();
    if let End::At(name) = &way.end {
        notes.push(format!("the light ends at {name}"));
    }
    if way.met.is_empty() {
        let why = notes.pop().unwrap_or_else(|| "no face is met".to_owned());
        return Err(condition(format!("no light goes on: {why}")));
    }
    if way.met.last().is_some_and(|m| m.behind.is_some()) {
        return Err(condition("the light does not come out of the last body"));
    }
    if light.settings.get("f_number") > 0.0 {
        notes.push(
            "the f-number of Light In is not used on a bent path: the diameter counts".into(),
        );
    }
    if lights.len() > 1 || light.faces.len() > 1 {
        notes.push(format!("only the first face of {} counts", light.name));
    }
    let lost = |e: kangal_optics::path::Ends| {
        condition(format!(
            "the base ray is lost at {}",
            way.met[e.face()].name
        ))
    };
    let walk = way
        .path
        .trace(&start, &finder.light(), false)
        .map_err(lost)?;
    let near = Near::of(&way.path, &start, &finder.light()).map_err(lost)?;
    let at: Vec<DVec3> = walk.bounces.iter().map(|b| b.at).collect();
    finder.put_stops(&mut way, &at)?;
    let beam = Beam::of(
        light,
        bodies[light.faces[0].0].solid,
        light.faces[0].1,
        &start,
    );
    let free = beam.rays(0, FREE_RINGS);
    let list = way.faces();
    let (mut other, mut sent) = (0_usize, 0_usize);
    for ray in &free {
        let first = &way.path.faces[0];
        let met = first.met(ray);
        let Some((far, _)) = met.filter(|(_, p)| first.rim.holds(p.truncate())) else {
            continue;
        };
        sent += 1;
        // What stands before the first face does not count.
        let near = Ray::new(ray.to(far - BEFORE), ray.along);
        // A way that cannot be reckoned with is another one too.
        let own = finder.way(&near).map(|w| w.faces());
        other += usize::from(!own.is_ok_and(|own| own == list));
    }
    let astray = other as f64 / sent.max(1) as f64;
    let ends = beam.ends(0, s.count("rings"), &way.path, &finder.light(), &walk.ends);
    if ends.seen.len() < 3 {
        return Err(condition(
            "hardly any light comes through: look at the width of the beam and at the stop",
        ));
    }
    let plane = plane_of(&s, &ends.seen, &mut notes);
    Ok(Known {
        s,
        finder,
        way,
        base: start,
        walk,
        near,
        beam,
        plane,
        astray,
        notes,
    })
}

impl OnBodies for BentEngine {
    fn compute(&self, job: &Job, bodies: &[BodyOf], watch: &mut Watch) -> Outcome {
        let known = known(job, bodies)?;
        if !(watch.stage)(Stage::Solve) {
            return Err(AnalysisError::Stopped);
        }
        let mirrors = placed(job, bodies, &TURNING_MIRROR);
        outcome::computed(&known, &mirrors, bodies, &watch.stopped)
    }
}
