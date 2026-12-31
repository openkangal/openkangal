// SPDX-License-Identifier: AGPL-3.0-or-later
//! The magnetic field over time: coils with currents or voltages of any
//! course, the currents they drive in metal, and bodies that move together
//! along a line (docs/design/moving-fields.md).

use super::conductors::refused;
use super::electric::electro_error;
use super::magnetic::{MagneticCase, MagneticGives, MagneticLaw};
use super::magnets::materials;
use super::skins::{Means, Skins};
use super::space::{space, Space};
use super::windings::{coils, conductivity, Coil, CONDUCTS};
use super::Way;
use crate::structure::{BodyFace, BodyRange};
use crate::{AnalysisError, Stage, Watch};
use glam::DVec3;
use kangal_electro::magnetic::{
    pull_table, run, Asked, Body, Fed, MagneticModel, Motion, PullTable, Ran, Row, Steps, Stretch,
    TimedCoil, TimedModel, Winding,
};
use kangal_electro::{Order, SolveOptions, MU_0};
use std::f64::consts::TAU;

/// How the values of all coils run, as a part of what each has typed.
#[derive(Clone, Debug, PartialEq)]
pub enum FieldCourse {
    /// From 0 s on.
    Constant,
    /// Hz, and degrees by which it runs ahead.
    Sine { frequency: f64, ahead: f64 },
    /// s and the part, by rising time; two rows at one time are a jump.
    Table(Vec<[f64; 2]>),
}

impl FieldCourse {
    /// At a time; where it jumps, before that.
    pub fn at(&self, t: f64) -> f64 {
        match self {
            FieldCourse::Constant => 1.0,
            FieldCourse::Sine { frequency, ahead } => {
                (TAU * frequency * t + ahead.to_radians()).sin()
            }
            FieldCourse::Table(rows) => {
                let next = rows.partition_point(|r| r[0] < t);
                match (next.checked_sub(1).map(|i| rows[i]), rows.get(next)) {
                    (Some(a), Some(b)) => a[1] + (b[1] - a[1]) * (t - a[0]) / (b[0] - a[0]),
                    (Some(a), None) => a[1],
                    (None, Some(b)) => b[1],
                    (None, None) => 0.0,
                }
            }
        }
    }

    pub fn breaks(&self) -> Vec<f64> {
        match self {
            FieldCourse::Table(rows) => rows.iter().map(|r| r[0]).collect(),
            _ => Vec::new(),
        }
    }

    /// The largest part there is.
    fn largest(&self) -> f64 {
        match self {
            FieldCourse::Table(rows) => kangal_field::largest(rows.iter().map(|r| r[1].abs())),
            _ => 1.0,
        }
    }

    /// Steps longer than this would pass over it.
    fn longest(&self) -> f64 {
        match self {
            // The pull has twice its frequency.
            FieldCourse::Sine { frequency, .. } => 1.0 / (40.0 * frequency),
            _ => f64::INFINITY,
        }
    }
}

/// Bodies that move as one.
#[derive(Clone, Debug, PartialEq)]
pub struct Moved {
    pub name: String,
    pub on: Vec<BodyFace>,
    pub direction: DVec3,
    /// kg; `None`: that of the bodies.
    pub mass: Option<f64>,
    /// kg/mm³ of each body of the case.
    pub density: Vec<Option<f64>>,
    /// Its weight counts, along -Z.
    pub is_heavy: bool,
    /// mm/s, whatever that takes; `None`: it is free.
    pub speed: Option<f64>,
    /// N along the way; N/mm; N s/mm.
    pub load: f64,
    pub stiffness: f64,
    pub damping: f64,
    /// mm from where it is drawn.
    pub ends: [f64; 2],
    pub back: f64,
}

/// mm/s².
const GRAVITY: f64 = 9806.65;
const NEWTON: f64 = 1e-3;

