// SPDX-License-Identifier: AGPL-3.0-or-later
//! Where a hose lies in every place of its second coupling, how much it is
//! bent and twisted there, and what is wrong with it.

use super::{Coupling, Hose};
use crate::body::{Body, Detail, Failure};
use crate::build::Build;
use crate::doc::{Document, FeatureId};
use crate::transformation::resolve;
use glam::DVec3;
use kangal_cable::{Ends, Fault, Hanger, Line};
use kangal_pipe::twist;
use std::f64::consts::{PI, TAU};

const PIECES: usize = 60;
/// Nearer to its length than this part the ends pull at the couplings.
const TIGHT: f64 = 0.95;
/// N for a g.
const GRAVITY: f64 = 9.80665e-3;

#[derive(Clone, Debug, PartialEq)]
pub struct Worked {
    /// As the couplings are, then in every place.
    pub laid: Vec<Laid>,
    pub findings: Vec<Finding>,
}

/// The hose in one place.
#[derive(Clone, Debug, PartialEq)]
pub struct Laid {
    /// Of the couplings.
    pub ends: [DVec3; 2],
    /// Between its straight pieces.
    pub line: Line,
    /// Its direction at both, from the first to the second.
    pub along: [Option<DVec3>; 2],
    /// The least radius it is bent to, and where.
    pub least: (f64, DVec3),
    /// Between the straight pieces: the distance over the length.
    pub tight: f64,
    /// So far it is twisted more than as the couplings are, rad; `None`: a
    /// coupling has no mark.
    pub twisted: Option<f64>,
}

/// Something wrong that does not keep the hose from being shown.
#[derive(Clone, Debug, PartialEq)]
pub struct Finding {
    pub key: &'static str,
    pub what: String,
    /// In which place, 0: as the couplings are.
    pub place: usize,
    pub at: DVec3,
}

impl Worked {
    /// The first finding as the warning of the feature.
    pub fn warning(&self) -> Option<Failure> {
        self.findings.first().map(|f| told(f.key, f.what.clone()))
    }
}

fn told(key: &'static str, what: impl Into<String>) -> Failure {
    Failure {
        key,
        detail: Some(Detail::raw(what)),
    }
}

/// The place as people count: 0 is the drawn one.
fn named(place: usize) -> String {
    match place {
        0 => "as drawn".into(),
        k => format!("place {k}"),
    }
}

/// Where a coupling is and how it stands.
#[derive(Clone, Copy)]
struct Stand {
    at: DVec3,
    /// Out of it.
    along: Option<DVec3>,
    up: Option<DVec3>,
}

/// Works out `data` at the place of `feature` in the update.
pub fn worked(
    doc: &Document,
    built: &Build,
    data: &Hose,
    feature: Option<FeatureId>,
    input: Option<&Body>,
) -> Result<Worked, Failure> {
    check(data)?;
    let stand = |c: &Coupling, name: &str| stand(doc, built, c, name, feature, input);
    let first = stand(&data.ends[0], "1")?;
    let drawn = stand(&data.ends[1], "2")?;
    let mut seconds = vec![drawn];
    for (k, p) in data.places.iter().enumerate() {
        let way = |d: Option<[f64; 3]>, usual| match d {
            Some(d) => unit(d, &named(k + 1)).map(Some),
            None => Ok(usual),
        };
        seconds.push(Stand {
            at: DVec3::from(p.at),
            along: way(p.along, drawn.along)?,
            up: way(p.up, drawn.up)?,
        });
    }
    let hanger = Hanger {
        length: data.length * (1.0 + data.change),
        // Without weight the shape does not hang on it.
        stiffness: if data.stiffness > 0.0 {
            data.stiffness
        } else {
            1.0
        },
        weight: data.mass * 1e-3 * GRAVITY * data.down.vector(),
    };
    let mut laid: Vec<Laid> = Vec::new();
    let mut start = None;
    for (k, second) in seconds.into_iter().enumerate() {
        let before = laid.last().map(|l| &l.line);
        let (mut one, turn) = lay(data, first, second, hanger, before)
            .map_err(|f| told(f.0, format!("{}{}", named(k), f.1)))?;
        if k == 0 {
            start = turn;
        }
        one.twisted = start.zip(turn).map(|(a, b)| within(b - a));
        laid.push(one);
    }
    let mut findings = Vec::new();
    for (place, l) in laid.iter().enumerate() {
        let mut find = |key, what: String, at| {
            findings.push(Finding {
                key,
                what: format!("{}: {what}", named(place)),
                place,
                at,
            });
        };
        if l.least.0 < data.least {
            let what = format!("{:.1} mm < {:.1} mm", l.least.0, data.least);
            find("warn_hose_bend", what, l.least.1);
        }
        let twisted = l.twisted.map_or(0.0, f64::abs);
        if data.twist > 0.0 && twisted > data.twist {
            let [got, most] = [twisted, data.twist].map(f64::to_degrees);
            let what = format!("{got:.1}\u{b0} > {most:.1}\u{b0}");
            find("warn_hose_twist", what, l.ends[1]);
        }
        if l.tight > TIGHT {
            find("warn_hose_tight", format!("{:.2}", l.tight), l.ends[1]);
        }
    }
    Ok(Worked { laid, findings })
}

