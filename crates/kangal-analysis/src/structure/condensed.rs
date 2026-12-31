// SPDX-License-Identifier: AGPL-3.0-or-later
//! A part brought down to the places it is joined at and a few motions
//! (docs/design/condensed-parts.md, "From a mesh"): each place is a point that
//! leads its faces or follows them, `kangal-condensed` does the rest.

use super::by_place::{laws, place};
use super::check::{check, refuse};
use super::faces;
use super::joints::{coupling_error, middle};
use super::loads::body_loads;
use super::loose::motions_as_one;
use super::response::densities;
use super::statics::model_of_bodies;
use super::{masses, BodyFace, Load, Structure};
use crate::compute::start;
use crate::{AnalysisError, Meshed, Stage, Watch};
use glam::DVec3;
use kangal_condensed::{
    bending, condense, swings, too_high, BendRequest, Bending, CondenseError, Condensed, Full,
    Motions, Nodes, Part, Request, Way,
};
use kangal_fe::coupling::{Link, LinkKind, Matrices, Model, Point};
use kangal_field::Mesh;
use std::f64::consts::TAU;

/// Faces that others are joined to.
#[derive(Clone, Debug, PartialEq)]
pub struct KeptPlace {
    pub name: String,
    pub faces: Vec<BodyFace>,
    /// Where it is taken hold of; `None`: in the middle of the faces.
    pub at: Option<DVec3>,
    /// The faces keep their shape and go with the place; else they stay soft
    /// and the place goes with their mean motion.
    pub stiff: bool,
}

/// What is asked of a condensed part.
#[derive(Clone, Debug)]
pub struct CondensePlan<'a> {
    pub places: &'a [KeptPlace],
    /// Each keeps its answer at rest.
    pub loads: &'a [Load],
    pub way: Way,
    pub motions: Motions,
    /// How it bends in a mechanism; `None`: it is not asked.
    pub bends: Option<BendRequest>,
    /// So many of its own motions are shown.
    pub shown: usize,
}

/// A motion of the condensed part with all its places free.
#[derive(Clone, Debug)]
pub struct OwnMotion {
    /// Hz.
    pub frequency: f64,
    /// How much of it the frequency is too high, about.
    pub too_high: f64,
    /// Of the nodes, the longest of 1.
    pub shape: Vec<DVec3>,
}

/// In N, mm, t, s and rad.
#[derive(Clone, Debug)]
pub struct CondensedPart {
    /// Its unknowns are the ways and turns of each place, then the motions,
    /// then the loads.
    pub stiffness: Full,
    pub mass: Full,
    /// Hz, of the kept motions; 0 for one as a whole.
    pub kept: Vec<f64>,
    /// Hz, of the first one left out.
    pub left_out: Option<f64>,
    pub places: Vec<DVec3>,
    /// The number of unknowns before.
    pub unknowns: usize,
    /// t.
    pub total: f64,
    pub motions: Vec<OwnMotion>,
    pub bending: Option<Bending>,
    pub notes: Vec<String>,
}

/// More of the part than this kept: it is no use then.
const USEFUL: f64 = 0.1;

