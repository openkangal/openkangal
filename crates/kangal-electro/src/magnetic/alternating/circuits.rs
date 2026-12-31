// SPDX-License-Identifier: AGPL-3.0-or-later
//! Coils joined in circuits. Of the field only the voltages for 1 A in each
//! drive by turns are needed, `Z`: with the loops `N` and the parts outside
//! `Zx` the currents follow from `(Nᵀ Z N + Zx) i = u`
//! (docs/design/electro.md, "Coils in circuits").

use super::model::AlternatingModel;
use crate::{small, ElectroError};
use kangal_linsolve::c64;

#[derive(Clone, Debug, PartialEq)]
pub struct Circuit {
    pub name: String,
    /// V, effective, of its source.
    pub voltage: c64,
    /// Ω, H and F in a row with the source; no capacitor: `None`.
    pub resistance: f64,
    pub inductance: f64,
    pub capacitance: Option<f64>,
    /// All side by side, else all in a row.
    pub beside: bool,
    pub members: Vec<Member>,
}

/// A drive in a circuit.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Member {
    /// Its number in the model; the current given there does not count.
    pub drive: usize,
    /// Joined with its ends the other way round.
    pub turned: bool,
    /// Ω that the field does not know of: the wire with steady current.
    pub steady: f64,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct CircuitState {
    /// A, through the source.
    pub current: c64,
    /// Ω: the voltage of the source over its current.
    pub impedance: c64,
}

/// 1 or -1: the way the current of the loop goes through the drive.
fn sign(m: &Member) -> f64 {
    if m.turned {
        -1.0
    } else {
        1.0
    }
}

pub(super) fn check(model: &AlternatingModel) -> Result<(), ElectroError> {
    let mut taken = vec![false; model.drives.len()];
    for c in &model.circuits {
        let bad = |what: &str| Err(ElectroError::BadValue(format!("{what} of {}", c.name)));
        let usable = |v: f64| v >= 0.0 && v.is_finite();
        if !(c.voltage.re.is_finite() && c.voltage.im.is_finite()) {
            return bad("the voltage");
        }
        if !usable(c.resistance) || !usable(c.inductance) {
            return bad("the outer resistance or coil");
        }
        if c.capacitance.is_some_and(|f| !(f > 0.0 && f.is_finite())) {
            return bad("the capacitor");
        }
        if c.members.is_empty() || !c.members.iter().all(|m| usable(m.steady)) {
            return bad("the coils");
        }
        for m in &c.members {
            match taken.get_mut(m.drive) {
                Some(taken) if !*taken => *taken = true,
                _ => {
                    return Err(ElectroError::NoWay(format!(
                        "{}: one of its coils is in another circuit already",
                        c.name
                    )))
                }
            }
        }
    }
    Ok(())
}

/// The current of every drive, and what the circuits take. `z`: Ω by rows,
/// the voltage at one drive for 1 A in the other.
pub(super) fn currents(
    model: &AlternatingModel,
    z: &[Vec<c64>],
) -> Result<(Vec<c64>, Vec<CircuitState>), ElectroError> {
    let turning = model.turning();
    let none = c64::default();
    let mut out: Vec<c64> = model.drives.iter().map(|d| d.current).collect();
    let mut steady = vec![0.0; out.len()];
    // Each loop: its circuit and what it goes through.
    let mut loops: Vec<(usize, &[Member])> = Vec::new();
    for (i, c) in model.circuits.iter().enumerate() {
        for m in &c.members {
            out[m.drive] = none;
            steady[m.drive] = m.steady;
        }
        match c.beside {
            true => loops.extend(c.members.chunks(1).map(|m| (i, m))),
            false => loops.push((i, c.members.as_slice())),
        }
    }
    let of = |k: usize, l: usize| match k == l {
        true => z[k][l] + c64::new(steady[k], 0.0),
        false => z[k][l],
    };
    let outer = |c: &Circuit| {
        let back = c.capacitance.map_or(0.0, |f| 1.0 / (turning * f));
        c64::new(c.resistance, turning * c.inductance - back)
    };
    let mut matrix = vec![vec![none; loops.len()]; loops.len()];
    let mut side = vec![none; loops.len()];
    for (a, (i, own)) in loops.iter().enumerate() {
        let circuit = &model.circuits[*i];
        side[a] = circuit.voltage;
        for m in *own {
            for (l, given) in out.iter().enumerate() {
                side[a] = side[a] - of(m.drive, l) * *given * sign(m);
            }
        }
        for (b, (j, others)) in loops.iter().enumerate() {
            if i == j {
                matrix[a][b] = outer(circuit);
            }
            for m in *own {
                for n in *others {
                    matrix[a][b] += of(m.drive, n.drive) * (sign(m) * sign(n));
                }
            }
        }
    }
    let found = small::solve_complex(&matrix, &side).ok_or_else(|| {
        ElectroError::NoWay(
            "nothing in a circuit sets its current: it has no resistance and no inductance".into(),
        )
    })?;
    let mut states = vec![CircuitState::default(); model.circuits.len()];
    for ((i, own), current) in loops.iter().zip(&found) {
        states[*i].current += *current;
        for m in *own {
            out[m.drive] = *current * sign(m);
        }
    }
    for (s, c) in states.iter_mut().zip(&model.circuits) {
        if s.current.norm_sqr() > 0.0 {
            s.impedance = c.voltage / s.current;
        }
    }
    Ok((out, states))
}

