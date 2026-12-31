// SPDX-License-Identifier: AGPL-3.0-or-later
//! A wheel at rest or turning, computed on one of its sectors: under loads
//! that differ from sector to sector, and how much more of loads alike on all
//! makes it buckle (docs/design/loaded-states.md, "Wheels").

use super::check::{check_loads, density};
use super::linear::{loaded_error, options, Shape};
use super::loads::body_loads;
use super::wheel::{loaded, Made, UNSTABLE};
use super::{Load, Structure, WheelPlan, WheelState};
use crate::compute::{start, vectors};
use crate::frequency::TONNE_PER_MM3;
use crate::supports::sides;
use crate::{Action, AnalysisError, Meshed, Stage, Watch, MAX_MODES};
use glam::DVec3;
use kangal_fe::loaded::{unlike_state, wheel_buckling, Following, SectorLoad};

/// Loads on faces of which every sector carries a part of its own.
#[derive(Clone, Debug, PartialEq)]
pub struct UnlikeLoads {
    pub loads: Vec<Load>,
    /// How many times of them each sector carries; as many as sectors.
    pub parts: Vec<f64>,
}

/// One sector of the wheel, in the axes it was drawn in.
#[derive(Clone, Debug)]
pub struct SectorAnswer {
    /// From 0; a turn by so many sectors brings the drawn one there.
    pub sector: usize,
    /// mm, per node.
    pub displacement: Vec<DVec3>,
    /// xx yy zz yz xz xy, MPa, averaged at each node over its elements in the
    /// whole wheel.
    pub stress: Vec<[f64; 6]>,
    pub von_mises: Vec<f64>,
}

/// The wheel under loads that differ.
#[derive(Clone, Debug)]
pub struct WheelLoaded {
    pub shape: Shape,
    /// The largest von Mises stress (MPa) and displacement (mm) of each sector.
    pub largest: Vec<[f64; 2]>,
    /// The sectors with the highest stress, by their number.
    pub shown: Vec<SectorAnswer>,
    /// The numbers of waves around the wheel the loads have.
    pub waves: Vec<usize>,
    /// What is left of the equations over the loads.
    pub remainder: f64,
}

/// The wheel of `plan`, whose own loads act on every sector, under `unlike`
/// too. Of all sectors `shown` are kept.
pub fn compute_wheel_loads_on(
    structure: &Structure,
    meshed: &Meshed,
    plan: &WheelPlan,
    unlike: &[UnlikeLoads],
    shown: usize,
    watch: &mut Watch,
) -> Result<WheelLoaded, AnalysisError> {
    let (made, free_strain) = loaded(structure, meshed, plan)?;
    let mut more = Vec::with_capacity(unlike.len());
    for own in unlike {
        check_loads(structure, &own.loads)?;
        if own.loads.iter().any(|l| !matches!(l, Load::Faces { .. })) {
            return Err(AnalysisError::BadInput("a load that is not on faces"));
        }
        let mesh = std::slice::from_ref(&*meshed.mesh);
        more.push(SectorLoad {
            forces: body_loads(structure, mesh, &own.loads)?
                .swap_remove(0)
                .forces,
            parts: own.parts.clone(),
        });
    }
    start(watch, Stage::Solve)?;
    let failed = |e| loaded_error(e, UNSTABLE);
    let sector = made.sector();
    let found = unlike_state(sector, &more, &options(&watch.stopped)).map_err(failed)?;
    let mut out = WheelLoaded {
        shape: Shape::of(&[meshed]),
        largest: Vec::with_capacity(plan.sectors),
        shown: Vec::new(),
        waves: found.waves().collect(),
        remainder: found.remainder,
    };
    let heat = made.held_back(structure, free_strain);
    let most = |v: &mut dyn Iterator<Item = f64>| v.fold(0.0, kangal_field::larger);
    let mut take = |j: usize, u: Vec<f64>, mut stress: Vec<[f64; 6]>| {
        for s in &mut stress {
            s[..3].iter_mut().for_each(|s| *s -= heat);
        }
        let own = SectorAnswer {
            sector: j,
            displacement: vectors(&u),
            von_mises: stress.iter().map(|s| kangal_post::von_mises(s)).collect(),
            stress,
        };
        out.largest.push([
            most(&mut own.von_mises.iter().copied()),
            most(&mut own.displacement.iter().map(|d| d.length())),
        ]);
        out.shown.push(own);
        if out.shown.len() > shown.max(1) {
            let height = |i: &usize| out.largest[out.shown[*i].sector][0];
            let least = (0..out.shown.len()).min_by(|a, b| height(a).total_cmp(&height(b)));
            out.shown.remove(least.unwrap_or(0));
        }
    };
    found
        .each_sector(&sector, &watch.stopped, &mut take)
        .map_err(failed)?;
    Ok(out)
}