#[derive(Clone, Debug)]
pub struct TimedCase<'a> {
    /// The current of each coil is the value its course counts from: A in one
    /// turn, or V. Its circuits and what was before do not count.
    pub field: MagneticCase<'a>,
    /// Of each source: ohm outside of the coil when it is on a voltage.
    pub on_voltage: Vec<Option<f64>>,
    /// Bodies in which no currents go around.
    pub still: Vec<BodyFace>,
    pub course: FieldCourse,
    pub moved: Option<Moved>,
    /// s.
    pub end: f64,
    /// How far a step may be off, as a part of the largest change.
    pub within: f64,
}

/// A coil as it turned out.
#[derive(Clone, Debug, PartialEq)]
pub struct TimedWinding {
    pub name: String,
    pub turns: f64,
    pub on_voltage: bool,
    /// Ω, with what is outside of it.
    pub resistance: Option<f64>,
}

#[derive(Clone, Debug, Default)]
pub struct TimedResult {
    pub nodes: Vec<DVec3>,
    pub triangles: Vec<[u32; 3]>,
    pub faces: Vec<u32>,
    pub bodies: Vec<BodyRange>,
    /// At the nodes at the end, V·s/mm² and A/mm².
    pub flux: Vec<DVec3>,
    pub current: Vec<DVec3>,
    pub windings: Vec<TimedWinding>,
    pub rows: Vec<Row>,
    /// s and mm/s.
    pub hits: Vec<[f64; 2]>,
    /// J, of the currents in metal.
    pub heat: f64,
    /// The forces at the end, N.
    pub forces: Vec<(String, DVec3)>,
    /// Why it ended early.
    pub ended: Option<String>,
    /// Between which ways the mesh can follow, mm.
    pub reach: Option<[f64; 2]>,
    pub mass: Option<f64>,
    /// s after a jump from which on the elements follow the skin.
    pub resolved: Option<f64>,
    pub elements: usize,
    pub notes: Vec<String>,
}

/// What a course by tables needs.
pub struct PullResult {
    pub table: PullTable,
    pub winding: TimedWinding,
    /// kg, and N along the way that stay.
    pub mass: f64,
    pub load: f64,
    pub elements: usize,
    pub notes: Vec<String>,
}

/// The case with its mesh.
struct Laid {
    space: Space,
    coils: Vec<Coil>,
    windings: Vec<TimedWinding>,
    options: SolveOptions<'static>,
}

impl TimedCase<'_> {
    fn check(&self) -> Result<(), AnalysisError> {
        let refuse = |text: &str| Err(AnalysisError::Condition(text.into()));
        if !(self.end > 0.0 && self.end.is_finite()) || !(self.within > 0.0) {
            return refuse("the time of the course is not above 0");
        }
        if self.on_voltage.len() != self.field.sources.len() {
            return Err(AnalysisError::BadInput("how the coils are fed"));
        }
        let extra = &self.field.extra;
        if extra.outer != DVec3::ZERO || extra.before.is_some() || !extra.circuits.is_empty() {
            return Err(AnalysisError::BadInput(
                "what a field over time does not have",
            ));
        }
        for s in &self.field.sources {
            let other = match s.gives {
                MagneticGives::Coil { way, .. } => way == Way::Solid,
                MagneticGives::Magnet { .. } => false,
                MagneticGives::In(_) | MagneticGives::Out => true,
            };
            if other {
                return refused(&s.name, "only coils of wire and magnets run over time");
            }
        }
        Ok(())
    }

    fn laid(&self, watch: &mut Watch) -> Result<Laid, AnalysisError> {
        self.check()?;
        self.field.check()?;
        if !(watch.stage)(Stage::Mesh) {
            return Err(AnalysisError::Stopped);
        }
        let bodies: Vec<_> = (self.field.bodies.iter())
            .map(|b| (b.name.as_str(), b.solid, &b.mesh))
            .collect();
        let space = space(&bodies, &self.field.room, Vec::new(), watch)?;
        if !(watch.stage)(Stage::Solve) {
            return Err(AnalysisError::Stopped);
        }
        let options = SolveOptions {
            order: match self.field.second_order {
                true => Order::Second,
                false => Order::First,
            },
            ..SolveOptions::default()
        };
        let coils = coils(&self.field, &space, &options)?;
        let mut windings = Vec::new();
        for c in &coils {
            let name = &self.field.sources[c.source].name;
            let outside = self.on_voltage[c.source];
            let own = c.resistance();
            if outside.is_some() && own.is_none() {
                let why = "on a voltage its body needs a material with a resistivity";
                return refused(name, why);
            }
            windings.push(TimedWinding {
                name: name.clone(),
                turns: c.turns,
                on_voltage: outside.is_some(),
                resistance: own.map(|r| r + outside.unwrap_or(0.0)),
            });
        }
        Ok(Laid {
            space,
            coils,
            windings,
            options,
        })
    }

    fn model<'b>(&self, space: &'b Space) -> Result<MagneticModel<'b>, AnalysisError> {
        Ok(MagneticModel {
            mesh: &space.mesh,
            materials: materials(&self.field, &self.field.bodies)?,
            windings: Vec::new(),
            outside: space.outside,
        })
    }
}

