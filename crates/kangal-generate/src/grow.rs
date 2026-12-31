// SPDX-License-Identifier: AGPL-3.0-or-later
//! Surfaces that grow where the stress is high and shrink where it is low,
//! as trees do at their forks (Mattheck, "Design in Nature", 1998), until
//! the stress along them is even: fillets without a peak, openings of the
//! best shape.
//!
//! The body is a grid of signed distances. In every round the stress near
//! the surface, averaged over the least radius wanted, is compared with the
//! aim, the surface moves by a part of a voxel along its normal, and the
//! distances are made anew.

use kangal_topology::elastic::{ElasticError, Force, Matrix6, Model, Solver, Tolerance};
use kangal_voxel::blur::Cone;
use kangal_voxel::distance::signed_distance;
use kangal_voxel::{Dense, Smoothness};

/// The stress the surface tends to.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Aim {
    /// Even along the moving surface, with the volume as it is.
    Even,
    /// This stress, MPa, with as much material as that takes.
    Stress(f64),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Growth {
    pub model: Model,
    pub material: Matrix6,
    /// Load cases; the largest stress of all counts.
    pub loads: Vec<Force>,
    pub aim: Aim,
    /// How much of `reach` the surface has in each voxel, 0 to 1; 0: it
    /// stays.
    pub moving: Vec<f32>,
    /// Signed distances the body stays within, whatever its surface does:
    /// those of the faces that do not move. The body is where both this and
    /// the moving distance are below zero.
    pub within: Option<Dense<f32>>,
    /// The farthest the surface goes from where it was, mm: inwards and
    /// outwards.
    pub reach: [f64; 2],
    /// The least radius of the shape, mm.
    pub radius: f64,
    pub rounds: usize,
}

/// A round that is done.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GrowthRound {
    pub number: usize,
    /// The largest and the mean stress along the moving surface, MPa.
    pub largest: f64,
    pub mean: f64,
    /// The volume, mm³.
    pub volume: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Grown {
    /// The signed distance of the best shape: the one with the lowest
    /// largest stress (for [`Aim::Stress`] the last one), within
    /// [`Growth::within`].
    pub distance: Dense<f32>,
    /// Its moving surface alone.
    pub surface: Dense<f32>,
    /// Before the first move, then after each.
    pub rounds: Vec<GrowthRound>,
}

/// The most the surface moves in a round, voxels.
const STEP: f64 = 0.5;
/// The stiffness of empty voxels.
const SOFT: f32 = 1e-6;

/// Moves the surface of the body with the signed distance `distance` (on the
/// voxels of the model).
pub fn grow(
    growth: &Growth,
    distance: &Dense<f32>,
    report: &mut dyn FnMut(&GrowthRound),
    stopped: &dyn Fn() -> bool,
) -> Result<Grown, ElasticError> {
    let frame = *distance.frame();
    let solver = Solver::new(&growth.model, &[growth.material])?;
    let cone = Cone::new(frame.dims, (growth.radius / frame.cell).max(1.5));
    let mut own = distance.clone();
    let mut best = (f64::INFINITY, distance.clone());
    let mut rounds = Vec::new();
    let mut near = Vec::new();
    for number in 0..=growth.rounds {
        let full = parts_filled(&growth.body(&own));
        let (stress, answers) = stresses(growth, &solver, &full, &near, stopped)?;
        near = answers;
        let stress = averaged(&cone, &stress, &full);
        let seen = Surface::of(growth, &own, &stress);
        let round = GrowthRound {
            number,
            largest: seen.largest,
            mean: seen.mean,
            volume: full.iter().map(|f| f64::from(*f)).sum::<f64>() * frame.cell_volume(),
        };
        report(&round);
        rounds.push(round);
        if matches!(growth.aim, Aim::Stress(_)) || seen.largest < best.0 {
            best = (seen.largest, own.clone());
        }
        if number == growth.rounds || seen.count == 0.0 {
            break;
        }
        // Smaller steps towards the end.
        let part = 1.0 - number as f64 / growth.rounds as f64;
        let moved = move_surface(growth, distance, &own, &stress, &seen, &cone, part);
        match signed_distance(&moved, 0.0, Smoothness::Linear) {
            Some(new) => own = new,
            // The body is gone.
            None => break,
        }
    }
    Ok(Grown {
        distance: growth.body(&best.1),
        surface: best.1,
        rounds,
    })
}

/// The largest and the mean stress, MPa, along the moving surface `own` of a
/// body that fills `full` of each voxel.
pub fn along(
    growth: &Growth,
    own: &Dense<f32>,
    full: &Dense<f32>,
    stopped: &dyn Fn() -> bool,
) -> Result<[f64; 2], ElasticError> {
    let frame = own.frame();
    let solver = Solver::new(&growth.model, &[growth.material])?;
    let cone = Cone::new(frame.dims, (growth.radius / frame.cell).max(1.5));
    let (stress, _) = stresses(growth, &solver, full.values(), &Vec::new(), stopped)?;
    let seen = Surface::of(growth, own, &averaged(&cone, &stress, full.values()));
    Ok([seen.largest, seen.mean])
}

impl Growth {
    /// The body whose moving surface has the distance `own`.
    fn body(&self, own: &Dense<f32>) -> Dense<f32> {
        let Some(within) = &self.within else {
            return own.clone();
        };
        let both = own.values().iter().zip(within.values());
        Dense::new(*own.frame(), both.map(|(a, b)| a.max(*b)).collect())
    }