/// Within half a turn either way.
fn within(angle: f64) -> f64 {
    let left = angle.rem_euclid(TAU);
    if left > PI {
        left - TAU
    } else {
        left
    }
}

fn unit(d: [f64; 3], name: &str) -> Result<DVec3, Failure> {
    let d = DVec3::from(d).normalize_or_zero();
    match d == DVec3::ZERO || !d.is_finite() {
        true => Err(told("err_hose_direction", name)),
        false => Ok(d),
    }
}

fn stand(
    doc: &Document,
    built: &Build,
    c: &Coupling,
    name: &str,
    feature: Option<FeatureId>,
    input: Option<&Body>,
) -> Result<Stand, Failure> {
    let at = match &c.place {
        None => DVec3::from(c.at),
        Some(r) => resolve(doc, built, input, feature, r)?
            .point()
            .ok_or_else(|| told("err_hose_place", name))?,
    };
    let along = match (&c.direction, c.along) {
        (Some(r), _) => {
            let found = resolve(doc, built, input, feature, r)?.direction();
            Some(found.ok_or_else(|| told("err_hose_direction", name))?)
        }
        (None, Some(d)) => Some(unit(d, name)?),
        (None, None) => None,
    };
    let sign = if c.reversed { -1.0 } else { 1.0 };
    Ok(Stand {
        at,
        along: along.map(|d| sign * d.normalize_or_zero()),
        up: c.up.map(|d| unit(d, name)).transpose()?,
    })
}

/// The hose between two couplings, and how far it is twisted there. What is
/// wrong: a key, and what comes behind the name of the place.
fn lay(
    data: &Hose,
    first: Stand,
    second: Stand,
    hanger: Hanger,
    before: Option<&Line>,
) -> Result<(Laid, Option<f64>), (&'static str, String)> {
    let straight = data.straight_on();
    let mut at = [first.at, second.at];
    let mut free = hanger.length;
    for (at, along) in at.iter_mut().zip([first.along, second.along]) {
        // One that turns freely in its coupling has no straight piece.
        if let Some(d) = along {
            *at += straight * d;
            free -= straight;
        }
    }
    let ends = Ends {
        at,
        along: [first.along, second.along.map(|d| -d)],
    };
    let chord = at[0].distance(at[1]);
    if chord < 1e-6 {
        return Err(("err_hose_same", String::new()));
    }
    if free <= 0.0 || chord > free {
        return Err(("err_hose_short", format!(": {:.1} mm", chord - free)));
    }
    let cable = Hanger {
        length: free,
        ..hanger
    };
    let line = match before {
        Some(line) => line.moved(&ends, &cable),
        None => Line::at_rest(&ends, &cable, PIECES),
    };
    let line = line.map_err(|fault| match fault {
        Fault::Short(by) => ("err_hose_short", format!(": {by:.1} mm")),
        Fault::NoRest => ("err_hose_no_rest", String::new()),
        Fault::Value(_) => ("err_hose_value", String::new()),
    })?;
    let (radius, k) = line.tightest();
    let marks = first.up.zip(second.up);
    let turn = match marks {
        Some((a, b)) => match twist(&line.ways(), a, b) {
            Some(turn) => Some(turn),
            None => return Err(("err_hose_mark", String::new())),
        },
        None => None,
    };
    let laid = Laid {
        ends: [first.at, second.at],
        along: ends.along,
        least: (radius, line.points[k]),
        line,
        tight: chord / free,
        twisted: None,
    };
    Ok((laid, turn))
}

fn check(data: &Hose) -> Result<(), Failure> {
    let fine = |v: &f64| v.is_finite() && *v >= 0.0;
    let own = [
        data.inner,
        data.least,
        data.twist,
        data.mass,
        data.stiffness,
        data.straight_on(),
        // It gets shorter by a part of itself at most.
        1.0 + data.change,
    ];
    let places = data.places.iter().map(|p| p.at);
    let mut at = data.ends.iter().map(|e| e.at).chain(places).flatten();
    if !own.iter().all(fine)
        || !(data.length > 0.0 && data.length.is_finite())
        || !(data.outer > 0.0 && data.outer.is_finite())
        || at.any(|v| !v.is_finite())
    {
        return Err("err_hose_value".into());
    }
    if data.inner >= data.outer {
        return Err("err_hose_wall".into());
    }
    if data.mass > 0.0 && data.stiffness == 0.0 {
        return Err("err_hose_stiffness".into());
    }
    if data.shown > data.places.len() {
        return Err(told("err_hose_shown", data.shown.to_string()));
    }
    Ok(())
}
