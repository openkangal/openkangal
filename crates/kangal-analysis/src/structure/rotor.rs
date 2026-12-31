// SPDX-License-Identifier: AGPL-3.0-or-later
//! A rotor of beams and discs made from solids, for `kangal-rotor`
//! (docs/design/rotor-dynamics.md, "From solids").

use super::check::{check, density, refuse};
use super::masses::refuse_any;
use super::Structure;
use crate::frequency::TONNE_PER_MM3;
use crate::{AnalysisError, Meshed};
use glam::{DMat3, DVec3};
use kangal_geom::measure::solid_mass_properties;
use kangal_geom::surface::Surface;
use kangal_post::{Model, Plane, Section};
use kangal_rotor::{Bearing, BearingPoint, Disc, OutOfRound, Rotor, ShaftPiece};
use std::f64::consts::PI;

/// Where a bearing carries the shaft.
#[derive(Clone, Debug, PartialEq)]
pub struct BearingPlace {
    /// Along the axis from its point, mm.
    pub at: f64,
    /// N/mm and N s/mm, by rising speed (rad/s).
    pub points: Vec<BearingPoint>,
}

/// How the bodies of a structure make a rotor.
#[derive(Clone, Debug, PartialEq)]
pub struct RotorPlan {
    /// A point of the axis and its direction; the turning is right-handed.
    pub point: DVec3,
    pub direction: DVec3,
    /// Bodies that count as rigid discs at their centre of mass: wheels. The
    /// others are the shaft.
    pub wheels: Vec<usize>,
    pub bearings: Vec<BearingPlace>,
    /// The shaft is cut in at least so many pieces.
    pub pieces: usize,
    /// The damping of the shaft's material as a time, see
    /// [`ShaftPiece::loss_time`].
    pub loss_time: f64,
}

/// The rotor, in mm, N, t and s, with what to say about it. Restraints and
/// joints of the structure are not looked at.
#[derive(Clone, Debug)]
pub struct RotorModel {
    pub rotor: Rotor,
    /// How far each piece of its shaft is from round.
    pub out_of_round: Vec<OutOfRound>,
    /// The station of each wheel, in the order of the plan.
    pub wheels: Vec<usize>,
    pub notes: Vec<String>,
}

/// Two places closer than this part of the length are one station.
const SAME: f64 = 1e-4;
/// A wheel whose centre of mass is further off the axis than this part of its
/// size is not a wheel about it.
const OFF_AXIS: f64 = 0.02;
/// A flat face stands across the axis when its normal is this close to it.
const ACROSS: f64 = 1e-6;
/// The section of a round piece differs from round by up to this because its
/// edge is a row of chords.
const ROUND: f64 = 3e-3;

