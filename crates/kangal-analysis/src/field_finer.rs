// SPDX-License-Identifier: AGPL-3.0-or-later
//! Fields around bodies on meshes made finer until what is asked of them
//! stands still (docs/design/electro.md, "A mesh that refines itself"). The
//! loop is that of `finer.rs`; a field differs in two ways. Its mesh is one of
//! the bodies and the room together. And how far an element is from its
//! equation says where the field is wrong, not how much: so it ends when the
//! numbers hardly change any more, twice running, for one small change can be
//! luck.

use crate::finer::{refined, Ending, Followed, Judged, Refined, Round};
use crate::refine::{limits_of, points_of, Refine};
use crate::{AnalysisError, MeshSpec, Watch};
use kangal_fe::error::{plan_parts, ErrorEstimate, PartToSize, SizeLimits};
use kangal_field::vec3::{norm, sub, V3};
use kangal_field::{ElementBlock, ElementType, Mesh, TET_EDGES};
use kangal_volmesh::SizePoint;

/// The change (percent) that ends it where none is typed.
const SETTLED: f64 = 1.0;
/// So often running the change has to be small.
const STILL: usize = 2;
/// An element becomes at most so much smaller and larger from mesh to mesh.
const STEP: [f64; 2] = [0.4, 1.5];

/// The tetrahedra of a mesh of bodies and room.
pub(crate) struct Elements<'m> {
    pub nodes: &'m [V3],
    pub tets: &'m [[u32; 4]],
    /// 0 the room, then the bodies.
    pub region: &'m [u32],
}

/// A mesh of bodies and the room around them.
pub(crate) trait InRoom {
    fn elements(&self) -> Elements<'_>;
}

/// What a field gave on one mesh.
pub(crate) struct OnMesh<R> {
    pub result: R,
    /// Of each element how far it is from its equation, squared; `None`: that
    /// cannot be told.
    pub mistakes: Option<Vec<f64>>,
    /// The first one is told to the user.
    pub followed: Vec<Followed>,
}

/// What the meshes gave.
#[derive(Clone, Debug)]
pub struct FieldRounds {
    pub rounds: Vec<Round>,
    pub ending: Ending,
    /// How much the numbers will about still change, percent, when they go on
    /// as from the last mesh but one to the last. An estimate, no bound.
    /// `None`: it cannot be told.
    pub missing: Option<f64>,
}

type Make<'a, M, R> =
    dyn Fn(Option<&R>, Vec<SizePoint>, &mut Watch) -> Result<M, AnalysisError> + 'a;
type RunOn<'a, M, R> = dyn FnMut(&M, &mut Watch) -> Result<OnMesh<R>, AnalysisError> + 'a;

/// A field study as the loop sees it.
pub(crate) struct FieldStudy<'a, M, R> {
    /// The field changes linearly in an element, not evenly.
    pub second_order: bool,
    /// How large elements may be in each region, after what was found last.
    pub limits: &'a dyn Fn(&R) -> Vec<SizeLimits>,
    /// A mesh with smaller elements at these places, after what was found
    /// last; without either the first one.
    pub make: &'a Make<'a, M, R>,
    pub run: &'a mut RunOn<'a, M, R>,
}

/// What the loop ended with.
pub(crate) struct Settled<M, R> {
    pub result: R,
    pub mesh: M,
    pub rounds: FieldRounds,
}

struct Loop<'s, 'a, M, R> {
    study: &'s mut FieldStudy<'a, M, R>,
    refine: Refine,
    /// The last mistakes are not known.
    blind: bool,
    /// The elements the last plan asked for; 0 before the first one.
    planned: f64,
    /// See [`over`].
    over: f64,
}

/// How large the elements of a body or a room may be, from what its mesh asks
/// for.
pub(crate) fn limits(spec: &MeshSpec) -> SizeLimits {
    SizeLimits {
        step: STEP,
        ..limits_of(spec)
    }
}

/// The same in a room whose largest element is `largest`, and in which none
/// is smaller than in the bodies.
pub(crate) fn limits_of_room(largest: f64, growth: f64, bodies: &[SizeLimits]) -> SizeLimits {
    let least = bodies.iter().map(|b| b.min_size).fold(largest, f64::min);
    let mut out = SizeLimits::new(least, largest);
    (out.growth, out.step) = (1.0 + growth, STEP);
    out
}

/// What remains of the sum of the mistakes is to be this part of what it was,
/// as a length: a quarter of the squares, or an eighth with a field that
/// changes linearly. The elements become about three times as many.
fn part(second_order: bool) -> f64 {
    match second_order {
        true => 0.125f64.sqrt(),
        false => 0.5,
    }
}

