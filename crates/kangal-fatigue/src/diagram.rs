// SPDX-License-Identifier: AGPL-3.0-or-later
//! Data for diagrams: the line of a life in the Haigh diagram, the cycles of
//! a node, life over the load.

use crate::case::{FatigueCase, Ready};
use crate::error::{positive, FatigueError};
use crate::events::meet;
use crate::judge::Judge;
use crate::rainflow::{repeating, Cycle};
use crate::safety::largest_factor;
use crate::strength::Strength;

/// A point of the Haigh diagram, MPa.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HaighPoint {
    pub mean: f64,
    pub amplitude: f64,
}

/// Life and safety with the loads taken `factor` times.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sensitivity {
    pub factor: f64,
    pub life: f64,
    pub safety: f64,
}

/// The amplitudes that just reach `life` cycles at each of `means`. With an
/// endurance limit a life past its last point gives the line of the limit;
/// where the mean alone breaks the part the amplitude is 0.
pub fn haigh_line(
    strength: &Strength,
    life: f64,
    means: &[f64],
) -> Result<Vec<HaighPoint>, FatigueError> {
    positive(life, "the life of the line")?;
    if means.iter().any(|m| !m.is_finite()) {
        return Err(FatigueError::BadInput("a mean stress of the diagram"));
    }
    let judge = Judge::new(strength, None)?;
    let allowed = strength.damage_limit() / life;
    let point = |&mean: &f64| HaighPoint {
        mean,
        amplitude: largest_factor(allowed, |a| 1.0 / judge.cycles(a, mean)),
    };
    Ok(means.iter().map(point).collect())
}

/// The cycles of one repeat at `node`, for the rainflow matrix and as points
/// of the Haigh diagram. A searched plane has no single history: refused.
pub fn node_cycles(case: &FatigueCase, node: usize) -> Result<Vec<Cycle>, FatigueError> {
    let ready = Ready::new(case)?;
    check_node(case, node)?;
    let values = ready.values(node).ok_or(FatigueError::Together(
        "the cycles are listed for a fixed stress, not for a searched plane",
    ))?;
    let times = case.loading.groups(case.fields.len())?;
    if case.loading.meets() {
        let times: Vec<f64> = times.iter().map(|g| g.times).collect();
        return Ok(meet(&values, &times).iter().map(|m| m.cycle).collect());
    }
    Ok((values.iter().zip(times))
        .flat_map(|(group, g)| {
            repeating(group).into_iter().map(move |c| Cycle {
                count: c.count * g.times,
                ..c
            })
        })
        .collect())
}

/// The two events whose meeting does the most at a node.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WorstMeeting {
    /// That of the top and that of the bottom, by their places.
    pub events: [usize; 2],
    pub cycle: Cycle,
    /// The share of the damage these cycles do, 0 to 1.
    pub share: f64,
}

/// The meeting of events that does the most at `node`; `None`: none does any
/// damage, or the loading has no events that meet.
pub fn worst_meeting(
    case: &FatigueCase,
    node: usize,
) -> Result<Option<WorstMeeting>, FatigueError> {
    check_node(case, node)?;
    if !case.loading.meets() {
        return Ok(None);
    }
    let (all, damage) = Ready::new(case)?.met(node);
    let sum: f64 = damage.iter().sum();
    let most = (all.iter().zip(&damage)).max_by(|a, b| a.1.total_cmp(b.1));
    Ok(most
        .filter(|m| *m.1 > 0.0 && sum.is_finite())
        .map(|(m, d)| WorstMeeting {
            events: m.from,
            cycle: m.cycle,
            share: d / sum,
        }))
}

/// Cycles of one size at a node.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Counted {
    pub range: f64,
    pub mean: f64,
    /// In one repeat of the loading.
    pub count: f64,
    /// The share of the damage they do, 0 to 1. `None` with strain life,
    /// where the damage of a cycle follows from the path before it.
    pub share: Option<f64>,
}

/// The cycles of `node` by size and mean, with what each does: every one by
/// itself up to `most` different ones, else sorted into a rainflow matrix of
/// so many fields that no more than `most` are left. The largest range first.
/// Refused as [`node_cycles`].
pub fn counted(case: &FatigueCase, node: usize, most: usize) -> Result<Vec<Counted>, FatigueError> {
    let cycles = node_cycles(case, node)?;
    let judge = match &case.strength {
        Strength::Stress(_) => Some(Judge::new(&case.strength, case.measure.shear())?),
        Strength::Strain(_) => None,
    };
    let one = |c: &Cycle| Counted {
        range: c.range(),
        mean: c.mean(),
        count: c.count,
        share: (judge.as_ref()).map(|j| c.count / j.cycles(c.amplitude(), c.mean())),
    };
    let mut out: Vec<Counted> = cycles.iter().map(one).collect();
    let widest = out.iter().map(|c| c.range).fold(0.0, kangal_field::larger);
    let highest = out
        .iter()
        .map(|c| c.mean.abs())
        .fold(0.0, kangal_field::larger);
    // Equal but for rounding first; then ever wider fields.
    let same = 1e-9 * widest.max(highest).max(1.0);
    join(&mut out, |c| {
        [c.range, c.mean].map(|v| (v / same).round() as i64)
    });
    let mut fields = 64.0;
    while out.len() > most.max(1) && fields >= 1.0 {
        let step = 2.0 * widest.max(highest) / fields;
        join(&mut out, |c| {
            [c.range, c.mean].map(|v| (v / step).floor() as i64)
        });
        fields /= 2.0;
    }
    let sum: f64 = out.iter().filter_map(|c| c.share).sum();
    for share in out.iter_mut().filter_map(|c| c.share.as_mut()) {
        *share = match sum > 0.0 {
            true if sum.is_finite() => *share / sum,
            true => f64::from(share.is_infinite()),
            false => 0.0,
        };
    }
    out.sort_by(|a, b| b.range.total_cmp(&a.range).then(b.mean.total_cmp(&a.mean)));
    Ok(out)
}

/// Makes one of all in the same field: at their middle, by how many of them
/// there are.
fn join(all: &mut Vec<Counted>, field: impl Fn(&Counted) -> [i64; 2]) {
    let mut fields: std::collections::BTreeMap<[i64; 2], Counted> = Default::default();
    for c in all.drain(..) {
        fields
            .entry(field(&c))
            .and_modify(|own| {
                let count = own.count + c.count;
                let part = c.count / count;
                own.range += part * (c.range - own.range);
                own.mean += part * (c.mean - own.mean);
                own.count = count;
                own.share = own.share.zip(c.share).map(|(a, b)| a + b);
            })
            .or_insert(c);
    }
    all.extend(fields.into_values());
}

/// Life and safety of `node` with the loads of the case taken by each of
/// `factors`.
pub fn sensitivity(
    case: &FatigueCase,
    node: usize,
    factors: &[f64],
) -> Result<Vec<Sensitivity>, FatigueError> {
    check_node(case, node)?;
    let one = |&factor: &f64| {
        let case = FatigueCase {
            scale: case.scale * positive(factor, "the factor on the loads")?,
            ..case.clone()
        };
        let out = Ready::new(&case)?.node(node);
        Ok(Sensitivity {
            factor,
            life: out.life,
            safety: out.safety,
        })
    };
    factors.iter().map(one).collect()
}

fn check_node(case: &FatigueCase, node: usize) -> Result<(), FatigueError> {
    if case.fields.first().is_some_and(|f| node < f.len()) {
        Ok(())
    } else {
        Err(FatigueError::BadInput("a node of the mesh"))
    }
}