/// Cuts the shaft bodies across the axis: every piece becomes a round, hollow
/// beam with the area and the second moment of its sections.
pub fn rotor_of(
    structure: &Structure,
    meshed: &[&Meshed],
    plan: &RotorPlan,
) -> Result<RotorModel, AnalysisError> {
    check(structure)?;
    refuse_any(structure, "a rotor study")?;
    super::by_place::refuse_any(structure, "a rotor")?;
    let direction = (plan.direction.try_normalize())
        .ok_or(AnalysisError::BadInput("the direction of the axis"))?;
    let count = structure.bodies.len();
    if meshed.len() != count || plan.wheels.iter().any(|w| *w >= count) {
        return Err(AnalysisError::BadInput("a body of the rotor is not there"));
    }
    if !(1..=1000).contains(&plan.pieces) {
        return Err(AnalysisError::BadInput("the number of pieces of the shaft"));
    }
    let mut notes = Vec::new();
    let mut discs = Vec::with_capacity(plan.wheels.len());
    for &w in &plan.wheels {
        discs.push(wheel(structure, w, plan.point, direction, &mut notes)?);
    }
    let shaft: Vec<usize> = (0..count).filter(|b| !plan.wheels.contains(b)).collect();
    let mut models = Vec::with_capacity(shaft.len());
    for &b in &shaft {
        models.push(ShaftBody::new(
            structure, b, meshed[b], plan.point, direction,
        )?);
    }
    let stations = stations(&models, &discs, plan)?;
    let nearest = |at: f64| {
        let away = |i: &usize| (stations[*i] - at).abs();
        (0..stations.len())
            .min_by(|a, b| away(a).total_cmp(&away(b)))
            .unwrap_or(0)
    };
    let (mut pieces, mut out_of_round) = (Vec::new(), Vec::new());
    for body in &models {
        let mut own = Vec::new();
        for gap in 0..stations.len() - 1 {
            let found = body.piece(gap, [stations[gap], stations[gap + 1]], plan)?;
            if let Some((piece, off)) = found {
                own.push(piece);
                out_of_round.push(off);
            }
        }
        body.fill(&mut own, &stations);
        pieces.extend(own);
    }
    let wheels: Vec<usize> = discs.iter().map(|d| nearest(d.0)).collect();
    let rotor = Rotor {
        discs: (discs.iter().zip(&wheels))
            .map(|(d, &station)| Disc { station, ..d.1 })
            .collect(),
        bearings: (plan.bearings.iter())
            .map(|b| Bearing {
                station: nearest(b.at),
                points: b.points.clone(),
            })
            .collect(),
        shaft: pieces,
        housing: None,
        without_shear: false,
        stations,
    };
    if let Some(gap) =
        (0..rotor.stations.len() - 1).find(|g| !rotor.shaft.iter().any(|p| p.gap == *g))
    {
        return Err(refuse(format!(
            "between {:.2} mm and {:.2} mm along the axis there is no shaft",
            rotor.stations[gap],
            rotor.stations[gap + 1]
        )));
    }
    Ok(RotorModel {
        rotor,
        out_of_round,
        wheels,
        notes,
    })
}

/// A wheel as a disc, and its place along the axis.
fn wheel(
    structure: &Structure,
    w: usize,
    point: DVec3,
    direction: DVec3,
    notes: &mut Vec<String>,
) -> Result<(f64, Disc), AnalysisError> {
    let body = &structure.bodies[w];
    let density = density(body, "its inertia")? * TONNE_PER_MM3;
    let p = solid_mass_properties(body.solid)
        .ok_or_else(|| refuse(format!("{} has no volume", body.name)))?;
    let inertia: DMat3 = p.inertia(density);
    let polar = direction.dot(inertia * direction);
    let mass = density * p.volume;
    let from = p.centroid - point;
    let off = from.reject_from_normalized(direction).length();
    let size = (polar / mass).sqrt();
    if off > OFF_AXIS * size {
        return Err(refuse(format!(
            "the centre of mass of {} is {off:.3} mm off the axis: it is no wheel about it",
            body.name
        )));
    }
    if off > 1e-6 * size {
        notes.push(format!(
            "{} has an unbalance of {:.3} g mm by its shape",
            body.name,
            1e6 * mass * off
        ));
    }
    let across = 0.5 * (inertia.x_axis.x + inertia.y_axis.y + inertia.z_axis.z - polar);
    let disc = Disc {
        station: 0,
        mass,
        polar,
        diametral: across,
    };
    Ok((from.dot(direction), disc))
}

/// A body of the shaft, ready to be cut.
struct ShaftBody {
    model: Model,
    point: DVec3,
    direction: DVec3,
    /// Along the axis.
    ends: [f64; 2],
    /// Where a flat face stands across the axis: the section jumps there.
    shoulders: Vec<f64>,
    young: f64,
    poisson: f64,
    density: f64,
    /// Of the solid, mm³.
    volume: f64,
}

