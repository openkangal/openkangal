// SPDX-License-Identifier: AGPL-3.0-or-later
//! Meshes made finer where a solution is wrong, and coarser where nothing
//! happens, for every kind of study (docs/design/analysis-options.md,
//! "Refinement"). It knows no physics: a study says how wrong each element is
//! and which values have to stand still.

use crate::compute::remesh;
use crate::refine::{in_tets, limits_of, points_of, Refine};
use crate::{AnalysisError, MeshSpec, Meshed, Watch};
pub use kangal_fe::error::ErrorEstimate;
use kangal_fe::error::{plan_parts, PartToSize, SizeLimits};
use kangal_geom::brep::Solid;

/// An error (percent) below this is rounding: no mesh does better.
const EXACT: f64 = 1e-6;

/// A body as it is meshed.
#[derive(Clone, Copy, Debug)]
pub struct ToMesh<'a> {
    pub solid: &'a Solid,
    pub spec: &'a MeshSpec,
}

/// A value that has to stand still from mesh to mesh.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Followed {
    pub value: f64,
    /// Of one that swings the part a quarter ahead.
    pub aside: f64,
    /// What a change of it is measured against, above 0.
    pub against: f64,
}

impl Followed {
    /// Measured against its own size.
    pub fn itself(value: f64) -> Followed {
        Followed {
            value,
            aside: 0.0,
            against: value.abs(),
        }
    }

    /// Its change in percent since it was `before`.
    fn change(&self, before: &Followed) -> f64 {
        let off = (self.value - before.value).hypot(self.aside - before.aside);
        match (off > 0.0, self.against > 0.0) {
            (false, _) => 0.0,
            (true, true) => 100.0 * off / self.against,
            (true, false) => f64::INFINITY,
        }
    }
}

/// What a study says of its solution on one mesh.
#[derive(Clone, Debug, Default)]
pub struct Judged {
    /// The estimated error of each body; `None`: it could not be told.
    pub errors: Option<Vec<ErrorEstimate>>,
    /// The first one is told to the user.
    pub followed: Vec<Followed>,
}

impl Judged {
    /// The estimated error of all bodies together, percent of the energy
    /// norm.
    pub fn percent(&self) -> Option<f64> {
        let errors = self.errors.as_ref()?;
        let square =
            |of: fn(&ErrorEstimate) -> f64| errors.iter().map(|e| of(e).powi(2)).sum::<f64>();
        let (error, norm): (f64, f64) = (square(|e| e.error), square(|e| e.norm));
        Some(match error + norm > 0.0 {
            true => 100.0 * (error / (error + norm)).sqrt(),
            false => 0.0,
        })
    }

    /// The largest change of the followed values in percent; `None` when
    /// other values were followed before.
    fn change(&self, before: &Judged) -> Option<f64> {
        if self.followed.len() != before.followed.len() {
            return None;
        }
        let pairs = self.followed.iter().zip(&before.followed);
        let changes = pairs.map(|(now, then)| now.change(then));
        Some(changes.fold(0.0, kangal_field::larger))
    }
}

/// What one mesh gave.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Round {
    pub nodes: usize,
    pub elements: usize,
    /// Percent of the energy norm.
    pub error: Option<f64>,
    /// The first of the followed values.
    pub value: Option<f64>,
    /// How far the followed value that moved most moved since the mesh
    /// before, percent.
    pub change: Option<f64>,
}

impl Round {
    fn of([nodes, elements]: [usize; 2], judged: &Judged, before: Option<&Judged>) -> Round {
        Round {
            nodes,
            elements,
            error: judged.percent(),
            value: judged.followed.first().map(|f| f.value),
            change: before.and_then(|b| judged.change(b)),
        }
    }
}

/// Why no further mesh was made.
#[derive(Clone, Debug, PartialEq)]
pub enum Ending {
    /// The error is small enough, and what was to stand still does.
    Reached,
    /// The meshes are used up.
    Rounds,
    /// The next mesh would have had so many nodes, more than wanted.
    TooMany(usize),
    /// The error could not be estimated.
    NotEstimated,
    /// The last mesh was hardly better than the one before.
    Stuck,
    /// There is no finer mesh.
    NoFiner,
    /// The next mesh could not be made or computed: what was found before
    /// holds.
    Failed(AnalysisError),
}

