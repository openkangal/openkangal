// SPDX-License-Identifier: AGPL-3.0-or-later
//! Walls bent far: what thin bodies do when they turn by any angle, yield through
//! their thickness or fold as a cloth does (docs/design/shells-and-beams.md, "Bent
//! far").

use super::answers::{reactions, Held};
use super::in_words;
use super::several::{whole, ThinPart, Weld};
use super::studies::{body, mesh_notes, places, ranges, under, ThinResult};
use super::Wall;
use crate::compute::{largest, start};
use crate::skin::skin;
use crate::{AnalysisError, Stage, StaticResult, Watch};
use glam::DVec3;
use kangal_base::workshop::bent;
use kangal_fe::nonlinear::point::{BuiltIn, OwnLaw};
use kangal_fe::nonlinear::{Hardening, Law};
use kangal_geom::brep::FaceId;
use kangal_shell::far::{Bent, Far, FarState, Walls};
use kangal_shell::view::ShellBody;
use kangal_shell::{Model, Remark};
use std::collections::{BTreeMap, BTreeSet};

/// How the walls of a body answer.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum FarWall {
    #[default]
    Elastic,
    /// It yields by this curve, looked at so many places through the thickness;
    /// only for one material.
    Yielding { hardening: Hardening, points: usize },
    /// The same with bends that were made cold: there the metal has hardened, more
    /// at the skins than in the middle.
    Bent {
        hardening: Hardening,
        points: usize,
        bends: Vec<ColdBend>,
    },
    /// It folds instead of being pressed.
    Cloth,
}

/// A bend of a sheet as it was made.
#[derive(Clone, Debug, PartialEq)]
pub struct ColdBend {
    /// The faces of the part on its inner and on its outer side; of the inner ones
    /// there may be none.
    pub inner: Vec<FaceId>,
    pub outer: Vec<FaceId>,
    /// Inside, mm.
    pub radius: f64,
    /// Of the sheet before, mm.
    pub thickness: f64,
    pub k: f64,
}

/// What is left of a hardening curve after the metal was strained by `strain`.
fn strained(curve: &Hardening, strain: f64) -> Result<Hardening, AnalysisError> {
    if curve.last_strain().is_some_and(|last| strain > last) {
        return Err(AnalysisError::Condition(format!(
            "a bend has strained its skin by {strain:.3}, further than the hardening curve of the \
             material goes: carry the curve on, or take the bends as drawn"
        )));
    }
    let p = &curve.points;
    let next = p.iter().position(|q| q[0] > strain);
    let now = match next {
        Some(n) if n > 0 => {
            let ([a, s], [b, t]) = (p[n - 1], p[n]);
            s + (t - s) * (strain - a) / (b - a)
        }
        Some(_) => p[0][1],
        None => p.last().map_or(0.0, |q| q[1]),
    };
    let mut points = vec![[0.0, now]];
    let rest = &p[next.unwrap_or(p.len())..];
    points.extend(rest.iter().map(|[e, s]| [e - strain, *s]));
    Ok(Hardening {
        points,
        ..curve.clone()
    })
}

fn plastic(part: &ThinPart, hardening: Hardening) -> Result<OwnLaw, AnalysisError> {
    let Wall::Even { material } = &part.case.wall else {
        return Err(AnalysisError::Condition(
            "walls of plies do not yield: only those of one material do".into(),
        ));
    };
    let law = BuiltIn::new(Law::Plastic {
        young: material.young,
        poisson: material.poisson,
        hardening,
    });
    let law = law.ok_or(AnalysisError::BadInput("the material"))?;
    Ok(OwnLaw::new(law))
}

/// The walls of a bend; `inside_up`: its inner side is the upper one of the shell.
fn hardened(
    part: &ThinPart,
    curve: &Hardening,
    points: usize,
    bend: &ColdBend,
    inside_up: bool,
) -> Result<Walls, AnalysisError> {
    let t = bend.thickness;
    let law = |place: f64| {
        let from_inside = if inside_up { 1.0 - place } else { place };
        let stretch = bent::stretch(bend.radius, t, bend.k, from_inside * t);
        plastic(part, strained(curve, bent::equal_strain(stretch))?)
    };
    Ok(Walls::Hardened {
        laws: Walls::places(points)
            .into_iter()
            .map(law)
            .collect::<Result<_, _>>()?,
        points,
    })
}

/// What a study far away asks for.
#[derive(Clone, Debug, PartialEq)]
pub struct FarAsked {
    /// Of each body.
    pub walls: Vec<FarWall>,
    /// No step takes a larger part of the loads.
    pub largest: f64,
}