/// Brings the one body of `structure` down.
pub fn condense_on(
    structure: &Structure,
    meshed: &Meshed,
    plan: &CondensePlan,
    watch: &mut Watch,
) -> Result<CondensedPart, AnalysisError> {
    check(structure)?;
    let [_] = &structure.bodies[..] else {
        return Err(refuse(
            "a condensed part is one body: join the bodies in the part first".into(),
        ));
    };
    if plan.places.is_empty() {
        return Err(refuse("it keeps no place: add a kept place".into()));
    }
    start(watch, Stage::Solve)?;
    let stopped = watch.stopped;
    let mesh: Mesh = (*meshed.mesh).clone();
    let loads = (plan.loads.iter())
        .map(|l| {
            let own = body_loads(
                structure,
                std::slice::from_ref(&mesh),
                std::slice::from_ref(l),
            )?;
            Ok(own.into_iter().flat_map(|b| b.forces).collect())
        })
        .collect::<Result<Vec<Vec<f64>>, AnalysisError>>()?;
    let mut model = model_of_bodies(structure, vec![mesh])?;
    place(&mut model, &laws(structure, &[meshed])?);
    let places = keep(structure, plan.places, &mut model)?;
    masses::add_to(structure, &mut model)?;
    let matrices = model
        .matrices(&densities(structure)?, &stopped)
        .map_err(|e| coupling_error("the kept places", e))?;
    let part = Part {
        stiffness: matrices.stiffness.clone(),
        mass: matrices.mass.clone(),
        kept: first_rows(&matrices, 6 * places.len()),
    };
    let rigid = as_one(structure, &matrices);
    let inside: Vec<Vec<f64>> = loads.iter().map(|f| matrices.gather(f)).collect();
    let memory = kangal_limits::memory();
    let request = Request {
        way: plan.way,
        motions: plan.motions,
        rigid: &rigid,
        loads: &inside,
        memory,
        stopped: &stopped,
    };
    let condensed = condense(&part, &request).map_err(failed)?;
    let mut notes = said(&condensed, &part);

    let motions = own_motions(&part, &condensed, &matrices, &rigid, plan.shown, &stopped)?;
    let bending = match plan.bends {
        Some(how) => {
            let nodes = Bent {
                model: &model,
                matrices: &matrices,
                stopped: &stopped,
            };
            let at: Vec<[f64; 3]> = places.iter().map(|p| p.to_array()).collect();
            let to = (&rigid[..], &at[..]);
            let own = bending(&part, &nodes, &condensed, to, &how, (memory, &stopped));
            Some(own.map_err(failed)?)
        }
        None => None,
    };
    if let Some(b) = bending.as_ref().filter(|b| b.slowed > 0) {
        notes.push(format!(
            "{} of its {} shapes are too quick for a mechanism: they follow at rest",
            b.slowed,
            b.squares.len()
        ));
    }
    let hertz = |square: f64| square.max(0.0).sqrt() / TAU;
    Ok(CondensedPart {
        kept: condensed.squares.iter().map(|w| hertz(*w)).collect(),
        left_out: condensed.left_out.map(hertz),
        stiffness: condensed.stiffness,
        mass: condensed.mass,
        places,
        unknowns: part.size(),
        total: matrices.total,
        motions,
        bending,
        notes,
    })
}

/// Puts the places into the element layer as its first points.
fn keep(
    structure: &Structure,
    places: &[KeptPlace],
    model: &mut Model,
) -> Result<Vec<DVec3>, AnalysisError> {
    let mut out = Vec::with_capacity(places.len());
    for (i, p) in places.iter().enumerate() {
        if p.faces.is_empty() || p.faces.iter().any(|f| f.body != 0) {
            return Err(refuse(format!("{} has no face of the part", p.name)));
        }
        let own: Vec<usize> = p.faces.iter().map(|f| f.face).collect();
        let mut meshes = [std::mem::take(&mut model.bodies[0].mesh)];
        let group = faces::group(
            &structure.bodies,
            &mut meshes,
            0,
            own.clone(),
            format!("kept:{i}"),
        );
        let [mesh] = meshes;
        model.bodies[0].mesh = mesh;
        let at = match p.at {
            Some(at) => at,
            None => middle(&model.bodies[0].mesh, &own)?,
        };
        let point = model.point(Point::new(p.name.clone(), at.to_array()));
        model.links.push(Link {
            name: p.name.clone(),
            point,
            face: group?.at,
            kind: match p.stiff {
                true => LinkKind::Rigid,
                false => LinkKind::Spreading,
            },
            zone: None,
        });
        out.push(at);
    }
    Ok(out)
}

/// The rows of the kept places: other points stand behind them.
fn first_rows(of: &Matrices, count: usize) -> kangal_linsolve::Csr {
    let mut out = of.points.clone();
    out.nrows = count;
    out.indptr.truncate(count + 1);
    let last = out.indptr[count];
    out.indices.truncate(last);
    out.vals.truncate(last);
    out
}