/// What a refinement ended with.
#[derive(Clone, Debug)]
pub struct Finer<R> {
    /// Of the last mesh.
    pub result: R,
    pub rounds: Vec<Round>,
    /// The last meshes of the bodies; empty when the first were good enough.
    pub meshes: Vec<Meshed>,
    pub ending: Ending,
}

/// A kind of study with a kind of mesh, as the loop goes over it.
pub(crate) trait Refined {
    type Mesh;
    type Result;

    /// Nodes and elements.
    fn size(&self, mesh: &Self::Mesh) -> [usize; 2];

    fn run(
        &mut self,
        mesh: &Self::Mesh,
        watch: &mut Watch,
    ) -> Result<(Self::Result, Judged), AnalysisError>;

    /// What the next mesh is made for, or why there is none.
    fn go_on(&self, rounds: &[Round]) -> Result<f64, Ending>;

    /// The next mesh; `None`: no sizes lead there.
    fn better(
        &mut self,
        mesh: &Self::Mesh,
        found: (&Self::Result, &Judged),
        aim: f64,
        watch: &mut Watch,
    ) -> Result<Option<Self::Mesh>, AnalysisError>;
}

/// What the loop ended with.
pub(crate) struct Ended<S: Refined> {
    pub result: S::Result,
    pub rounds: Vec<Round>,
    /// The last one.
    pub mesh: S::Mesh,
    pub ending: Ending,
}

/// Runs `study` on `mesh`, then on better ones as long as it goes on. A mesh
/// with more than `most_nodes`, or one that fails, ends it with what there is.
pub(crate) fn refined<S: Refined>(
    study: &mut S,
    mut mesh: S::Mesh,
    most_nodes: Option<usize>,
    watch: &mut Watch,
) -> Result<Ended<S>, AnalysisError> {
    let (mut result, mut judged) = study.run(&mesh, watch)?;
    let mut rounds = vec![Round::of(study.size(&mesh), &judged, None)];
    let ending = loop {
        let aim = match study.go_on(&rounds) {
            Ok(aim) => aim,
            Err(ending) => break ending,
        };
        let next = match study.better(&mesh, (&result, &judged), aim, watch) {
            Ok(Some(next)) => next,
            Ok(None) => break Ending::NoFiner,
            Err(AnalysisError::Stopped) => return Err(AnalysisError::Stopped),
            Err(why) => break Ending::Failed(why),
        };
        let size = study.size(&next);
        if most_nodes.is_some_and(|most| size[0] > most) {
            break Ending::TooMany(size[0]);
        }
        match study.run(&next, watch) {
            Ok((own, now)) => {
                rounds.push(Round::of(size, &now, Some(&judged)));
                (result, judged) = (own, now);
            }
            Err(AnalysisError::Stopped) => return Err(AnalysisError::Stopped),
            Err(why) => break Ending::Failed(why),
        }
        mesh = next;
    };
    Ok(Ended {
        result,
        rounds,
        mesh,
        ending,
    })
}

type RunOn<'r, R> = dyn FnMut(&[&Meshed], &mut Watch) -> Result<(R, Judged), AnalysisError> + 'r;

/// Bodies with a mesh each.
struct OfBodies<'a, 'r, R> {
    bodies: &'a [ToMesh<'a>],
    refine: Refine,
    run: &'a mut RunOn<'r, R>,
}

impl<R> Refined for OfBodies<'_, '_, R> {
    type Mesh = Vec<Meshed>;
    type Result = R;

    fn size(&self, mesh: &Vec<Meshed>) -> [usize; 2] {
        let sum = |of: fn(&Meshed) -> usize| mesh.iter().map(of).sum();
        [sum(Meshed::nodes), sum(Meshed::elements)]
    }