impl Moved {
    /// The bodies, each once.
    fn regions(&self) -> Vec<u32> {
        let mut out: Vec<u32> = self.on.iter().map(|f| f.body as u32 + 1).collect();
        out.sort_unstable();
        out.dedup();
        out
    }

    fn stretch(&self, space: &Space, options: &SolveOptions) -> Result<Stretch, AnalysisError> {
        if self.on.is_empty() {
            return refused(&self.name, "it stands on no face");
        }
        let way = self.direction.normalize_or_zero().into();
        Stretch::new(&space.mesh, &self.regions(), way, options).map_err(electro_error)
    }

    /// kg.
    fn mass(&self, space: &Space) -> Result<f64, AnalysisError> {
        let mut sum = 0.0;
        for r in self.regions() {
            let own = (0..space.mesh.tets.len()).filter(|t| space.mesh.region[*t] == r);
            let volume: f64 = own.map(|t| space.mesh.volume(t)).sum();
            match (
                self.mass,
                self.density.get(r as usize - 1).copied().flatten(),
            ) {
                (Some(_), _) => {}
                (None, Some(density)) => sum += density * volume,
                (None, None) => {
                    let why = "a body in it has no density: type the mass";
                    return refused(&self.name, why);
                }
            }
        }
        Ok(self.mass.unwrap_or(sum))
    }

    /// N along the way that stay.
    fn load(&self, mass: f64) -> f64 {
        let weight = match self.is_heavy {
            true => -NEWTON * mass * GRAVITY * self.direction.normalize_or_zero().z,
            false => 0.0,
        };
        self.load + weight
    }

    fn motion(&self, mass: f64) -> Motion {
        match self.speed {
            Some(v) => Motion::Speed(v),
            None => Motion::Free(Body {
                mass,
                load: self.load(mass),
                stiffness: self.stiffness,
                damping: self.damping,
                ends: self.ends,
                back: self.back,
                start: 0.0,
            }),
        }
    }
}

/// s after a jump until the skin is as deep as two elements of the metal.
fn resolved(case: &TimedCase, space: &Space, conductivity: &[f64]) -> Option<f64> {
    let mut worst: Option<f64> = None;
    for (b, body) in case.field.bodies.iter().enumerate() {
        let own = conductivity[b + 1];
        if own == 0.0 {
            continue;
        }
        let permeability = match &body.law {
            MagneticLaw::Straight(p) => *p,
            MagneticLaw::Curve(points) => match points.get(1) {
                Some([h, b]) if *h > 0.0 => b / h / MU_0,
                _ => 1.0,
            },
        };
        let all = (0..space.mesh.tets.len()).filter(|t| space.mesh.region[*t] as usize == b + 1);
        let smallest = all.map(|t| space.mesh.size(t)).reduce(f64::min)?;
        let time = smallest * smallest * MU_0 * permeability * own;
        worst = Some(worst.map_or(time, |w| kangal_field::larger(w, time)));
    }
    worst
}

