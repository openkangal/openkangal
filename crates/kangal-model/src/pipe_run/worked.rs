// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a pipe run comes to: its points with their fall, its parts, and what
//! is wrong with it.

use super::section::{self, Bad};
use super::{PipeCorners, PipeRun, PipeSize};
use crate::body::{Body, Detail, Failure};
use crate::build::Build;
use crate::doc::{Document, FeatureId};
use crate::transformation::resolve;
use glam::DVec3;
use kangal_pipe::{falling, holders, nearest_elbow, End, Fault, Held, Item, Run, Spot, Walked};
use std::f64::consts::{FRAC_PI_2, FRAC_PI_4};

/// A piece shorter than its diameter, or than this, can hardly be welded, mm.
const SHORTEST: f64 = 50.0;
/// The elbows of a class turn by these.
const ELBOWS: [f64; 2] = [FRAC_PI_4, FRAC_PI_2];
/// A picked point is met within this, mm.
const MET: f64 = 0.01;

#[derive(Clone, Debug, PartialEq)]
pub struct Worked {
    pub size: PipeSize,
    /// With their fall.
    pub points: Vec<DVec3>,
    pub run: Run,
    pub walked: Walked,
    /// Where it is held; empty when no spacing is given.
    pub held: Held,
    /// For each leg the way of the height of a duct or tray; empty for a pipe.
    pub ups: Vec<DVec3>,
    pub findings: Vec<Finding>,
}

/// Something wrong that does not keep the run from being shown.
#[derive(Clone, Debug, PartialEq)]
pub struct Finding {
    pub key: &'static str,
    pub what: String,
    pub at: DVec3,
}

impl Worked {
    /// A place on the run between its corners.
    pub fn at(&self, spot: Spot) -> DVec3 {
        place(&self.points, spot)
    }

    /// The first finding as the warning of the feature.
    pub fn warning(&self) -> Option<Failure> {
        self.findings.first().map(|f| told(f.key, f.what.clone()))
    }
}

fn place(points: &[DVec3], spot: Spot) -> DVec3 {
    let (a, b) = (points[spot.leg], points[spot.leg + 1]);
    a + spot.at * (b - a).normalize()
}

pub(super) fn told(key: &'static str, what: impl Into<String>) -> Failure {
    Failure {
        key,
        detail: Some(Detail::raw(what)),
    }
}

/// Works out `data` at the place of `feature` in the update.
pub fn worked(
    doc: &Document,
    built: &Build,
    data: &PipeRun,
    feature: Option<FeatureId>,
    input: Option<&Body>,
) -> Result<Worked, Failure> {
    if data.points.len() < 2 {
        return Err("err_pipe_points".into());
    }
    let size = data.row().ok_or_else(|| match data.class.is_empty() {
        true => Failure::from("err_pipe_no_class"),
        false => told("err_pipe_size", data.size.clone()),
    })?;
    check(data, size)?;
    let mut given = Vec::new();
    for (i, p) in data.points.iter().enumerate() {
        given.push(match &p.place {
            None => DVec3::from(p.at),
            Some(r) => resolve(doc, built, input, feature, r)?
                .point()
                .ok_or_else(|| told("err_pipe_place", (i + 1).to_string()))?,
        });
    }
    let points = match data.fall > 0.0 {
        true => falling(&given, data.down.vector(), data.fall),
        false => given.clone(),
    };
    let (radius, bent) = corners(data, size, points.len() > 2)?;
    let flanged = data.flanged.contains(&true) || data.items.iter().any(|i| i.flanged);
    if flanged && size.flange <= 0.0 {
        return Err(told("err_pipe_no_flange", size.name.clone()));
    }
    let end = |k: usize| match data.flanged[k] {
        true => End::Flanged,
        false => End::Plain,
    };
    let items = data.items.iter().map(|i| Item {
        // The walk refuses a leg 0 like one behind the last.
        leg: (i.leg as usize).checked_sub(1).unwrap_or(usize::MAX),
        at: i.at,
        length: i.length,
        flanged: i.flanged,
    });
    let run = Run {
        points: points.clone(),
        ends: [end(0), end(1)],
        items: items.collect(),
        radius,
        bent,
        gap: size.gap,
        flange: size.flange,
        gasket: size.gasket,
        stock: size.stock,
        // Of a duct a short piece is nothing unusual.
        shortest: match size.is_flat() {
            true => SHORTEST,
            false => size.outer.max(SHORTEST),
        },
    };
    let walked = run.walk().map_err(|fault| refused(data, fault))?;
    let mut findings = Vec::new();
    let mut ups = Vec::new();
    if size.is_flat() {
        let down = data.down.vector();
        ups = section::ups(&points, down);
        for (i, bad) in section::corners(data, size, &points, &ups, radius) {
            match bad {
                Bad::Narrow(half) => {
                    let what = format!("{}: {radius:.1} mm, {half:.1} mm", i + 2);
                    return Err(told("err_pipe_radius", what));
                }
                Bad::Skew => findings.push(Finding {
                    key: "warn_pipe_skew",
                    what: (i + 2).to_string(),
                    at: points[i + 1],
                }),
            }
        }
        if size.open {
            let spilling = section::spilling(&points, &ups, down);
            findings.extend(spilling.into_iter().map(|leg| Finding {
                key: "warn_pipe_open",
                what: (leg + 1).to_string(),
                at: points[leg].midpoint(points[leg + 1]),
            }));
        }
    }
    let mut held = Held::default();
    if data.holders > 0.0 {
        held = holders(&run, &walked, data.holders).ok_or("err_pipe_holders")?;
        if let Some((gap, from)) = held.wide {
            findings.push(Finding {
                key: "warn_pipe_holders",
                what: format!("{}: {gap:.0} mm > {:.0} mm", from.leg + 1, data.holders),
                at: place(&points, from),
            });
        }
    }
    for (i, c) in walked.corners.iter().enumerate() {
        if bent || c.turn == 0.0 {
            continue;
        }
        let off = nearest_elbow(c.turn, &ELBOWS).filter(|n| n.1 > data.give + 1e-9);
        if let Some((elbow, _)) = off {
            let [turn, elbow] = [c.turn, elbow].map(f64::to_degrees);
            findings.push(Finding {
                key: "warn_pipe_elbow",
                what: format!("{}: {turn:.2}\u{b0}, {elbow:.0}\u{b0}", i + 2),
                at: points[i + 1],
            });
        }
    }
    for p in &walked.pieces {
        let leg = p.from.leg;
        if p.length < run.shortest {
            let along = (points[leg + 1] - points[leg]).normalize();
            findings.push(Finding {
                key: "warn_pipe_short",
                what: format!("{}: {:.1} mm < {:.0} mm", leg + 1, p.length, run.shortest),
                at: points[leg] + p.from.at * along,
            });
        }
        if bent && p.cut.len() > 1 {
            findings.push(Finding {
                key: "warn_pipe_long",
                what: format!("{:.0} mm > {:.0} mm", p.length, size.stock),
                at: points[leg],
            });
        }
    }
    for (i, (p, wanted)) in points.iter().zip(&given).enumerate() {
        let missed = p.distance(*wanted);
        if data.points[i].place.is_some() && missed > MET {
            findings.push(Finding {
                key: "warn_pipe_fall",
                what: format!("{}: {missed:.1} mm", i + 1),
                at: *wanted,
            });
        }
    }
    Ok(Worked {
        size: size.clone(),
        points,
        run,
        walked,
        held,
        ups,
        findings,
    })
}