#[cfg(test)]
mod tests {
    use super::super::model::{AlternatingModel, Drive, DriveWay};
    use super::*;
    use crate::{ElectroMesh, Outside};

    const TURNING: f64 = std::f64::consts::TAU * 50.0;

    fn model(mesh: &ElectroMesh, coils: usize, circuit: Circuit) -> AlternatingModel<'_> {
        let drive = Drive {
            name: String::new(),
            current: c64::default(),
            way: DriveWay::Wound {
                turns: 1.0,
                density: Vec::new(),
                wire: None,
            },
        };
        AlternatingModel {
            mesh,
            materials: Vec::new(),
            conductivity: Vec::new(),
            sheets: Vec::new(),
            cores: Vec::new(),
            drives: vec![drive; coils],
            ends: Vec::new(),
            outside: Outside::open(1.0),
            frequency: 50.0,
            by_skin: Vec::new(),
            coats: Vec::new(),
            circuits: vec![circuit],
        }
    }

    fn near(a: c64, b: c64) {
        let off = (a - b).norm_sqr().sqrt() / b.norm_sqr().sqrt();
        assert!(off < 1e-6, "{a} instead of {b}");
    }

    /// 0.5 Ω and 2 mH behind 1.5 Ω at 10 V: 10 / (2 + j 0.6283).
    #[test]
    fn a_coil_behind_a_resistor() {
        let mesh = ElectroMesh::default();
        let circuit = Circuit {
            name: "C".into(),
            voltage: c64::new(10.0, 0.0),
            resistance: 1.5,
            inductance: 0.0,
            capacitance: None,
            beside: false,
            members: vec![Member {
                drive: 0,
                turned: false,
                steady: 0.5,
            }],
        };
        let m = model(&mesh, 1, circuit);
        let z = [vec![c64::new(0.0, 2e-3 * TURNING)]];
        let (i, state) = currents(&m, &z).unwrap();
        assert!((i[0].norm_sqr().sqrt() - 4.770_141).abs() < 1e-6);
        assert!((i[0].im.atan2(i[0].re).to_degrees() + 17.4406).abs() < 1e-4);
        assert!((0.5 * i[0].norm_sqr() - 11.377_12).abs() < 1e-5);
        near(state[0].impedance, c64::new(2.0, 0.628_318_5));
    }

    /// 0.5 and 0.2 Ω, 2 and 1 mH, 1.2 mH between them.
    #[test]
    fn two_coils_in_a_row_against_each_other_and_side_by_side() {
        let mesh = ElectroMesh::default();
        let l = |mh: f64| c64::new(0.0, 1e-3 * mh * TURNING);
        let z = [vec![l(2.0), l(1.2)], vec![l(1.2), l(1.0)]];
        let of = |beside, turned| {
            let member = |drive, turned, steady| Member {
                drive,
                turned,
                steady,
            };
            let circuit = Circuit {
                name: "C".into(),
                voltage: c64::new(1.0, 0.0),
                resistance: 0.0,
                inductance: 0.0,
                capacitance: None,
                beside,
                members: vec![member(0, false, 0.5), member(1, turned, 0.2)],
            };
            let m = model(&mesh, 2, circuit);
            assert_eq!(check(&m), Ok(()));
            currents(&m, &z).unwrap().1[0].impedance
        };
        near(of(false, false), c64::new(0.7, 1.696_460));
        near(of(false, true), c64::new(0.7, 0.188_496));
        near(of(true, false), c64::new(0.160_993_515, 0.360_566_823));
    }
}