    fn run(&mut self, mesh: &Vec<Meshed>, watch: &mut Watch) -> Result<(R, Judged), AnalysisError> {
        let on: Vec<&Meshed> = mesh.iter().collect();
        (self.run)(&on, watch)
    }

    fn go_on(&self, rounds: &[Round]) -> Result<f64, Ending> {
        go_on(&self.refine, rounds)
    }

    fn better(
        &mut self,
        mesh: &Vec<Meshed>,
        (_, judged): (&R, &Judged),
        aim: f64,
        watch: &mut Watch,
    ) -> Result<Option<Vec<Meshed>>, AnalysisError> {
        let on: Vec<&Meshed> = mesh.iter().collect();
        better(self.bodies, &on, judged, BELOW * aim, &self.refine, watch)
    }
}

/// Lets `run` compute a study on the meshes `first` of `bodies`, then on
/// better ones until `refine` is satisfied. A mesh that is too large or fails
/// ends it with what there is.
pub fn compute_finer<R>(
    bodies: &[ToMesh],
    first: &[&Meshed],
    refine: Refine,
    watch: &mut Watch,
    run: &mut dyn FnMut(&[&Meshed], &mut Watch) -> Result<(R, Judged), AnalysisError>,
) -> Result<Finer<R>, AnalysisError> {
    refine.check()?;
    let first: Vec<Meshed> = first.iter().map(|m| (*m).clone()).collect();
    let mut study = OfBodies {
        bodies,
        refine,
        run,
    };
    let found = refined(&mut study, first, refine.most_nodes, watch)?;
    let own = found.rounds.len() > 1;
    Ok(Finer {
        result: found.result,
        rounds: found.rounds,
        meshes: if own { found.mesh } else { Vec::new() },
        ending: found.ending,
    })
}

/// A mesh is planned for this part of the error it is to have, so that one a
/// little worse than planned need not be made again.
const BELOW: f64 = 0.95;
/// A mesh that leaves more than this part of the error leads nowhere.
const HARDLY: f64 = 0.9;

/// The error (percent) the next mesh is made for, or why there is none.
fn go_on(refine: &Refine, rounds: &[Round]) -> Result<f64, Ending> {
    let last = rounds.last().ok_or(Ending::NotEstimated)?;
    let error = last.error.ok_or(Ending::NotEstimated)?;
    let small = error <= refine.target;
    let stands = (refine.settles).is_none_or(|most| last.change.is_some_and(|c| c <= most));
    if error <= EXACT || (small && stands) {
        return Err(Ending::Reached);
    }
    if rounds.len() >= refine.passes {
        return Err(Ending::Rounds);
    }
    // From the third mesh on: the first two may both be too coarse to tell.
    let before = rounds.iter().rev().nth(1).and_then(|r| r.error);
    let hardly = before.is_some_and(|b| error > HARDLY * b);
    if !small && rounds.len() > 2 && hardly {
        return Err(Ending::Stuck);
    }
    // Small already, but a value still moves: half as much error shows it.
    Ok(if small { 0.5 * error } else { refine.target })
}

/// The meshes for the error `aim`; `None`: no sizes lead there.
fn better(
    bodies: &[ToMesh],
    on: &[&Meshed],
    judged: &Judged,
    aim: f64,
    refine: &Refine,
    watch: &mut Watch,
) -> Result<Option<Vec<Meshed>>, AnalysisError> {
    let errors = judged.errors.as_deref().unwrap_or_default();
    if errors.len() != bodies.len() || on.len() != bodies.len() {
        return Ok(None);
    }
    let specs: Vec<MeshSpec> = (bodies.iter().zip(on))
        .map(|(b, m)| wider(b.spec, refine.coarser, span(&m.mesh.nodes)))
        .collect();
    let limits: Vec<SizeLimits> = specs.iter().map(limits_of).collect();
    // The other shapes follow the divisions the person gave: they stay.
    let tets: Vec<bool> = on.iter().map(|m| in_tets(&m.mesh)).collect();
    let parts: Vec<PartToSize> = (on.iter().zip(errors).zip(&limits).zip(&tets))
        .filter(|(_, tets)| **tets)
        .map(|(part, _)| part)
        .map(|((m, estimate), limits)| PartToSize {
            mesh: &m.mesh,
            estimate,
            limits,
        })
        .collect();
    if parts.is_empty() {
        return Ok(None);
    }
    let Ok(plans) = plan_parts(&parts, aim) else {
        return Ok(None);
    };
    let mut plans = plans.iter();
    let mut out = Vec::with_capacity(on.len());
    for (((body, spec), before), tets) in bodies.iter().zip(&specs).zip(on).zip(&tets) {
        out.push(match tets.then(|| plans.next()).flatten() {
            Some(plan) => remesh(body.solid, spec, points_of(plan), watch)?,
            None => (*before).clone(),
        });
    }
    Ok(Some(out))
}

