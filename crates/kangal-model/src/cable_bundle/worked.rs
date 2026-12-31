// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the tables of a bundle come to: where its runs lie, how thick and how
//! long they are, the way of every wire, and what is wrong with it.

use super::{BundleRun, BundleTape, CableBundle, RunForm};
use crate::body::{Body, Detail, Failure};
use crate::build::Build;
use crate::doc::{Document, FeatureId};
use crate::transformation::resolve;
use glam::DVec3;
use kangal_cable::{of_wires, tight, Ends, Fault, Hanger, Line, Net, Run, Tape, Way, Wire};
use std::f64::consts::PI;

/// Pieces of a line, and of one that is bent much between two points of it.
const PIECES: usize = 40;
const MORE_PIECES: usize = 80;
/// A line is worked out finer when a piece is longer than this part of the
/// least radius.
const COARSE: f64 = 0.1;
/// More side arms at one point can hardly be taped.
const MOST_ARMS: usize = 4;
/// Tape that lies on itself more than this hardly goes on.
const MOST_OVER: f64 = 0.9;
/// N for a kg.
const GRAVITY: f64 = 9.80665;
/// Of copper: Young's modulus, MPa, and the mass of a mm² on a metre, g.
const COPPER: [f64; 2] = [120e3, 8.96];