    /// Is voxel `e` where the body can have its moving surface?
    pub(crate) fn may_move(&self, e: usize) -> bool {
        let inside = |d: &Dense<f32>| d.values()[e] < 0.0;
        self.moving[e] > 0.0 && self.within.as_ref().is_none_or(inside)
    }
}

/// The filled part of each voxel, from the distance at its middle.
fn parts_filled(distance: &Dense<f32>) -> Vec<f32> {
    let cell = distance.frame().cell as f32;
    let one = |d: &f32| (0.5 - d / cell).clamp(0.0, 1.0);
    distance.values().iter().map(one).collect()
}

type Answers = Vec<kangal_topology::elastic::Displacements>;

fn stresses(
    growth: &Growth,
    solver: &Solver,
    full: &[f32],
    near: &Answers,
    stopped: &dyn Fn() -> bool,
) -> Result<(Vec<f32>, Answers), ElasticError> {
    let share = [full.iter().map(|f| f.max(SOFT)).collect::<Vec<f32>>()];
    let mut ready = solver.prepare(&share, stopped)?;
    let tolerance = Tolerance {
        residual: 1e-5,
        ..Tolerance::default()
    };
    let mut largest = vec![0f32; full.len()];
    let mut answers = Vec::new();
    for (n, load) in growth.loads.iter().enumerate() {
        let u = ready.solve(load, near.get(n), tolerance, stopped)?;
        let own = |e: usize| (full[e] > 0.0).then_some(growth.material);
        for (l, s) in largest.iter_mut().zip(solver.stresses(&u, own).von_mises()) {
            *l = l.max(s);
        }
        answers.push(u);
    }
    Ok((largest, answers))
}

/// The mean stress around each voxel over what is filled there.
fn averaged(cone: &Cone, stress: &[f32], full: &[f32]) -> Vec<f32> {
    let own: Vec<f32> = stress.iter().zip(full).map(|(s, f)| s * f).collect();
    let (sum, part) = (cone.sum(&own), cone.sum(full));
    sum.iter()
        .zip(part)
        .map(|(s, p)| if p > 0.0 { s / p } else { 0.0 })
        .collect()
}

/// The stress along the moving surface.
struct Surface {
    largest: f64,
    mean: f64,
    count: f64,
}

impl Surface {
    fn of(growth: &Growth, distance: &Dense<f32>, stress: &[f32]) -> Surface {
        let half = 0.75 * distance.frame().cell as f32;
        let own = (0..stress.len())
            .filter(|e| growth.may_move(*e) && distance.values()[*e].abs() < half)
            .map(|e| f64::from(stress[e]));
        let (mut largest, mut sum, mut count) = (0.0f64, 0.0, 0.0);
        for s in own {
            largest = largest.max(s);
            sum += s;
            count += 1.0;
        }
        Surface {
            largest,
            mean: if count > 0.0 { sum / count } else { 0.0 },
            count,
        }
    }
}

/// The field whose zero is the moved surface, positive inside.
fn move_surface(
    growth: &Growth,
    first: &Dense<f32>,
    own: &Dense<f32>,
    stress: &[f32],
    seen: &Surface,
    cone: &Cone,
    part: f64,
) -> Dense<f32> {
    let cell = own.frame().cell;
    let aim = match growth.aim {
        Aim::Even => seen.mean,
        Aim::Stress(s) => s,
    };
    let band = 3.0 * cell as f32;
    let wish = |e: usize| -> f32 {
        let near = own.values()[e].abs() < band;
        if !(growth.may_move(e) && near) || stress[e] == 0.0 {
            return 0.0;
        }
        (f64::from(stress[e]) / aim - 1.0).clamp(-1.0, 1.0) as f32
    };
    let wishes: Vec<f32> = (0..stress.len()).map(wish).collect();
    let counts: Vec<f32> = (0..stress.len())
        .map(|e| {
            f32::from(u8::from(
                growth.may_move(e) && own.values()[e].abs() < band && stress[e] > 0.0,
            ))
        })
        .collect();
    // The surface goes on a little past the faces that stay, or it would
    // leave an edge of material there.
    let follows = |e: usize| growth.moving[e] > 0.0 && own.values()[e].abs() < band;
    let mean = |(e, (s, p)): (usize, (&f32, f32))| (p > 0.0 && follows(e)).then_some(s / p);
    let sums = cone.sum(&wishes);
    let mut speed: Vec<Option<f32>> = (sums.iter().zip(cone.sum(&counts)))
        .enumerate()
        .map(mean)
        .collect();
    if growth.aim == Aim::Even {
        // What grows must shrink elsewhere.
        let half = 0.75 * cell as f32;
        let at: Vec<usize> = (0..stress.len())
            .filter(|e| counts[*e] > 0.0 && own.values()[*e].abs() < half)
            .collect();
        let sum: f32 = at.iter().filter_map(|e| speed[*e]).sum();
        let mean = sum / at.len().max(1) as f32;
        for s in speed.iter_mut().flatten() {
            *s -= mean;
        }
    }
    let speed: Vec<f32> = speed.into_iter().map(Option::unwrap_or_default).collect();
    let largest = speed.iter().fold(1e-6f32, |m, s| m.max(s.abs())).max(0.2);
    let way = (STEP * cell * part.max(0.15)) as f32 / largest;
    let [inwards, outwards] = growth.reach.map(|r| r as f32);
    let values = own
        .values()
        .iter()
        .zip(&speed)
        .zip(first.values())
        .zip(&growth.moving)
        .map(|(((d, s), first), part)| {
            let new = d - way * s;
            -new.clamp(first - outwards * part, first + inwards * part)
        })
        .collect();
    Dense::new(*own.frame(), values)
}
