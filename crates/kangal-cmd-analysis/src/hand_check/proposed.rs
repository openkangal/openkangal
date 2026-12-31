// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the part, its material and the loads of a study say of the inputs
//! of a formula (docs/design/hand-calculation.md, "Proposed values").

use crate::analysis::{Analysis, Load, PointAxes, Study};
use crate::analysis_axes::in_part;
use crate::analysis_bodies::{is_structure, material_of_body, taking};
use crate::analysis_source::Sources;
use crate::analysis_state::{mass, material};
use crate::build::Shape;
use glam::DVec3;
use kangal_handcalc::Proposed;
use kangal_kernel::surface::Surface;
use kangal_matdata::{TemperatureUnit, Unit};

/// A cylinder is round all about when its pull outwards cancels to this
/// part: a fillet is not.
const CLOSED: f64 = 0.02;
/// A force goes along a side when the cosine between them is above this.
const ALONG: f64 = 0.99;
/// A plate is thinner than this part of its shorter side.
const FLAT: f64 = 0.2;

/// `v` as a vector of the part; along the directions of a face, which are
/// not read here, only its size is right.
fn in_directions(axes: PointAxes, v: [f64; 3]) -> DVec3 {
    let own = axes.directions().map(|d| d.map(DVec3::from));
    own.map_or(DVec3::from(v), |own| in_part(own, v))
}

/// The numbers a study offers; those that are not known are absent.
#[derive(Debug, Default)]
pub(crate) struct Design {
    /// Young's modulus, Poisson's ratio, density and strength.
    material: Option<[f64; 4]>,
    /// MPa·√m.
    toughness: Option<f64>,
    /// W/(m·K) and J/(kg·K).
    warmth: [Option<f64>; 2],
    /// The box around the bodies, the longest side first, and the way of that.
    sides: Option<[f64; 3]>,
    long: Option<DVec3>,
    /// The diameters of the holes and of the round outsides.
    holes: Vec<f64>,
    outsides: Vec<f64>,
    force: Option<f64>,
    /// Does the force go along the longest side?
    pulls: bool,
    /// Does a moment turn the part about its longest side?
    turns: bool,
    pressure: Option<f64>,
    speed: Option<f64>,
    mass: Option<f64>,
}

impl Design {
    pub(crate) fn of(a: &Analysis, study: &Study, sources: &Sources) -> Design {
        let mut out = Design::default();
        out.read_loads(study);
        let Some(source) = &sources.source else {
            return out;
        };
        out.mass = mass(a, study, source);
        let bodies = taking(a, source);
        let first = bodies.first().map(|b| b.entry);
        let own = match first {
            Some(entry) => material_of_body(a, study, source, entry),
            None => material(a, study, source),
        };
        out.toughness = own.as_ref().and_then(|m| {
            let kelvin = TemperatureUnit::Celsius.to_kelvin(a.temperature.unwrap_or(20.0));
            let v = m.data.as_ref()?.fracture_toughness_at(kelvin).ok()?;
            Some(v / Unit::MPaSqrtM.factor())
        });
        if let Some(data) = own.as_ref().and_then(|m| m.data.as_ref()) {
            let kelvin = TemperatureUnit::Celsius.to_kelvin(a.temperature.unwrap_or(20.0));
            out.warmth = [
                data.conductivity_at(kelvin).ok().map(|k| k[0]),
                // mJ/(kg·K) there.
                data.heat_capacity_at(kelvin).ok().map(|c| 1e-3 * c),
            ];
        }
        out.material = own.map(|m| {
            [
                m.young_modulus,
                m.poisson_ratio,
                m.density,
                m.yield_strength,
            ]
        });
        let single = || source.solid(a.mesh_of(study).body).into_iter();
        let solids: Vec<&Shape> = match is_structure(a) {
            true => bodies.iter().map(|b| b.solid).collect(),
            false => single().collect(),
        };
        out.read_solids(&solids);
        out.read_ways(study);
        out
    }

    fn read_loads(&mut self, study: &Study) {
        let mut force = DVec3::ZERO;
        let mut square = 0.0;
        // One number does not say a pressure that differs from place to place.
        let even = study.loads.iter().filter(|l| l.varies.is_none());
        for load in even.map(|l| l.what) {
            match load {
                Load::DistributedForce(f) | Load::Bearing(f) => force += DVec3::from(f),
                Load::Remote { force: f, axes, .. } => force += in_directions(axes, f),
                Load::NormalForce(f) => square += f.abs(),
                Load::Pressure(p) => self.pressure = self.pressure.or(Some(p.abs())),
                Load::Rotation { speed, .. } => self.speed = self.speed.or(Some(speed.abs())),
                _ => {}
            }
        }
        // Forces square to a face have no direction of their own here.
        let force = if force == DVec3::ZERO {
            square
        } else {
            force.length()
        };
        self.force = (force > 0.0).then_some(force);
    }

    /// How forces and moments lie to the longest side.
    fn read_ways(&mut self, study: &Study) {
        let Some(long) = self.long else { return };
        let along = |v: DVec3| v != DVec3::ZERO && v.normalize().dot(long).abs() > ALONG;
        let (mut force, mut moment) = (DVec3::ZERO, DVec3::ZERO);
        for load in study.loads.iter().map(|l| l.what) {
            match load {
                Load::DistributedForce(f) | Load::Bearing(f) => force += DVec3::from(f),
                Load::Remote {
                    force: f,
                    moment: m,
                    axes,
                    ..
                } => {
                    // Which way a face looks is not read here.
                    if axes.directions().is_none() {
                        return;
                    }
                    force += in_directions(axes, f);
                    moment += in_directions(axes, m);
                }
                _ => {}
            }
        }
        self.pulls = along(force);
        self.turns = force == DVec3::ZERO && along(moment);
    }

