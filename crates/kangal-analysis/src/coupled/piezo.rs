// SPDX-License-Identifier: AGPL-3.0-or-later
//! Ceramics that strain under a voltage, with what they are joined to.

use super::{coupled_error, vectors, von_mises, CoupledBody, CoupledSkin, Joined};
use crate::structure::BodyFace;
use crate::{AnalysisError, Watch};
use glam::DVec3;
use kangal_coupled::piezo::{
    motions, steady, swing, Ceramic, Drive, Electrode, Made, PiezoBody, PiezoModel, Swing,
};
use kangal_coupled::{isotropic, Six};

/// t/mm³ in a kg/m³.
const DENSITY: f64 = 1e-12;

#[derive(Clone, Debug)]
pub struct PiezoCase<'a> {
    pub bodies: Vec<CoupledBody<'a>>,
    /// Of each body.
    pub made: Vec<PiezoMade>,
    pub electrodes: Vec<PiezoElectrode>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PiezoMade {
    /// MPa, and Poisson's ratio; those of a ceramic are in its own numbers.
    pub elastic: [f64; 2],
    /// kg/m³.
    pub density: f64,
    /// The part of the work that is lost in a swing.
    pub loss: f64,
    pub ceramic: Option<PiezoCeramic>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PiezoCeramic {
    pub values: Ceramic,
    /// The way it was poled.
    pub axis: DVec3,
    /// The tangent of the loss angle.
    pub tangent: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct PiezoElectrode {
    pub name: String,
    pub on: Vec<BodyFace>,
    pub drive: Drive,
}

/// Under steady voltages and loads.
#[derive(Clone, Debug, Default)]
pub struct PiezoResult {
    pub skin: CoupledSkin,
    /// mm, V, MPa and V/mm at the nodes of the skin.
    pub moved: Vec<DVec3>,
    pub potential: Vec<f64>,
    pub stress: Vec<Six>,
    pub von_mises: Vec<f64>,
    pub field: Vec<DVec3>,
    /// Name, V and C of each electrode.
    pub electrodes: Vec<(String, f64, f64)>,
    /// V/mm: the strongest field, and the strongest against the poling.
    pub strongest: f64,
    pub against: f64,
    pub elements: usize,
    pub notes: Vec<String>,
}

#[derive(Clone, Debug, Default)]
pub struct PiezoMotion {
    /// Hz, with the electrodes joined and with the driven ones open.
    pub joined: f64,
    pub open: Option<f64>,
    /// The part of its work that comes as charge.
    pub coupling: Option<f64>,
    /// At the nodes of the skin, the largest way 1.
    pub moved: Vec<DVec3>,
}

#[derive(Clone, Debug, Default)]
pub struct PiezoMotions {
    pub skin: CoupledSkin,
    pub all: Vec<PiezoMotion>,
    pub rigid: usize,
    pub elements: usize,
    pub notes: Vec<String>,
}

#[derive(Clone, Debug, Default)]
pub struct PiezoSwing {
    pub skin: CoupledSkin,
    pub swing: Swing,
    /// How far each node of the skin swings along the axes at the least impedance, mm.
    pub moved: Vec<DVec3>,
    pub elements: usize,
    pub notes: Vec<String>,
}

fn model(case: &PiezoCase, joined: &Joined) -> Result<PiezoModel, AnalysisError> {
    let body = |m: &PiezoMade, b: &CoupledBody| {
        let named = |e| match coupled_error(e) {
            AnalysisError::Condition(why) => AnalysisError::Condition(format!("{}: {why}", b.name)),
            e => e,
        };
        Ok(PiezoBody {
            made: match &m.ceramic {
                None => Made::Solid(isotropic(m.elastic[0], m.elastic[1])),
                Some(c) => Made::Ceramic {
                    constants: c.values.constants().map_err(named)?,
                    axis: c.axis.to_array(),
                    tangent: c.tangent,
                },
            },
            density: DENSITY * m.density,
            loss: m.loss,
        })
    };
    let electrode = |e: &PiezoElectrode| {
        Ok(Electrode {
            name: e.name.clone(),
            sides: joined.sides(&e.on)?,
            drive: e.drive,
        })
    };
    let bodies = case.made.iter().zip(&case.bodies);
    Ok(PiezoModel {
        bodies: bodies
            .map(|(m, b)| body(m, b))
            .collect::<Result<_, AnalysisError>>()?,
        electrodes: (case.electrodes.iter().map(electrode))
            .collect::<Result<_, AnalysisError>>()?,
        stands: joined.stands(&case.bodies)?,
        loads: joined.loads(&case.bodies)?,
        mesh: joined.mesh.clone(),
    })
}

pub fn compute_piezo(case: &PiezoCase, watch: &mut Watch) -> Result<PiezoResult, AnalysisError> {
    let joined = Joined::of(&case.bodies, watch)?;
    let model = model(case, &joined)?;
    let state = steady(&model, &watch.stopped).map_err(coupled_error)?;
    let skin = joined.skin();
    let stress = joined.means(&skin, |t, k| state.corners[t][k].0);
    let field = vectors(&joined.means(&skin, |t, k| state.corners[t][k].1));
    let strongest = (state.corners.iter().flatten())
        .map(|c| DVec3::from(c.1).length())
        .fold(0.0, kangal_field::larger);
    let each = model.electrodes.iter().zip(&state.voltages);
    Ok(PiezoResult {
        moved: skin.pick(&vectors(&state.moved)),
        potential: skin.pick(&state.potential),
        von_mises: von_mises(&stress),
        stress,
        field,
        // A charge of 1 N·mm/V is a thousandth of a C.
        electrodes: (each.zip(&state.charges))
            .map(|((e, v), q)| (e.name.clone(), *v, 1e-3 * q))
            .collect(),
        strongest,
        against: state.against,
        elements: joined.mesh.tets.len(),
        notes: joined.notes,
        skin,
    })
}

/// The `count` slowest natural motions.
pub fn compute_piezo_motions(
    case: &PiezoCase,
    count: usize,
    watch: &mut Watch,
) -> Result<PiezoMotions, AnalysisError> {
    let joined = Joined::of(&case.bodies, watch)?;
    let model = model(case, &joined)?;
    let found = motions(&model, count, &watch.stopped).map_err(coupled_error)?;
    let skin = joined.skin();
    let one = |m: &kangal_coupled::piezo::Motion| PiezoMotion {
        joined: m.joined,
        open: m.open,
        coupling: m.coupling(),
        moved: skin.pick(&vectors(&m.moved)),
    };
    Ok(PiezoMotions {
        all: found.all.iter().map(one).collect(),
        rigid: found.rigid,
        elements: joined.mesh.tets.len(),
        notes: joined.notes,
        skin,
    })
}

/// What the voltages do that swing at each of `frequencies`, Hz.
pub fn compute_piezo_swing(
    case: &PiezoCase,
    frequencies: &[f64],
    watch: &mut Watch,
) -> Result<PiezoSwing, AnalysisError> {
    let joined = Joined::of(&case.bodies, watch)?;
    let model = model(case, &joined)?;
    let swing = swing(&model, frequencies, &watch.stopped).map_err(coupled_error)?;
    let skin = joined.skin();
    Ok(PiezoSwing {
        moved: skin.pick(&vectors(&swing.moved)),
        swing,
        elements: joined.mesh.tets.len(),
        notes: joined.notes,
        skin,
    })
}