/// So many of the largest elements go into a body from corner to corner.
const LEAST_ACROSS: f64 = 5.0;

/// The diagonal of the box around `nodes`.
fn span(nodes: &[[f64; 3]]) -> f64 {
    let along = |axis: usize| {
        let all = nodes.iter().map(|n| n[axis]);
        let [low, high] = all.fold([f64::MAX, f64::MIN], |b, v| [b[0].min(v), b[1].max(v)]);
        (high - low).max(0.0)
    };
    (0..3).map(|axis| along(axis).powi(2)).sum::<f64>().sqrt()
}

/// `spec` whose elements may become `times` as large where nothing happens,
/// but not larger than suits a body of this `span`. What it asks for in small
/// places stays.
fn wider(spec: &MeshSpec, times: Option<f64>, span: f64) -> MeshSpec {
    let mut out = spec.clone();
    if let Some(times) = times.filter(|t| *t > 1.0) {
        let least = spec.detail.min_size.unwrap_or(spec.size / 32.0);
        out.detail.min_size = Some(least);
        out.size = (spec.size * times).min(spec.size.max(span / LEAST_ACROSS));
    }
    out
}

/// Several solutions on the same meshes as one, for the sizes that suit them
/// all; each has one estimate per body. `alike`: each counts by the part of
/// its own energy that is wrong, as ways to vibrate do, whose size says
/// nothing; else by the energy itself, as moments of one course do.
pub fn together(cases: Vec<Vec<ErrorEstimate>>, alike: bool) -> Option<Vec<ErrorEstimate>> {
    let weight = |of: &[ErrorEstimate]| {
        let whole: f64 = of.iter().map(|e| e.error.powi(2) + e.norm.powi(2)).sum();
        match (alike, whole > 0.0) {
            (false, _) => 1.0,
            (true, true) => whole.recip(),
            (true, false) => 0.0,
        }
    };
    let mut cases = cases.into_iter();
    let mut out = cases.next()?;
    let own = weight(&out);
    for e in &mut out {
        // Squares until all are added.
        e.element_error.iter_mut().for_each(|v| *v *= *v * own);
        e.error *= e.error * own;
        e.norm *= e.norm * own;
    }
    for more in cases {
        if more.len() != out.len() {
            return None;
        }
        let own = weight(&more);
        for (sum, e) in out.iter_mut().zip(&more) {
            if e.element_error.len() != sum.element_error.len() {
                return None;
            }
            let squares = sum.element_error.iter_mut().zip(&e.element_error);
            squares.for_each(|(s, v)| *s += own * v * v);
            sum.error += own * e.error * e.error;
            sum.norm += own * e.norm * e.norm;
        }
    }
    for e in &mut out {
        e.element_error.iter_mut().for_each(|v| *v = v.sqrt());
        e.error = e.error.sqrt();
        e.norm = e.norm.sqrt();
    }
    Some(out)
}

/// At most `most` of the numbers below `count`, spread evenly, with the first
/// and the last one.
pub fn spread(count: usize, most: usize) -> Vec<usize> {
    if count <= most.max(1) {
        return (0..count).collect();
    }
    if most < 2 {
        return vec![count - 1];
    }
    (0..most).map(|i| i * (count - 1) / (most - 1)).collect()
}

#[cfg(test)]
#[path = "finer_tests.rs"]
mod tests;