/// The course of the field itself.
pub fn compute_timed(case: &TimedCase, watch: &mut Watch) -> Result<TimedResult, AnalysisError> {
    let Laid {
        space,
        coils,
        windings,
        options,
    } = case.laid(watch)?;
    let stopped = watch.stopped;
    let options = SolveOptions {
        stopped: &stopped,
        ..options
    };
    let known = conductivity(&case.field);
    let is_coil = |b: usize| coils.iter().any(|c| c.body == b);
    let is_still = |b: usize| case.still.iter().any(|f| f.body == b);
    let conducts = |b: usize| {
        let resistivity = case.field.bodies[b].resistivity;
        resistivity.is_some_and(|r| r <= CONDUCTS) && !is_coil(b) && !is_still(b)
    };
    let mut own = vec![0.0];
    own.extend((0..case.field.bodies.len()).map(|b| if conducts(b) { known[b + 1] } else { 0.0 }));
    let stretch = match &case.moved {
        Some(m) => Some(m.stretch(&space, &options)?),
        None => None,
    };
    let mass = match &case.moved {
        Some(m) if m.speed.is_none() => Some(m.mass(&space)?),
        _ => None,
    };
    let resolved = resolved(case, &space, &own);
    let size: Vec<f64> = coils.iter().map(|c| c.current).collect();
    let model = TimedModel {
        field: case.model(&space)?,
        conductivity: own,
        coils: (coils.iter().zip(&windings))
            .map(|(c, w)| TimedCoil {
                name: w.name.clone(),
                turns: c.turns,
                density: c.flow.density.clone(),
                fed: match (w.on_voltage, w.resistance) {
                    (true, Some(r)) => Fed::Voltage(r),
                    _ => Fed::Current,
                },
            })
            .collect(),
        stretch: stretch.as_ref(),
    };
    let longest = case.course.longest().min(0.02 * case.end);
    let values = |t: f64| -> Vec<f64> { size.iter().map(|v| v * case.course.at(t)).collect() };
    let asked = Asked {
        end: case.end,
        steps: Steps::Fitted {
            first: 1e-2 * longest,
            longest,
            within: case.within,
        },
        values: &values,
        breaks: case.course.breaks(),
        motion: (case.moved.as_ref()).map_or(Motion::Still, |m| m.motion(mass.unwrap_or(1.0))),
    };
    let ran = run(&model, &asked, options, &mut |_| !stopped()).map_err(electro_error)?;
    let mut out = result(case, &space, &coils, ran);
    out.windings = windings;
    out.reach = stretch.as_ref().map(Stretch::range);
    out.mass = mass;
    out.resolved = resolved;
    Ok(out)
}

fn result(case: &TimedCase, space: &Space, coils: &[Coil], ran: Ran) -> TimedResult {
    let state = &ran.last.state;
    let mut density = vec![[[0.0; 3]; 4]; space.mesh.tets.len()];
    for (t, at) in &ran.last.eddy {
        density[*t as usize] = *at;
    }
    let last = ran.rows.last().map_or(&[][..], |r| &r.currents);
    for (c, current) in coils.iter().zip(last) {
        for (t, j) in &c.flow.density {
            density[*t as usize] = [j.map(|v| current * c.turns * v); 4];
        }
    }
    let regions = case.field.bodies.len() + 1;
    let skins = Skins::of(space);
    let bring = |at: &dyn Fn(usize, usize) -> [f64; 3]| -> Vec<DVec3> {
        let means: Vec<Means> = (0..regions)
            .map(|r| Means::of(space, r as u32, at))
            .collect();
        let own = |(v, region): &(usize, usize)| means[*region].at(*v).unwrap_or_default();
        skins.of.iter().map(own).collect()
    };
    let (flux, current) = (
        bring(&|t, k| state.corner_flux[t][k]),
        bring(&|t, k| density[t][k]),
    );
    let forces = case.field.bodies.iter().zip(state.forces.iter().skip(1));
    TimedResult {
        flux,
        current,
        forces: forces
            .map(|(b, f)| (b.name.clone(), f.force.into()))
            .collect(),
        nodes: skins.nodes,
        triangles: skins.triangles,
        faces: skins.faces,
        bodies: skins.bodies,
        rows: ran.rows,
        hits: ran.hits,
        heat: ran.heat,
        ended: ran.ended,
        elements: space.mesh.tets.len(),
        notes: space.notes.clone(),
        ..TimedResult::default()
    }
}

