// SPDX-License-Identifier: AGPL-3.0-or-later
//! What conductors are for each other in a circuit: capacitances from their
//! charges at rest, resistances and inductances from steady currents, and
//! for a slice of a line of two conductors its wave impedance.
//!
//! Of a line the capacitance `C` with its insulators and `C0` with nothing in
//! their place are enough: a wave on it goes as fast as `√(C0 / C)` times
//! light, and `Z = 1 / (c √(C C0))` (D. M. Pozar, Microwave Engineering, 4th
//! ed., section 3.8, for the wave whose field lies across the line).

use crate::electro::{
    compute_electric, compute_electric_finer, compute_magnetic, compute_magnetic_finer, Cut,
    ElectricBody, ElectricCase, ElectricResult, ElectricSource, Gives, Insulator, MadeOf,
    MagneticBody, MagneticCase, MagneticExtra, MagneticGives, MagneticLaw, MagneticResult,
    MagneticSource, SpaceRoom, Stands,
};
use crate::structure::BodyFace;
use crate::{AnalysisError, FieldRounds, MeshSpec, Refine, Stage, Watch};
use kangal_geom::brep::Solid;
use kangal_waves::LIGHT;

/// A body of the matrix.
#[derive(Clone, Debug)]
pub struct Conductor<'a> {
    pub name: String,
    pub solid: &'a Solid,
    pub mesh: MeshSpec,
    pub made_of: MadeOf,
    /// ohm mm.
    pub resistivity: Option<f64>,
    pub permeability: f64,
}

/// Conductors, insulators, and where currents go in and out.
#[derive(Clone, Debug)]
pub struct ConductorCase<'a> {
    pub bodies: Vec<Conductor<'a>>,
    /// The faces a current comes in through, each with its name; empty: only
    /// the capacitances are wanted.
    pub starts: Vec<(String, Vec<BodyFace>)>,
    pub ends: Vec<BodyFace>,
    pub room: SpaceRoom,
    pub around: Insulator,
    pub second_order: bool,
}

/// Two conductors as a line.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PairOfLine {
    /// ohm.
    pub impedance: f64,
    /// That of an even filling a wave is as slow in.
    pub permittivity: f64,
    /// F and H, of the slice.
    pub capacitance: f64,
    pub inductance: f64,
    /// mm: how long the slice is.
    pub length: f64,
}

#[derive(Clone, Debug, Default)]
pub struct ConductorResult {
    pub electric: ElectricResult,
    /// Without places a current comes in and goes out there is none.
    pub magnetic: Option<MagneticResult>,
    pub line: Option<PairOfLine>,
    /// What the meshes for the line without its insulators gave when it was
    /// refined.
    pub finer_empty: Option<FieldRounds>,
}

/// The first body of metal at 1 V, all others without a charge. The matrix is
/// that of all of them; metal that touches is one conductor.
fn electric_case<'a>(case: &ConductorCase<'a>, empty: bool) -> ElectricCase<'a> {
    let nothing = |i: Insulator| Insulator {
        permittivity: if empty { 1.0 } else { i.permittivity },
        ..i
    };
    let bodies = case.bodies.iter().map(|b| ElectricBody {
        name: b.name.clone(),
        solid: b.solid,
        mesh: b.mesh.clone(),
        made_of: match b.made_of {
            MadeOf::Conductor => MadeOf::Conductor,
            MadeOf::Insulator(i) => MadeOf::Insulator(nothing(i)),
        },
    });
    let mut metal = case.bodies.iter().enumerate();
    let first = metal.find(|(_, b)| b.made_of == MadeOf::Conductor);
    let source = first.map(|(body, b)| ElectricSource {
        name: b.name.clone(),
        on: vec![BodyFace { body, face: 0 }],
        gives: Gives::Voltage(1.0),
        ahead: 0.0,
    });
    ElectricCase {
        sources: source.into_iter().collect(),
        bodies: bodies.collect(),
        room: case.room,
        around: nothing(case.around),
        gas: None,
        second_order: case.second_order,
        stands: Stands::AtOnce,
    }
}