/// A way the wheel gives way.
#[derive(Clone, Debug)]
pub struct WheelBuckled {
    /// The number of waves around the wheel.
    pub waves: usize,
    /// All loads of the plan and the pull of its turning times this.
    pub factor: f64,
    /// The sector at the start and a quarter of a wave later; the longest 1.
    pub shape: [Vec<DVec3>; 2],
    pub remainder: f64,
}

/// What [`compute_wheel_buckling_on`] gives.
#[derive(Clone, Debug)]
pub struct WheelBuckles {
    /// By rising factor.
    pub found: Vec<WheelBuckled>,
    /// Factors beyond this would strain the material by 100 % and are not
    /// listed.
    pub beyond: f64,
    /// `false`: fewer than asked for were found though there may be more.
    pub complete: bool,
    /// The part of the turning of the pressed faces that was left out, because
    /// their rim is open.
    pub one_sided: f64,
    /// For some number of waves they were taken to keep their direction.
    pub keeps: bool,
}

/// The smallest `count` load factors for each number of `waves` around the
/// wheel, all loads of `plan` growing together from their `state`.
/// `turning`: pressures stay square to their faces.
#[allow(clippy::too_many_arguments)]
pub fn compute_wheel_buckling_on(
    structure: &Structure,
    meshed: &Meshed,
    plan: &WheelPlan,
    state: &WheelState,
    waves: &[usize],
    count: usize,
    turning: bool,
    watch: &mut Watch,
) -> Result<WheelBuckles, AnalysisError> {
    if !(1..=MAX_MODES).contains(&count) {
        return Err(AnalysisError::BadInput("the number of load factors"));
    }
    let made = Made::new(structure, meshed, plan)?;
    let mut following = Vec::new();
    for l in plan.loads.iter().filter(|_| turning) {
        let Load::Faces {
            action: Action::Pressure(pressure),
            faces,
        } = l
        else {
            continue;
        };
        for f in faces {
            following.push(Following {
                body: 0,
                faces: sides(&meshed.mesh, f.face).map_err(crate::compute::solve_error)?,
                pressure: *pressure,
            });
        }
    }
    let density = match plan.speed != 0.0 {
        true => density(&structure.bodies[0], "the load of its turning")? * TONNE_PER_MM3,
        false => 0.0,
    };
    let mut out = WheelBuckles {
        found: Vec::new(),
        beyond: f64::INFINITY,
        complete: true,
        one_sided: 0.0,
        keeps: false,
    };
    for &h in waves {
        start(watch, Stage::Solve)?;
        let own = wheel_buckling(
            made.sector(),
            &state.state,
            &[h],
            count,
            &following,
            density,
            &options(&watch.stopped),
        )
        .map_err(|e| loaded_error(e, UNSTABLE))?;
        out.beyond = out.beyond.min(own.beyond);
        out.complete &= own.complete;
        out.one_sided = out.one_sided.max(own.one_sided);
        out.keeps |= own.keeps;
        out.found.extend(own.found.into_iter().map(|m| {
            let still = || vec![0.0; m.re.len()];
            let im = if m.im.is_empty() { still() } else { m.im };
            WheelBuckled {
                waves: m.diameters,
                factor: m.factor,
                shape: [vectors(&m.re), vectors(&im)],
                remainder: m.remainder,
            }
        }));
    }
    out.found.sort_by(|a, b| a.factor.total_cmp(&b.factor));
    Ok(out)
}