    /// The formula that has these loads on such a part; `None`: none has.
    pub(crate) fn formula(&self) -> Option<&'static str> {
        let (hole, round) = (!self.holes.is_empty(), !self.outsides.is_empty());
        let [long, middle, thin] = self.sides?;
        // A plate or a disc: its thickness is small beside both others.
        let flat = thin < FLAT * middle;
        match (self.force, self.pressure, self.speed) {
            (None, None, None) if self.turns => Some("shaft"),
            (None, None, Some(_)) if round => Some("spinning"),
            (None, Some(_), None) => match (hole, round) {
                (true, true) => Some("cylinder"),
                (false, true) if flat => Some("round_plate"),
                (false, false) if flat => Some("rectangular_plate"),
                _ => None,
            },
            (Some(_), None, None) if self.pulls && hole && !round => Some("hole"),
            (Some(_), None, None) if self.pulls => Some("bar"),
            (Some(_), None, None) if long > middle => Some("beam"),
            _ => None,
        }
    }

    fn read_solids(&mut self, solids: &[&Shape]) {
        let points = solids.iter().flat_map(|s| &s.mesh.tris).flat_map(|t| t.p);
        let bounds = points.fold(None, |b: Option<[DVec3; 2]>, p| {
            let [lo, hi] = b.unwrap_or([p, p]);
            Some([lo.min(p), hi.max(p)])
        });
        self.long = bounds.map(|[lo, hi]| {
            let size = hi - lo;
            let axes = DVec3::AXES.into_iter();
            let longer = |a: DVec3, b: DVec3| if b.dot(size) > a.dot(size) { b } else { a };
            axes.reduce(longer).unwrap_or(DVec3::X)
        });
        self.sides = bounds.map(|[lo, hi]| {
            let mut sides = (hi - lo).to_array();
            sides.sort_by(|a, b| b.total_cmp(a));
            sides
        });
        for solid in solids {
            for round in rounds(solid) {
                match round.hole {
                    true => self.holes.push(round.diameter),
                    false => self.outsides.push(round.diameter),
                }
            }
        }
    }

    /// The value of an input that is `what`.
    pub(crate) fn proposed(&self, what: Proposed) -> Option<f64> {
        let known = |v: f64| (v > 0.0).then_some(v);
        let smallest = |all: &[f64]| all.iter().copied().reduce(f64::min);
        let largest = |all: &[f64]| all.iter().copied().reduce(f64::max);
        match what {
            Proposed::Usual => None,
            Proposed::Young => self.material.and_then(|m| known(m[0])),
            Proposed::Poisson => self.material.and_then(|m| known(m[1])),
            Proposed::Density => self.material.and_then(|m| known(m[2])),
            Proposed::Toughness => self.toughness,
            Proposed::Yield => self.material.and_then(|m| known(m[3])),
            Proposed::Longest => self.sides.map(|s| s[0]),
            Proposed::Middle => self.sides.map(|s| s[1]),
            Proposed::Shortest => self.sides.map(|s| s[2]),
            Proposed::Bore => smallest(&self.holes),
            Proposed::Outside => largest(&self.outsides),
            Proposed::Force => self.force,
            Proposed::Pressure => self.pressure,
            Proposed::Speed => self.speed.and_then(known),
            Proposed::Mass => self.mass,
            Proposed::Conductivity => self.warmth[0],
            Proposed::HeatCapacity => self.warmth[1],
        }
    }
}

/// A cylinder round all about: a hole, a pin.
struct Round {
    diameter: f64,
    hole: bool,
}

/// The full cylinders of `solid`; the faces of one that is divided along its
/// length count together.
fn rounds(solid: &Shape) -> Vec<Round> {
    struct Found {
        radius: f64,
        origin: DVec3,
        axis: DVec3,
        /// The sum of the areas, that of the normals by area, and how far
        /// these point away from the axis.
        area: f64,
        normal: DVec3,
        outwards: f64,
    }
    let mut found: Vec<Found> = Vec::new();
    let mut of_face: Vec<Option<usize>> = Vec::new();
    for face in &solid.solid.faces {
        let Surface::Cylinder(c) = &face.surface else {
            of_face.push(None);
            continue;
        };
        let (origin, axis) = (c.frame.origin, c.frame.z);
        let near = 1e-6 * c.radius;
        let same = |f: &Found| {
            (f.radius - c.radius).abs() < near
                && f.axis.cross(axis).length() < 1e-6
                && (origin - f.origin).reject_from(f.axis).length() < near
        };
        let at = found.iter().position(same).unwrap_or_else(|| {
            found.push(Found {
                radius: c.radius,
                origin,
                axis,
                area: 0.0,
                normal: DVec3::ZERO,
                outwards: 0.0,
            });
            found.len() - 1
        });
        of_face.push(Some(at));
    }
    for t in &solid.mesh.tris {
        let at = of_face.get(t.face as usize).copied().flatten();
        let Some(f) = at.and_then(|i| found.get_mut(i)) else {
            continue;
        };
        let [a, b, c] = t.p;
        let normal = (b - a).cross(c - a) / 2.0;
        let away = ((a + b + c) / 3.0 - f.origin).reject_from(f.axis);
        f.area += normal.length();
        f.normal += normal;
        f.outwards += normal.dot(away);
    }
    let closed = |f: &Found| f.area > 0.0 && f.normal.length() < CLOSED * f.area;
    let round = |f: Found| Round {
        diameter: 2.0 * f.radius,
        hole: f.outwards < 0.0,
    };
    found.into_iter().filter(closed).map(round).collect()
}