/// A point of the way.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FarStep {
    /// Of the loads.
    pub part: f64,
    /// The largest displacement, mm.
    pub moved: f64,
}

/// A state that is kept.
#[derive(Clone, Debug)]
pub struct FarKept {
    pub part: f64,
    pub field: StaticResult,
    /// Of each node; empty where nothing can yield.
    pub plastic_strain: Vec<f64>,
}

/// How the loads grew.
#[derive(Clone, Debug)]
pub struct FarWay {
    pub steps: Vec<FarStep>,
    /// The part of the loads at which it gave way the first time.
    pub peak: Option<f64>,
    /// Why it did not come to the whole loads.
    pub early: Option<String>,
    /// The share of the walls in triangles pulled so hard for how thin they are that
    /// they may be wrong; the most of any state.
    pub foils: f64,
}

impl FarWay {
    pub(super) fn of(bent: &Bent) -> FarWay {
        let step = |p: &kangal_shell::far::FarPoint| FarStep {
            part: p.part,
            moved: p.moved,
        };
        FarWay {
            steps: bent.points.iter().map(step).collect(),
            peak: bent.peak,
            early: bent.early.as_ref().map(ToString::to_string),
            foils: 0.0,
        }
    }

    pub fn reached(&self) -> f64 {
        self.steps.last().map_or(0.0, |s| s.part)
    }
}

/// Thin bodies bent far.
#[derive(Clone, Debug)]
pub struct ThinFar {
    /// The last state that was reached.
    pub last: ThinResult,
    /// Those kept on the way, the last one with them; not the start.
    pub kept: Vec<FarKept>,
    pub way: FarWay,
}

/// The last state and those kept must have come from somewhere.
pub(super) fn checked(bent: &Bent) -> Result<(), AnalysisError> {
    if bent.points.len() > 1 {
        return Ok(());
    }
    let why = bent.early.as_ref().map(ToString::to_string);
    Err(AnalysisError::Condition(format!(
        "it was not bent at all: {}",
        why.unwrap_or_else(|| "no step was taken".into())
    )))
}

/// Remarks that say something about a part bent far: the turns are followed.
pub(super) fn said(all: &[Remark]) -> impl Iterator<Item = &Remark> {
    all.iter().filter(|r| !matches!(r, Remark::LargeTurn(_)))
}

fn answers(part: &ThinPart, own: &FarWall) -> Result<Walls, AnalysisError> {
    Ok(match own {
        FarWall::Elastic => Walls::Elastic,
        FarWall::Cloth => Walls::Cloth,
        FarWall::Yielding { hardening, points }
        | FarWall::Bent {
            hardening, points, ..
        } => Walls::Yielding {
            law: plastic(part, hardening.clone())?,
            points: *points,
        },
    })
}