fn told(key: &'static str, what: impl Into<String>) -> Failure {
    Failure {
        key,
        detail: Some(Detail::raw(what)),
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Worked {
    /// The places of the points and the runs that end there.
    pub points: Vec<(DVec3, Vec<usize>)>,
    pub runs: Vec<WorkedRun>,
    pub wires: Vec<WorkedWire>,
    /// Of the wires, kg, and its centre; `None` without masses.
    pub mass: Option<(f64, DVec3)>,
    pub findings: Vec<Finding>,
    pub(super) net: Net,
}

#[derive(Clone, Debug, PartialEq)]
pub struct WorkedRun {
    pub name: String,
    pub ends: [usize; 2],
    /// Without the straight pieces at its ends.
    pub line: Line,
    /// The direction at its ends, from the first to the last.
    pub along: [Option<DVec3>; 2],
    /// From point to point.
    pub length: f64,
    /// Over its sleeve and tape.
    pub diameter: f64,
    /// The turns of tape on it and their length, mm.
    pub tape: Option<[f64; 2]>,
    /// The least radius and where.
    pub least: (f64, DVec3),
    pub wires: Vec<usize>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct WorkedWire {
    /// `None`: no run leads from its one end to the other.
    pub way: Option<Way>,
    /// The length to cut.
    pub cut: f64,
}

/// Something wrong that does not keep the bundle from being shown.
#[derive(Clone, Debug, PartialEq)]
pub struct Finding {
    pub key: &'static str,
    pub what: String,
    pub at: Option<DVec3>,
}

impl Worked {
    /// The length of tape on all runs, mm; `None` without tape.
    pub fn tape(&self) -> Option<f64> {
        self.runs.iter().map(|r| Some(r.tape?[1])).sum()
    }

    /// The first finding as the warning of the feature.
    pub fn warning(&self) -> Option<Failure> {
        self.findings.first().map(|f| told(f.key, f.what.clone()))
    }
}

/// Works out `data` at the place of `feature` in the update.
pub fn worked(
    doc: &Document,
    built: &Build,
    data: &CableBundle,
    feature: Option<FeatureId>,
    input: Option<&Body>,
) -> Result<Worked, Failure> {
    check_values(data)?;
    let spots = spots(doc, built, data, feature, input)?;
    let find = |name: &str, whose: &str| {
        let at = data.points.iter().position(|p| p.name == name);
        at.ok_or_else(|| told("err_cable_no_point", format!("{whose}: {name}")))
    };
    if data.runs.is_empty() {
        return Err("err_cable_no_run".into());
    }
    let mut points: Vec<(DVec3, Vec<usize>)> = spots.iter().map(|s| (s.0, Vec::new())).collect();
    let mut ends = Vec::new();
    for (r, run) in data.runs.iter().enumerate() {
        let name = name_of(run);
        let pair = [find(&run.from, &name)?, find(&run.to, &name)?];
        if spots[pair[0]].0.distance(spots[pair[1]].0) < 1e-6 {
            return Err(told("err_cable_same", name));
        }
        pair.iter().for_each(|p| points[*p].1.push(r));
        ends.push(pair);
    }
    let leaving = |run: usize, end: usize| leaving(&spots, &points, &ends, run, end);
    let mut plans = Vec::new();
    for (r, run) in data.runs.iter().enumerate() {
        plans.push(plan(
            data,
            &points,
            run,
            ends[r],
            [leaving(r, 0), leaving(r, 1)],
        )?);
    }
    let net = Net {
        nodes: points.len(),
        runs: (data.runs.iter().zip(&ends).zip(&plans))
            .map(|((run, ends), plan)| Run {
                ends: *ends,
                length: plan.length,
                not: run.not.clone(),
            })
            .collect(),
    };
    let mut findings = Vec::new();
    let mut wires: Vec<WorkedWire> = Vec::new();
    for w in &data.wires {
        let wire = Wire {
            ends: [find(&w.from, &w.name)?, find(&w.to, &w.name)?],
            diameter: w.diameter,
            group: w.group.clone(),
        };
        let way = net.way(&wire);
        let cut = way.as_ref();
        let cut = cut.map_or(0.0, |w| w.to_cut(data.allowance, data.step));
        if way.is_none() {
            findings.push(Finding {
                key: "warn_cable_no_way",
                what: format!("{}: {} - {}", w.name, w.from, w.to),
                at: None,
            });
        }
        wires.push(WorkedWire { way, cut });
    }
    let mut runs = Vec::new();
    for (r, (run, plan)) in data.runs.iter().zip(plans).enumerate() {
        let through = |w: &usize| {
            let way = wires[*w].way.as_ref();
            way.is_some_and(|way: &Way| way.runs.contains(&r))
        };
        let inside: Vec<usize> = (0..wires.len()).filter(through).collect();
        runs.push(lay(data, run, plan, ends[r], inside, &mut findings)?);
    }
    for (p, (at, runs)) in data.points.iter().zip(&points) {
        let key = match runs.len() {
            0 => "warn_cable_loose_point",
            n if n > MOST_ARMS + 2 => "warn_cable_many",
            _ => continue,
        };
        findings.push(Finding {
            key,
            what: p.name.clone(),
            at: Some(*at),
        });
    }
    Ok(Worked {
        mass: mass(data, &points, &runs),
        points,
        runs,
        wires,
        findings,
        net,
    })
}

fn name_of(run: &BundleRun) -> String {
    format!("{} - {}", run.from, run.to)
}

fn check_values(data: &CableBundle) -> Result<(), Failure> {
    let fine = |v: f64, least: f64| v.is_finite() && v >= least;
    let whole = [
        data.least_bend,
        data.allowance,
        data.step,
        data.stiffness,
        data.board_radius,
        data.packing - 1.0,
    ];
    if whole.iter().any(|v| !fine(*v, 0.0)) {
        return Err("err_cable_value".into());
    }
    if let Some(t) = &data.tape {
        if !(fine(t.width, 1e-3)
            && fine(t.thickness, 0.0)
            && (0.0..=MOST_OVER).contains(&t.overlap))
        {
            return Err("err_cable_tape".into());
        }
    }
    for (i, p) in data.points.iter().enumerate() {
        if p.name.trim().is_empty() || data.points[..i].iter().any(|q| q.name == p.name) {
            return Err(told("err_cable_name", p.name.clone()));
        }
        if !fine(p.straight, 0.0) || p.at.iter().any(|v| !v.is_finite()) {
            return Err(told("err_cable_value", p.name.clone()));
        }
    }
    for r in &data.runs {
        let form = match r.form {
            RunForm::Tight => true,
            RunForm::Slack(part) => fine(part, 0.0),
            RunForm::Length(l) => fine(l, 0.0),
        };
        let thick = r.diameter.is_none_or(|d| fine(d, 1e-3));
        if !(form && thick && fine(r.sleeve, 0.0)) {
            return Err(told("err_cable_value", name_of(r)));
        }
    }
    for w in &data.wires {
        if !(fine(w.diameter, 1e-3) && fine(w.mass, 0.0)) {
            return Err(told("err_cable_value", w.name.clone()));
        }
    }
    Ok(())
}

/// The place and the direction of every point.
type Spot = (DVec3, Option<DVec3>);

fn spots(
    doc: &Document,
    built: &Build,
    data: &CableBundle,
    feature: Option<FeatureId>,
    input: Option<&Body>,
) -> Result<Vec<Spot>, Failure> {
    let mut out = Vec::new();
    for p in &data.points {
        let at = match &p.place {
            None => DVec3::from(p.at),
            Some(r) => resolve(doc, built, input, feature, r)?
                .point()
                .ok_or_else(|| told("err_cable_place", p.name.clone()))?,
        };
        let along = match (&p.direction, p.along) {
            (Some(r), _) => {
                let found = resolve(doc, built, input, feature, r)?.direction();
                Some(found.ok_or_else(|| told("err_cable_direction", p.name.clone()))?)
            }
            (None, typed) => typed.map(DVec3::from),
        };
        let along = along.map(|d| if p.reversed { -d } else { d }.normalize_or_zero());
        if along.is_some_and(|d| d == DVec3::ZERO || !d.is_finite()) {
            return Err(told("err_cable_direction", p.name.clone()));
        }
        out.push((at, along));
    }
    Ok(out)
}

/// The direction in which run `run` leaves the point at its end `end`.
fn leaving(
    spots: &[Spot],
    points: &[(DVec3, Vec<usize>)],
    ends: &[[usize; 2]],
    run: usize,
    end: usize,
) -> Option<DVec3> {
    let here = ends[run][end];
    let far = |r: usize| {
        let [a, b] = ends[r];
        spots[if a == here { b } else { a }].0
    };
    let (at, given) = spots[here];
    let to = far(run) - at;
    // The nearer of the two ways along `d`.
    let nearer = |d: DVec3| if d.dot(to) < 0.0 { -d } else { d };
    match (given, points[here].1.as_slice()) {
        // Out of the plug, wherever the run goes.
        (Some(d), [_]) => Some(d),
        // Of two runs one leaves each way.
        (Some(d), &[a, b]) => {
            let more = |r: usize| (far(r) - at).normalize_or_zero().dot(d);
            let first = if more(a) >= more(b) { a } else { b };
            Some(if run == first { d } else { -d })
        }
        (Some(d), _) => Some(nearer(d)),
        (None, &[a, b]) => {
            let d = (far(b) - far(a)).normalize_or_zero();
            (d != DVec3::ZERO).then_some(if run == b { d } else { -d })
        }
        (None, _) => None,
    }
}

/// A run before its thickness is known.
struct Plan {
    ends: Ends,
    /// The length between them.
    free: f64,
    /// With the straight pieces.
    length: f64,
}

fn plan(
    data: &CableBundle,
    points: &[(DVec3, Vec<usize>)],
    run: &BundleRun,
    ends: [usize; 2],
    leaving: [Option<DVec3>; 2],
) -> Result<Plan, Failure> {
    let mut at = ends.map(|p| points[p].0);
    let mut straight = 0.0;
    for (k, p) in ends.into_iter().enumerate() {
        let long = data.points[p].straight;
        if long == 0.0 || points[p].1.len() > 1 {
            continue;
        }
        let way = leaving[k].ok_or_else(|| {
            let name = data.points[p].name.clone();
            told("err_cable_straight", name)
        })?;
        at[k] += long * way;
        straight += long;
    }
    let ends = Ends {
        at,
        along: [leaving[0], leaving[1].map(|d| -d)],
    };
    let chord = at[0].distance(at[1]);
    if chord < 1e-6 {
        return Err(told("err_cable_same", name_of(run)));
    }
    let shortest = tight(&ends, 200).length();
    let free = match run.form {
        RunForm::Tight => shortest,
        RunForm::Slack(part) => (1.0 + part) * shortest,
        RunForm::Length(whole) => whole - straight,
    };
    if free < chord * (1.0 - 1e-9) {
        let missing = format!("{}: {:.1} mm", name_of(run), chord - free);
        return Err(told("err_cable_short", missing));
    }
    Ok(Plan {
        ends,
        free,
        length: free + straight,
    })
}

/// The stiffness of a wire as if its mass were one round copper core, N mm².
/// The insulation makes it larger, strands make it smaller.
fn core(mass: f64) -> f64 {
    let area = mass / COPPER[1];
    COPPER[0] * area * area / (4.0 * PI)
}

/// Lays `run` with the wires `inside` it.
fn lay(
    data: &CableBundle,
    run: &BundleRun,
    plan: Plan,
    ends: [usize; 2],
    inside: Vec<usize>,
    findings: &mut Vec<Finding>,
) -> Result<WorkedRun, Failure> {
    let name = name_of(run);
    let wires = || inside.iter().map(|w| &data.wires[*w]);
    let sizes: Vec<f64> = wires().map(|w| w.diameter).collect();
    let needed = of_wires(&sizes, data.packing);
    let bare = match run.diameter {
        Some(d) => d,
        None if needed > 0.0 => needed,
        None => return Err(told("err_cable_no_thickness", name)),
    };
    if needed > bare * (1.0 + 1e-9) {
        findings.push(Finding {
            key: "warn_cable_full",
            what: format!("{name}: {needed:.1} mm > {bare:.1} mm"),
            at: Some(plan.ends.at[0]),
        });
    }
    let covered = bare + 2.0 * run.sleeve;
    let tape = data.tape.as_ref().map(|t| {
        let BundleTape {
            width,
            thickness,
            overlap,
        } = *t;
        let tape = Tape {
            width,
            thickness,
            overlap,
        };
        tape.on(covered, plan.length)
    });
    // Tape half over lies in two layers everywhere.
    let layers = |t: &BundleTape| t.thickness / (1.0 - t.overlap);
    let diameter = covered + 2.0 * data.tape.as_ref().map_or(0.0, layers);
    let line = match run.form {
        RunForm::Tight => tight(&plan.ends, PIECES),
        _ => at_rest(data, &plan, wires().map(|w| w.mass)).map_err(|fault| match fault {
            Fault::Short(by) => told("err_cable_short", format!("{name}: {by:.1} mm")),
            Fault::NoRest => told("err_cable_no_rest", name.clone()),
            Fault::Value(_) => told("err_cable_value", name.clone()),
        })?,
    };
    let (radius, at) = line.tightest();
    let least = (radius, line.points[at]);
    let wanted = data.least_bend * diameter;
    if radius < wanted {
        findings.push(Finding {
            key: "warn_cable_bend",
            what: format!("{name}: {radius:.1} mm < {wanted:.1} mm"),
            at: Some(least.1),
        });
    }
    Ok(WorkedRun {
        name,
        ends,
        line,
        along: plan.ends.along,
        length: plan.length,
        diameter,
        tape,
        least,
        wires: inside,
    })
}

/// The line of a run with slack; `masses` of a metre of its wires, g.
fn at_rest(
    data: &CableBundle,
    plan: &Plan,
    masses: impl Iterator<Item = f64> + Clone,
) -> Result<Line, Fault> {
    let weight = masses.clone().sum::<f64>() * 1e-6 * GRAVITY;
    let own: f64 = masses.map(core).sum();
    let stiffness = match data.stiffness {
        typed if typed > 0.0 => typed,
        _ if own > 0.0 => own,
        // Without weight any stiffness gives the same line.
        _ => 1.0,
    };
    let cable = Hanger {
        length: plan.free,
        stiffness,
        weight: weight * data.down.vector(),
    };
    let line = Line::at_rest(&plan.ends, &cable, PIECES)?;
    let piece = plan.free / PIECES as f64;
    match line.tightest().0 * COARSE < piece {
        true => Line::at_rest(&plan.ends, &cable, MORE_PIECES),
        false => Ok(line),
    }
}

/// The mass of all wires where they lie and its centre.
fn mass(
    data: &CableBundle,
    points: &[(DVec3, Vec<usize>)],
    runs: &[WorkedRun],
) -> Option<(f64, DVec3)> {
    let (mut all, mut moment) = (0.0, DVec3::ZERO);
    for run in runs {
        // g a metre are 1e-6 kg a mm.
        let of_length: f64 = run.wires.iter().map(|w| data.wires[*w].mass * 1e-6).sum();
        let first = std::iter::once(points[run.ends[0]].0);
        let last = std::iter::once(points[run.ends[1]].0);
        let line = first.chain(run.line.points.iter().copied()).chain(last);
        let line: Vec<DVec3> = line.collect();
        for w in line.windows(2) {
            let own = of_length * w[0].distance(w[1]);
            all += own;
            moment += own * 0.5 * (w[0] + w[1]);
        }
    }
    (all > 0.0).then(|| (all, moment / all))
}