impl ShaftBody {
    fn new(
        structure: &Structure,
        b: usize,
        meshed: &Meshed,
        point: DVec3,
        direction: DVec3,
    ) -> Result<ShaftBody, AnalysisError> {
        let body = &structure.bodies[b];
        let along = |n: &[f64; 3]| (DVec3::from(*n) - point).dot(direction);
        let (mut lo, mut hi) = (f64::MAX, f64::MIN);
        for h in meshed.mesh.nodes.iter().map(along) {
            (lo, hi) = (lo.min(h), hi.max(h));
        }
        let shoulders = (body.solid.faces.iter())
            .filter_map(|f| match &f.surface {
                Surface::Plane(p) => Some((p.origin, p.x.cross(p.y))),
                _ => None,
            })
            .filter(|(_, normal)| normal.cross(direction).length() < ACROSS)
            .map(|(origin, _)| (origin - point).dot(direction))
            .collect();
        Ok(ShaftBody {
            shoulders,
            model: Model::new(meshed.mesh.clone()).map_err(|e| refuse(e.to_string()))?,
            point,
            direction,
            ends: [lo, hi],
            young: body.material.young,
            poisson: body.material.poisson,
            density: density(body, "its inertia")? * TONNE_PER_MM3,
            volume: solid_mass_properties(body.solid)
                .ok_or_else(|| refuse(format!("{} has no volume", body.name)))?
                .volume,
        })
    }

    /// Area and second moment about a line across the axis (the mean of all
    /// such lines) of the section at `at`, and how far it is from round: with
    /// `e` the part and `a` the angle of [`OutOfRound`], `e cos 2a` and
    /// `e sin 2a`, `a` from any line across the axis.
    fn section(&self, at: f64) -> Result<[f64; 4], AnalysisError> {
        let plane = Plane::new(self.point + at * self.direction, self.direction)
            .map_err(|e| refuse(e.to_string()))?;
        let patch = Section::new(&self.model, plane).sheet().plain();
        let (mut area, mut polar) = (0.0, 0.0);
        let x = self.direction.any_orthonormal_vector();
        let y = self.direction.cross(x);
        let (mut off, mut first) = ([0.0; 2], DVec3::ZERO);
        for t in &patch.triangles {
            let [a, b, c] = t.map(|n| {
                (patch.points[n as usize] - self.point).reject_from_normalized(self.direction)
            });
            let own = 0.5 * (b - a).cross(c - a).length();
            area += own;
            // Exact for a square: the middles of the sides.
            let middles = [a + b, b + c, c + a].map(|m| 0.25 * m.length_squared());
            polar += own / 3.0 * middles.iter().sum::<f64>();
            for m in [a + b, b + c, c + a].map(|m| 0.5 * m) {
                let (u, v) = (m.dot(x), m.dot(y));
                off[0] += own / 3.0 * (u * u - v * v);
                off[1] += own / 3.0 * 2.0 * u * v;
            }
            first += own / 3.0 * (a + b + c);
        }
        // It bends about the middle of the section, which one flat moves off
        // the axis.
        if area > 0.0 {
            let (u, v) = (first.dot(x), first.dot(y));
            polar -= (u * u + v * v) / area;
            off[0] -= (u * u - v * v) / area;
            off[1] -= 2.0 * u * v / area;
        }
        let [even, askew] = off.map(|o| if polar > 0.0 { o / polar } else { 0.0 });
        Ok([area, 0.5 * polar, even, askew])
    }