/// Bends welded thin bodies under their loads, step by step.
pub fn compute_thin_far(
    parts: &[ThinPart],
    welds: &[Weld],
    asked: &FarAsked,
    watch: &mut Watch,
) -> Result<ThinFar, AnalysisError> {
    if asked.walls.len() != parts.len() || !(asked.largest > 0.0 && asked.largest <= 1.0) {
        return Err(AnalysisError::BadInput("how the walls bend"));
    }
    let all = whole(parts, welds)?;
    let mut model = all.model;
    let mut far = Far {
        walls: vec![Walls::Elastic; model.layers.len()],
        largest: asked.largest,
        first: asked.largest.min(Far::default().first),
        ..Far::default()
    };
    for (n, ((part, own), shells)) in parts.iter().zip(&asked.walls).zip(&all.shells).enumerate() {
        if *own == FarWall::Elastic {
            continue;
        }
        let even = answers(part, own)?;
        for shell in &model.shells[shells.clone()] {
            far.walls[shell.layers].clone_from(&even);
        }
        let FarWall::Bent {
            hardening,
            points,
            bends,
        } = own
        else {
            continue;
        };
        for bend in bends {
            let on = |faces: &[FaceId]| -> Vec<(usize, bool)> {
                let middle = all.walls[n].middle;
                faces.iter().flat_map(|f| middle.on_face(*f)).collect()
            };
            // The cells under it, and whether its inner side is their upper one.
            let mut cells = on(&bend.inner);
            let known: BTreeSet<usize> = cells.iter().map(|c| c.0).collect();
            let outer = on(&bend.outer).into_iter().map(|(c, top)| (c, !top));
            cells.extend(outer.filter(|c| !known.contains(&c.0)));
            // Walls that share their layers with others get their own.
            let mut made: BTreeMap<(usize, bool), usize> = BTreeMap::new();
            for (cell, up) in cells {
                let shell = &mut model.shells[shells.start + cell];
                let key = (shell.layers, up);
                let own = match made.get(&key) {
                    Some(own) => *own,
                    None => {
                        let same = model.layers[key.0].clone();
                        model.layers.push(same);
                        far.walls
                            .push(hardened(part, hardening, *points, bend, up)?);
                        made.insert(key, model.layers.len() - 1);
                        model.layers.len() - 1
                    }
                };
                shell.layers = own;
            }
        }
    }
    start(watch, Stage::Solve)?;
    let stopped = watch.stopped;
    let bent = model
        .bend_far(&all.loads, &far, &mut |_| !stopped(), &stopped)
        .map_err(in_words)?;
    checked(&bent)?;
    start(watch, Stage::Stress)?;
    let rest = bent.last().rest.clone();
    let mut verdict = model.judge(&rest).map_err(in_words)?;
    let is_elastic = far.walls.iter().all(|w| *w == Walls::Elastic);
    if !is_elastic {
        // The estimate takes the stress as proportional to the strain.
        verdict.error = f64::NAN;
        verdict.remarks.retain(|r| !matches!(r, Remark::Coarse(_)));
    }
    let body = body(&model)?;
    let mut kept = Vec::with_capacity(bent.states.len());
    for state in bent.states.iter().skip(1) {
        let (field, plastic) = field(&model, &body, state, &all.held)?;
        kept.push(FarKept {
            part: state.part,
            field: StaticResult {
                error: is_elastic.then_some(100.0 * verdict.error),
                ..field
            },
            plastic_strain: match far.walls.iter().any(Walls::yields) {
                true => plastic,
                false => Vec::new(),
            },
        });
    }
    let mut foils = 0.0f64;
    for state in &bent.states {
        foils = foils.max(state.pulled_too_hard(&model, &far).map_err(in_words)?);
    }
    let last = kept
        .last()
        .ok_or(AnalysisError::BadInput("the states kept"))?;
    let under = under(&body);
    let mut notes = mesh_notes(parts);
    notes.extend(said(&verdict.remarks).map(ToString::to_string));
    Ok(ThinFar {
        last: ThinResult {
            field: last.field.clone(),
            bodies: ranges(&body, &under, &all.shells),
            thickness: body.thickness(&model),
            under,
            verdict,
            model,
            rest,
            notes,
        },
        kept,
        way: FarWay {
            foils,
            ..FarWay::of(&bent)
        },
    })
}

fn field(
    model: &Model,
    body: &ShellBody,
    state: &FarState,
    held: &[Vec<Held>],
) -> Result<(StaticResult, Vec<f64>), AnalysisError> {
    let nodes = places(body);
    let displacement = state.moved(body);
    let (stress, plastic) = state.stress(model, body);
    let von_mises: Vec<f64> = stress.iter().map(kangal_fe::von_mises).collect();
    if !displacement.iter().all(|d: &DVec3| d.is_finite())
        || !von_mises.iter().all(|s| s.is_finite())
    {
        return Err(AnalysisError::Solve("the result is not finite".into()));
    }
    let now = state.now(model);
    let field = StaticResult {
        max_displacement: largest(&nodes, displacement.iter().map(|d| d.length())),
        max_von_mises: largest(&nodes, von_mises.iter().copied()),
        energy: state.rest.energy,
        applied: state.rest.load,
        reaction: state.rest.support,
        reactions: reactions(&now, &state.rest, held)?,
        error: None,
        skin: skin(&body.mesh),
        elements: model.shells.len(),
        nodes,
        displacement,
        von_mises,
        stress,
    };
    Ok((field, plastic))
}

#[cfg(test)]
mod tests {
    use super::*;
    use kangal_fe::nonlinear::Beyond;

    #[test]
    fn a_strained_metal_goes_on_along_its_curve() {
        let curve = Hardening::table(
            vec![[0.0, 250.0], [0.1, 350.0], [0.3, 400.0]],
            Beyond::Refuse,
        );
        let own = strained(&curve, 0.05).unwrap();
        assert!((own.points[0][1] - 300.0).abs() < 1e-9 && own.points[0][0] == 0.0);
        assert!((own.points[1][0] - 0.05).abs() < 1e-12 && own.points[1][1] == 350.0);
        assert_eq!(strained(&curve, 0.0).unwrap().points, curve.points);
        assert!(strained(&curve, 0.31).is_err());
        let held = Hardening::table(curve.points.clone(), Beyond::Hold);
        assert_eq!(strained(&held, 0.5).unwrap().points, [[0.0, 400.0]]);
    }
}