fn magnetic_case<'a>(case: &ConductorCase<'a>) -> MagneticCase<'a> {
    let bodies = case.bodies.iter().map(|b| MagneticBody {
        name: b.name.clone(),
        solid: b.solid,
        mesh: b.mesh.clone(),
        law: MagneticLaw::Straight(b.permeability),
        resistivity: b.resistivity,
        remanence: None,
        coercivity: None,
    });
    let starts = case.starts.iter().map(|(name, on)| MagneticSource {
        name: name.clone(),
        on: on.clone(),
        gives: MagneticGives::In(1.0),
    });
    let end = MagneticSource {
        name: "End".into(),
        on: case.ends.clone(),
        gives: MagneticGives::Out,
    };
    MagneticCase {
        bodies: bodies.collect(),
        sources: starts.chain([end]).collect(),
        room: case.room,
        around: 1.0,
        second_order: case.second_order,
        extra: MagneticExtra::default(),
    }
}

/// Less than this part of a capacitance is what the solution leaves over.
const NOTHING: f64 = 1e-6;

/// F between two conductors that together have no charge: what is on one is
/// missing on the other. `None` unless there are two.
///
/// What lies between them, and beside it the way over what is around: from
/// one to there and on to the other. A slice of a line in an open room has
/// none, for lines of the field end on one of the two only.
fn of_pair(c: &[Vec<f64>]) -> Option<f64> {
    let [a, b] = c else { return None };
    let between = -0.5 * (a[1] + b[0]);
    let (first, second) = (a[0] - between, b[1] - between);
    let least = NOTHING * a[0].max(b[1]);
    let around = match first > least && second > least {
        true => first * second / (first + second),
        false => 0.0,
    };
    let found = between + around;
    (found > 0.0 && found.is_finite()).then_some(found)
}

/// The matrices of `case`; with `refine` each on finer meshes until it stands
/// still.
pub fn conductor_matrix(
    case: &ConductorCase,
    refine: Option<Refine>,
    watch: &mut Watch,
) -> Result<ConductorResult, AnalysisError> {
    let refuse = |why: &str| Err(AnalysisError::Condition(why.into()));
    if !case.bodies.iter().any(|b| b.made_of == MadeOf::Conductor) {
        return refuse("no body is a conductor");
    }
    if case.starts.is_empty() != case.ends.is_empty() {
        return refuse("a current needs faces where it comes in and faces where it goes out");
    }
    if !(watch.stage)(Stage::Mesh) {
        return Err(AnalysisError::Stopped);
    }
    // The computations inside tell the same stages again.
    let mut inner = Watch {
        stage: &mut |_| true,
        stopped: watch.stopped,
    };
    let electric_of = |empty: bool, watch: &mut Watch| {
        let own = electric_case(case, empty);
        match refine {
            Some(r) => compute_electric_finer(&own, r, watch),
            None => compute_electric(&own, watch),
        }
    };
    let electric = electric_of(false, &mut inner)?;
    if !(watch.stage)(Stage::Solve) {
        return Err(AnalysisError::Stopped);
    }
    let mut out = ConductorResult::default();
    let cut = case.room.cuts.iter().position(|c| *c == Cut::Both);
    let only_one = case.room.cuts.iter().filter(|c| **c == Cut::Both).count() == 1;
    if let (Some(axis), true, Some(with)) = (cut, only_one, of_pair(&electric.capacitance)) {
        let empty = electric_of(true, &mut inner)?;
        let boxes = case.bodies.iter().map(|b| crate::bounds(b.solid));
        let whole = boxes.reduce(|a, b| [a[0].min(b[0]), a[1].max(b[1])]);
        let length = whole.map_or(0.0, |[low, high]| high[axis] - low[axis]);
        out.line = of_pair(&empty.capacitance).map(|without| PairOfLine {
            impedance: length / (LIGHT * (with * without).sqrt()),
            permittivity: with / without,
            capacitance: with,
            inductance: length * length / (LIGHT * LIGHT * without),
            length,
        });
        out.finer_empty = empty.finer;
    }
    out.electric = electric;
    if !case.starts.is_empty() {
        let own = magnetic_case(case);
        out.magnetic = Some(match refine {
            Some(r) => compute_magnetic_finer(&own, r, &mut inner)?,
            None => compute_magnetic(&own, &mut inner)?,
        });
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pair_has_what_lies_between_and_around_it() {
        // 4 pF between them, 1 pF and 3 pF to what is around: one after the
        // other they add 0.75 pF.
        let c = [vec![5.0, -4.0], vec![-4.0, 7.0]];
        assert!((of_pair(&c).unwrap() - 4.75).abs() < 1e-12);
        assert_eq!(of_pair(&c[..1]), None);
        // Nothing around takes a charge, up to what is left over.
        let c = [vec![4.0, -4.0], vec![-4.0, 4.0 - 1e-12]];
        assert!((of_pair(&c).unwrap() - 4.0).abs() < 1e-11);
    }
}