    /// The part of this body between two places as a round beam. Three cuts;
    /// the bending adds up along the piece, so its stiffness is the mean of
    /// the inverse.
    fn piece(
        &self,
        gap: usize,
        [from, to]: [f64; 2],
        plan: &RotorPlan,
    ) -> Result<Option<(ShaftPiece, OutOfRound)>, AnalysisError> {
        let middle = 0.5 * (from + to);
        if middle <= self.ends[0] || middle >= self.ends[1] {
            return Ok(None);
        }
        let (mut area, mut soft) = (0.0, 0.0);
        let mut off = [0.0; 2];
        for part in [1.0 / 6.0, 0.5, 5.0 / 6.0] {
            let [a, i, even, askew] = self.section(from + part * (to - from))?;
            if !(a > 0.0 && i > 0.0) {
                return Ok(None);
            }
            area += a / 3.0;
            soft += 1.0 / i / 3.0;
            off = [off[0] + even / 3.0, off[1] + askew / 3.0];
        }
        // A = pi/4 (D² - d²), I = pi/64 (D⁴ - d⁴).
        // Where the section changes much inside the piece the second moment is
        // too small for the area: the area is kept, for the mass hangs on it.
        let less = 4.0 * area / PI;
        let more = (16.0 / (soft * area)).max(less);
        let part = off[0].hypot(off[1]);
        let own = match part > ROUND {
            true => OutOfRound {
                part,
                angle: 0.5 * off[1].atan2(off[0]),
            },
            false => OutOfRound::default(),
        };
        let piece = ShaftPiece {
            gap,
            outer: (0.5 * (more + less)).sqrt(),
            inner: (0.5 * (more - less)).sqrt(),
            young: self.young,
            poisson: self.poisson,
            density: self.density,
            loss_time: plan.loss_time,
        };
        Ok(Some((piece, own)))
    }

    /// Widens `pieces`, all of this body, until they have the volume of its
    /// solid: the edge of a section is a row of chords, a little inside the
    /// round face.
    fn fill(&self, pieces: &mut [ShaftPiece], stations: &[f64]) {
        let volume = |p: &ShaftPiece| {
            let long = stations[p.gap + 1] - stations[p.gap];
            0.25 * PI * (p.outer.powi(2) - p.inner.powi(2)) * long
        };
        let cut: f64 = pieces.iter().map(volume).sum();
        if cut > 0.0 {
            let wider = (self.volume / cut).sqrt();
            for p in pieces {
                p.outer *= wider;
                p.inner *= wider;
            }
        }
    }
}

/// The ends and shoulders of the shaft bodies, wheels and bearings, and enough
/// between them.
fn stations(
    shaft: &[ShaftBody],
    discs: &[(f64, Disc)],
    plan: &RotorPlan,
) -> Result<Vec<f64>, AnalysisError> {
    let ends = shaft.iter().flat_map(|b| b.ends);
    let (lo, hi) = ends
        .clone()
        .fold((f64::MAX, f64::MIN), |(l, h), z| (l.min(z), h.max(z)));
    if !(hi > lo) {
        return Err(refuse(
            "the rotor has no shaft: at least one body must not be a wheel".into(),
        ));
    }
    let same = SAME * (hi - lo);
    let carried = discs.iter().map(|d| (d.0, "a wheel"));
    let borne = plan.bearings.iter().map(|b| (b.at, "a bearing"));
    let mut own: Vec<f64> = ends.collect();
    own.extend(
        shaft
            .iter()
            .flat_map(|b| &b.shoulders)
            .map(|z| z.clamp(lo, hi)),
    );
    for (at, what) in carried.chain(borne) {
        if !(at >= lo - same && at <= hi + same) {
            return Err(refuse(format!(
                "{what} at {at:.2} mm along the axis is not on the shaft, which goes from \
                 {lo:.2} mm to {hi:.2} mm"
            )));
        }
        own.push(at.clamp(lo, hi));
    }
    own.sort_by(f64::total_cmp);
    own.dedup_by(|b, a| *b - *a <= same);
    let step = (hi - lo) / plan.pieces as f64;
    let mut out = vec![own[0]];
    for w in own.windows(2) {
        let count = ((w[1] - w[0]) / step - 1e-9).ceil().max(1.0) as usize;
        out.extend((1..=count).map(|i| w[0] + (w[1] - w[0]) * i as f64 / count as f64));
    }
    Ok(out)
}