/// The motions as a whole that the restraints leave.
fn as_one(structure: &Structure, of: &Matrices) -> Vec<Vec<f64>> {
    let (frame, free) = motions_as_one(structure);
    let about = DVec3::from(of.about);
    let mixed = |m: &super::loose::Rigid| {
        let turn = m.turn / frame.radius;
        let shift = m.shift + turn.cross(about - frame.centre);
        let by = [shift.to_array(), turn.to_array()].concat();
        let mut out = vec![0.0; of.stiffness.nrows];
        for (r, by) in of.rigid.iter().zip(by) {
            out.iter_mut().zip(r).for_each(|(o, r)| *o += by * r);
        }
        out
    };
    free.iter().map(mixed).collect()
}

/// What to say about what was kept.
fn said(condensed: &Condensed, part: &Part) -> Vec<String> {
    let mut out = Vec::new();
    if condensed.size() as f64 > USEFUL * part.size() as f64 {
        out.push(format!(
            "it keeps {} of {} unknowns: the whole part would be as quick",
            condensed.size(),
            part.size()
        ));
    }
    out
}

fn own_motions(
    part: &Part,
    condensed: &Condensed,
    of: &Matrices,
    rigid: &[Vec<f64>],
    shown: usize,
    stopped: &dyn Fn() -> bool,
) -> Result<Vec<OwnMotion>, AnalysisError> {
    let (squares, vectors) = swings(&condensed.stiffness, &condensed.mass).map_err(failed)?;
    let all = squares.into_iter().zip(vectors);
    let own: Vec<(f64, Vec<f64>)> = all.skip(rigid.len()).take(shown).collect();
    let memory = kangal_limits::memory();
    let errors = too_high(part, condensed, rigid, &own, memory, stopped).map_err(failed)?;
    let of = |((square, q), error): ((f64, Vec<f64>), f64)| {
        let ways = of.ways(&condensed.whole(&q));
        let mut shape: Vec<DVec3> = ways.chunks_exact(3).map(DVec3::from_slice).collect();
        let longest = kangal_field::largest(shape.iter().map(|d| d.length()));
        shape.iter_mut().for_each(|d| *d /= longest);
        OwnMotion {
            frequency: square.max(0.0).sqrt() / TAU,
            // Of the frequency half of that of its square.
            too_high: 0.5 * error.max(0.0),
            shape,
        }
    };
    let out: Vec<OwnMotion> = own.into_iter().zip(errors).map(of).collect();
    let good = |m: &OwnMotion| m.frequency.is_finite() && m.shape.iter().all(|d| d.is_finite());
    match out.iter().all(good) {
        true => Ok(out),
        false => Err(AnalysisError::Solve("the result is not finite".into())),
    }
}

/// The nodes of the part, for how it bends.
struct Bent<'a> {
    model: &'a Model,
    matrices: &'a Matrices,
    stopped: &'a dyn Fn() -> bool,
}

impl Nodes for Bent<'_> {
    fn places(&self) -> &[[f64; 3]] {
        &self.matrices.nodes
    }

    fn ways(&self, q: &[f64]) -> Vec<f64> {
        self.matrices.ways(q)
    }

    fn gather(&self, forces: &[f64]) -> Vec<f64> {
        self.matrices.gather(forces)
    }

    fn weigh(&self, ways: &[f64]) -> Vec<f64> {
        self.matrices.weigh(ways)
    }

    fn pulled(&self, rest: &[f64], shapes: &[Vec<f64>]) -> Result<Full, CondenseError> {
        let ways: Vec<Vec<f64>> = shapes.iter().map(|q| self.ways(q)).collect();
        let values = self
            .model
            .pulled(self.matrices, rest, &ways, self.stopped)
            .map_err(|e| match coupling_error("the part", e) {
                AnalysisError::Stopped => CondenseError::Stopped,
                e => CondenseError::Solve(e.to_string()),
            })?;
        Ok(Full {
            size: shapes.len(),
            values,
        })
    }
}

fn failed(e: CondenseError) -> AnalysisError {
    match e {
        CondenseError::Stopped => AnalysisError::Stopped,
        CondenseError::Solve(why) => AnalysisError::Solve(why),
        CondenseError::TooLarge(_) => {
            AnalysisError::TooLarge("condensing needs too much memory; use larger elements".into())
        }
        CondenseError::Tied => refuse(
            "two kept places share faces or edges, or a restraint holds one: they cannot move \
             by themselves"
                .into(),
        ),
        e => refuse(e.to_string()),
    }
}