/// The radius of the corners, and whether the pipe is bent there.
fn corners(data: &PipeRun, size: &PipeSize, has: bool) -> Result<(f64, bool), Failure> {
    let (radius, bent) = match data.corners {
        PipeCorners::Long => (size.long, false),
        PipeCorners::Short => (size.short, false),
        PipeCorners::Bent(r) => (r, true),
    };
    if !has {
        return Ok((0.0, bent));
    }
    // Those of a duct are looked at one by one.
    let half = match size.is_flat() {
        true => 0.0,
        false => 0.5 * size.outer + data.cover,
    };
    if radius.is_finite() && radius > half {
        return Ok((radius, bent));
    }
    Err(match !bent && radius == 0.0 {
        true => told("err_pipe_no_elbow", size.name.clone()),
        false => told("err_pipe_radius", format!("{radius:.1} mm")),
    })
}

fn check(data: &PipeRun, s: &PipeSize) -> Result<(), Failure> {
    let fine = |v: &f64| v.is_finite() && *v >= 0.0;
    let sizes = [
        s.outer,
        s.wall,
        s.height,
        s.long,
        s.short,
        s.flange,
        s.flange_diameter,
        s.flange_thickness,
        s.gasket,
        s.gap,
        s.stock,
        s.pressure,
    ];
    let own = [data.give, data.cover, data.saw, data.holders];
    if !sizes.iter().chain(&own).all(fine) || s.outer == 0.0 || s.wall == 0.0 {
        return Err(told("err_pipe_value", s.name.clone()));
    }
    if s.open && !s.is_flat() {
        return Err(told("err_pipe_open", s.name.clone()));
    }
    let thin = match s.is_flat() {
        true => s.outer.min(s.height),
        false => s.outer,
    };
    if 2.0 * s.wall >= thin {
        return Err(told("err_pipe_wall", s.name.clone()));
    }
    // Without a length there is no flange, whatever else its row says.
    let drawn = s.flange > 0.0 && s.flange_diameter > 0.0 && s.flange_thickness > 0.0;
    if drawn && (s.flange_diameter <= s.outer || s.flange_thickness > s.flange) {
        return Err(told("err_pipe_flange_size", s.name.clone()));
    }
    // A leg that falls more steeply is not level.
    if !(fine(&data.fall) && data.fall < 1.0) {
        return Err("err_pipe_fall".into());
    }
    let twice = |s: &PipeSize| data.class.iter().filter(|t| t.name == s.name).count() > 1;
    if data.class.iter().any(twice) {
        return Err("err_pipe_name".into());
    }
    if data
        .points
        .iter()
        .any(|p| p.at.iter().any(|v| !v.is_finite()))
    {
        return Err("err_pipe_value".into());
    }
    Ok(())
}

fn refused(data: &PipeRun, fault: Fault) -> Failure {
    match fault {
        Fault::Value => "err_pipe_value".into(),
        Fault::Back(p) => told("err_pipe_back", (p + 1).to_string()),
        Fault::Leg(leg, by) => told("err_pipe_leg", format!("{}: {by:.1} mm", leg + 1)),
        Fault::Item(i, by) => {
            let item = &data.items[i];
            let name = match item.name.as_str() {
                "" => (i + 1).to_string(),
                name => name.to_owned(),
            };
            told("err_pipe_item", format!("{name}, {}: {by:.1} mm", item.leg))
        }
    }
}