/// No more elements than so many times those planned are made up for: beyond
/// that it is no matter of how the mesher takes a size.
const MOST_OVER: f64 = 20.0;

/// How many times the elements a plan asked for the mesher makes, as the last
/// mesh showed: it takes a size as the longest an edge may be, and the plan as
/// the mean one. `known`: what the plan was made up for already. Without this
/// each mesh had five to ten times the elements of the one before, and the
/// study ended by their number before its values stood still.
fn over(known: f64, planned: f64, made: usize) -> f64 {
    match planned > 0.0 {
        true => (known * made as f64 / planned).clamp(1.0, MOST_OVER),
        false => known,
    }
}

/// The sizes that bring `mistakes` down to `part`, and how many elements that
/// takes.
fn sizes(
    on: &Elements,
    mistakes: &[f64],
    limits: &[SizeLimits],
    order: usize,
    part: f64,
) -> Option<(Vec<SizePoint>, f64)> {
    let mut parts: Vec<(usize, Mesh, ErrorEstimate)> = Vec::new();
    for (r, _) in limits.iter().enumerate() {
        let own: Vec<usize> = (0..on.tets.len())
            .filter(|t| on.region[*t] as usize == r)
            .collect();
        if own.is_empty() {
            continue;
        }
        let place = |v: u32| on.nodes[v as usize];
        let size = |t: &usize| {
            let v = on.tets[*t];
            let edges = TET_EDGES.iter();
            let all = edges.map(|(a, b)| norm(sub(place(v[*a]), place(v[*b]))));
            all.sum::<f64>() / 6.0
        };
        let whole: f64 = own.iter().map(|t| mistakes[*t]).sum();
        let mesh = Mesh {
            nodes: on.nodes.to_vec(),
            blocks: vec![ElementBlock {
                ty: ElementType::Tet4,
                conn: own.iter().flat_map(|t| on.tets[*t]).collect(),
            }],
            ..Mesh::default()
        };
        let estimate = ErrorEstimate {
            element_error: own.iter().map(|t| mistakes[*t].sqrt()).collect(),
            element_size: own.iter().map(size).collect(),
            error: whole.sqrt(),
            // Measured against itself: how large the field is does not count.
            norm: 0.0,
            order,
            recovered: None,
        };
        parts.push((r, mesh, estimate));
    }
    let all: Vec<PartToSize> = (parts.iter())
        .map(|(r, mesh, estimate)| PartToSize {
            mesh,
            estimate,
            limits: &limits[*r],
        })
        .collect();
    let plans = plan_parts(&all, 100.0 * part).ok()?;
    let points: Vec<SizePoint> = plans.iter().flat_map(points_of).collect();
    let count = plans.iter().map(|p| p.expected_elements).sum();
    (!points.is_empty()).then_some((points, count))
}

/// The aim is the same in every round; why there is none, when there is none.
fn go_on(refine: &Refine, rounds: &[Round], blind: bool, aim: f64) -> Result<f64, Ending> {
    let most = refine.settles.unwrap_or(SETTLED);
    let still = (rounds.iter().rev())
        .take_while(|r| r.change.is_some_and(|c| c <= most))
        .count();
    if still >= STILL {
        return Err(Ending::Reached);
    }
    if rounds.len() >= refine.passes {
        return Err(Ending::Rounds);
    }
    match blind {
        true => Err(Ending::NotEstimated),
        false => Ok(aim),
    }
}

/// What the numbers, all of which are made of energies of the field, still
/// lack when their error falls with the power
/// `2 order / 3` of the number of elements, as an energy does on a mesh that
/// suits it.
fn missing(rounds: &[Round], order: usize) -> Option<f64> {
    let [.., before, last] = rounds else {
        return None;
    };
    let grown = last.elements as f64 / before.elements.max(1) as f64;
    let less = grown.powf(2.0 * order as f64 / 3.0) - 1.0;
    // Meshes that are nearly as large as each other tell nothing.
    (less > 0.2).then_some(last.change? / less)
}

impl<M: InRoom, R> Refined for Loop<'_, '_, M, R> {
    type Mesh = M;
    type Result = (R, Option<Vec<f64>>);

    fn size(&self, mesh: &M) -> [usize; 2] {
        let own = mesh.elements();
        let mut used = vec![false; own.nodes.len()];
        own.tets
            .iter()
            .flatten()
            .for_each(|v| used[*v as usize] = true);
        [used.iter().filter(|u| **u).count(), own.tets.len()]
    }