/// The table of a coil that pulls, from steady fields at `ways` places and
/// `currents` currents.
pub fn compute_pull(
    case: &TimedCase,
    [ways, currents]: [usize; 2],
    watch: &mut Watch,
) -> Result<PullResult, AnalysisError> {
    let Some(moved) = &case.moved else {
        let why = "a course by tables needs a Moving Body";
        return Err(AnalysisError::Condition(why.into()));
    };
    if moved.speed.is_some() {
        return refused(&moved.name, "in a course by tables it is free to move");
    }
    let magnet =
        (case.field.sources.iter()).find(|s| matches!(s.gives, MagneticGives::Magnet { .. }));
    if let Some(s) = magnet {
        let why = "a course by tables knows no magnets: let the field itself run";
        return refused(&s.name, why);
    }
    let Laid {
        space,
        coils,
        windings,
        options,
    } = case.laid(watch)?;
    let stopped = watch.stopped;
    let options = SolveOptions {
        stopped: &stopped,
        ..options
    };
    let ([coil], [winding]) = (coils.as_slice(), windings.as_slice()) else {
        let why = "a course by tables is that of one coil: let the field itself run";
        return Err(AnalysisError::Condition(why.into()));
    };
    let stretch = moved.stretch(&space, &options)?;
    let mass = moved.mass(&space)?;
    let mut most = case.course.largest() * coil.current.abs();
    if let (true, Some(r)) = (winding.on_voltage, winding.resistance) {
        most /= r;
    }
    if !(most > 0.0) {
        return refused(&winding.name, "it has neither a current nor a voltage");
    }
    let bends = (case.field.bodies.iter()).any(|b| matches!(b.law, MagneticLaw::Curve(_)));
    let currents = if bends { currents.max(2) } else { 1 };
    let part = |k: usize, of: usize| k as f64 / of as f64;
    // Closer where the iron is not full yet.
    let currents: Vec<f64> = (1..=currents)
        .map(|k| most * part(k, currents).powf(1.5))
        .collect();
    let [low, high] = moved.ends;
    let count = ways.max(3) - 1;
    let ways: Vec<f64> = (0..=count)
        .map(|k| low + (high - low) * part(k, count))
        .collect();
    let mut model = case.model(&space)?;
    model.windings.push(Winding {
        name: winding.name.clone(),
        current: most,
        turns: coil.turns,
        density: coil.flow.density.clone(),
    });
    let mut each = || !stopped();
    let table = pull_table(&model, &stretch, &ways, &currents, &options, &mut each);
    Ok(PullResult {
        table: table.map_err(electro_error)?,
        winding: winding.clone(),
        mass,
        load: moved.load(mass),
        elements: space.mesh.tets.len() * ways.len(),
        notes: space.notes,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_course_is_read_from_the_left() {
        let own = FieldCourse::Table(vec![[0.0, 0.0], [1.0, 2.0], [1.0, -4.0], [3.0, 0.0]]);
        for (t, v) in [(0.0, 0.0), (0.5, 1.0), (1.0, 2.0), (2.0, -2.0), (5.0, 0.0)] {
            assert!((own.at(t) - v).abs() < 1e-12, "{t}: {}", own.at(t));
        }
        assert_eq!((own.largest(), own.breaks().len()), (4.0, 4));
        let sine = FieldCourse::Sine {
            frequency: 50.0,
            ahead: 90.0,
        };
        assert!((sine.at(0.0) - 1.0).abs() < 1e-12 && sine.at(0.005).abs() < 1e-12);
        assert_eq!(sine.longest(), 5e-4);
    }
}