    fn run(
        &mut self,
        mesh: &M,
        watch: &mut Watch,
    ) -> Result<(Self::Result, Judged), AnalysisError> {
        let found = (self.study.run)(mesh, watch)?;
        self.blind = found.mistakes.is_none();
        let judged = Judged {
            errors: None,
            followed: found.followed,
        };
        Ok(((found.result, found.mistakes), judged))
    }

    fn go_on(&self, rounds: &[Round]) -> Result<f64, Ending> {
        let aim = part(self.study.second_order);
        go_on(&self.refine, rounds, self.blind, aim)
    }

    fn better(
        &mut self,
        mesh: &M,
        ((result, mistakes), _): (&Self::Result, &Judged),
        aim: f64,
        watch: &mut Watch,
    ) -> Result<Option<M>, AnalysisError> {
        let Some(mistakes) = mistakes else {
            return Ok(None);
        };
        let limits = (self.study.limits)(result);
        let on = mesh.elements();
        let order = if self.study.second_order { 2 } else { 1 };
        self.over = over(self.over, self.planned, on.tets.len());
        let Some((mut points, planned)) = sizes(&on, mistakes, &limits, order, aim) else {
            return Ok(None);
        };
        self.planned = planned;
        let larger = self.over.cbrt();
        points.iter_mut().for_each(|p| p.size *= larger);
        (self.study.make)(Some(result), points, watch).map(Some)
    }
}

/// `study` on its first mesh and, when `refine` is given, on finer ones until
/// its numbers stand still.
pub(crate) fn settle<M: InRoom, R>(
    study: &mut FieldStudy<M, R>,
    refine: Refine,
    watch: &mut Watch,
) -> Result<Settled<M, R>, AnalysisError> {
    refine.check()?;
    let first = (study.make)(None, Vec::new(), watch)?;
    let order = if study.second_order { 2 } else { 1 };
    let mut own = Loop {
        study,
        refine,
        blind: false,
        planned: 0.0,
        over: 1.0,
    };
    let found = refined(&mut own, first, refine.most_nodes, watch)?;
    let missing = missing(&found.rounds, order);
    Ok(Settled {
        result: found.result.0,
        mesh: found.mesh,
        rounds: FieldRounds {
            missing,
            rounds: found.rounds,
            ending: found.ending,
        },
    })
}

/// The entries of a matrix each against the largest of them, the upper half
/// of a symmetric one.
pub(crate) fn of_matrix(rows: &[Vec<[f64; 2]>]) -> Vec<Followed> {
    let all = rows.iter().flatten().map(|v| v[0].hypot(v[1]));
    let largest = all.fold(0.0, kangal_field::larger);
    let upper = rows
        .iter()
        .enumerate()
        .flat_map(|(i, row)| &row[i.min(row.len())..]);
    let one = |v: &[f64; 2]| Followed {
        value: v[0],
        aside: v[1],
        against: largest,
    };
    upper.map(one).collect()
}

/// The scattering parameters of modes waves go through, against a whole wave.
pub(crate) fn of_scattering(of: &kangal_waves::Scattering) -> Vec<Followed> {
    let there: Vec<usize> = (0..of.s.size).filter(|m| of.there[*m]).collect();
    let pairs =
        (there.iter().enumerate()).flat_map(|(i, a)| there[i..].iter().map(move |b| (*a, *b)));
    let one = |(a, b)| {
        let s = of.s.at(a, b);
        Followed {
            value: s.re,
            aside: s.im,
            against: 1.0,
        }
    };
    pairs.map(one).collect()
}

/// Forces (N) against the largest, but not against less than a field with
/// this energy (J) can pull at a body of this `span` (mm): what symmetry
/// leaves of a force is rounding.
pub(crate) fn of_forces(
    forces: impl Iterator<Item = glam::DVec3>,
    energy: f64,
    span: f64,
) -> Vec<Followed> {
    let all: Vec<glam::DVec3> = forces.collect();
    let least = match span > 0.0 {
        true => 1000.0 * energy.abs() / span,
        false => 0.0,
    };
    let largest = all.iter().map(|f| f.length()).fold(least, f64::max);
    let parts = all.iter().flat_map(|f| f.to_array());
    let one = |value: f64| Followed {
        value,
        aside: 0.0,
        against: largest,
    };
    parts.map(one).collect()
}

#[cfg(test)]
#[path = "field_finer_tests.rs"]
mod tests;
