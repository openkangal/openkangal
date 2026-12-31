// SPDX-License-Identifier: AGPL-3.0-or-later
//! Coils and conductors joined to a source of voltage, with parts outside of
//! the drawing (docs/design/electro.md, "Coils in circuits").

use super::alternating::{AlternatingCase, Driven};
use super::conductors::refused;
use super::magnetic::{MagneticCase, MagneticGives};
use super::windings::Currents;
use crate::structure::BodyFace;
use crate::AnalysisError;
use kangal_electro::magnetic::{AlternatingState, Circuit, Member};
use kangal_linsolve::c64;
use std::f64::consts::TAU;

#[derive(Clone, Debug, PartialEq)]
pub struct CircuitCase {
    pub name: String,
    /// Faces of the bodies whose currents it gives.
    pub on: Vec<BodyFace>,
    /// V, effective where it alternates.
    pub voltage: f64,
    /// Degrees by which the voltage runs ahead.
    pub ahead: f64,
    /// Ω, H and F outside of the drawing, in a row with the source.
    pub resistance: f64,
    pub inductance: f64,
    pub capacitance: Option<f64>,
    /// All side by side, else all in a row.
    pub beside: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct CircuitResult {
    pub name: String,
    /// V and A of the source, effective.
    pub voltage: f64,
    pub current: f64,
    /// Degrees by which the current runs ahead of the voltage.
    pub ahead: f64,
    /// W, that the source gives.
    pub power: f64,
    /// Hz, at which the coils and the capacitor swing together.
    pub resonance: Option<f64>,
}

/// The sources of `case` that `c` gives a current: one for each of its bodies.
fn sources(case: &MagneticCase, c: &CircuitCase) -> Result<Vec<usize>, AnalysisError> {
    let mut out = Vec::new();
    for on in &c.on {
        let own = |i: &usize| {
            let s = &case.sources[*i];
            let gives = matches!(s.gives, MagneticGives::Coil { .. } | MagneticGives::In(_));
            gives && s.on.iter().any(|f| f.body == on.body)
        };
        let found: Vec<usize> = (0..case.sources.len()).filter(own).collect();
        if found.is_empty() {
            let body = &case.bodies[on.body].name;
            let why = format!("{body} is no coil, and no current comes into it");
            return refused(&c.name, &why);
        }
        out.extend(found);
    }
    out.sort_unstable();
    out.dedup();
    match out.is_empty() {
        true => refused(&c.name, "it stands on no face"),
        false => Ok(out),
    }
}

const NO_WIRE: &str = "the resistance of one of its coils is not known: give its material a \
                       resistivity";

/// The circuits as the solver takes them. `named`: the drives of the model.
pub(super) fn swinging(
    case: &AlternatingCase,
    named: &[Driven],
) -> Result<Vec<Circuit>, AnalysisError> {
    let field = &case.field;
    let mut out = Vec::new();
    for c in &field.extra.circuits {
        let mut members = Vec::new();
        for source in sources(field, c)? {
            let Some(drive) = named.iter().position(|d| d.source == source) else {
                return refused(&c.name, "one of its coils has no way for a current");
            };
            let steady = match (&named[drive].wire, named[drive].steady) {
                // Of solid metal the field knows it.
                (None, _) => 0.0,
                (Some(_), Some(r)) => r,
                (Some(_), None) => return refused(&c.name, NO_WIRE),
            };
            members.push(Member {
                drive,
                turned: field.extra.turned.contains(&source),
                steady,
            });
        }
        let (sin, cos) = c.ahead.to_radians().sin_cos();
        out.push(Circuit {
            name: c.name.clone(),
            voltage: c64::new(c.voltage * cos, c.voltage * sin),
            resistance: c.resistance,
            inductance: c.inductance,
            capacitance: c.capacitance,
            beside: c.beside,
            members,
        });
    }
    Ok(out)
}

/// What the circuits of a solved field take.
pub(super) fn results(
    circuits: &[Circuit],
    state: &AlternatingState,
    frequency: f64,
) -> Vec<CircuitResult> {
    let turning = TAU * frequency;
    let one = |(c, s): (&Circuit, &kangal_electro::magnetic::CircuitState)| {
        let power = c.voltage * s.current.conj();
        // With the capacitor taken out again.
        let resonance = c.capacitance.and_then(|farad| {
            let coil = (s.impedance.im + 1.0 / (turning * farad)) / turning;
            (coil > 0.0).then(|| 1.0 / (TAU * (coil * farad).sqrt()))
        });
        CircuitResult {
            name: c.name.clone(),
            voltage: c.voltage.norm_sqr().sqrt(),
            current: s.current.norm_sqr().sqrt(),
            // Of the current against the voltage.
            ahead: (-power.im).atan2(power.re).to_degrees(),
            power: power.re,
            resonance,
        }
    };
    circuits.iter().zip(&state.circuits).map(one).collect()
}

/// Lets the steady currents of the circuits of `case` flow: only resistances
/// count.
pub(super) fn settle(case: &MagneticCase, all: &mut Currents) -> Result<(), AnalysisError> {
    let mut taken: Vec<usize> = Vec::new();
    for c in &case.extra.circuits {
        if c.capacitance.is_some() {
            return refused(&c.name, "a capacitor lets no steady current through");
        }
        let mut own = Vec::new();
        for source in sources(case, c)? {
            let Some(i) = all.sources.iter().position(|s| *s == source) else {
                return refused(&c.name, "one of its coils has no way for a current");
            };
            if taken.contains(&i) {
                return refused(&c.name, "one of its coils is in another circuit already");
            }
            taken.push(i);
            match all.resistance[i] {
                Some(r) => own.push((i, source, r)),
                None => return refused(&c.name, NO_WIRE),
            }
        }
        let inner: f64 = match c.beside {
            true => 1.0 / own.iter().map(|(.., r)| 1.0 / r).sum::<f64>(),
            false => own.iter().map(|(.., r)| r).sum(),
        };
        let whole = c.voltage / (c.resistance + inner);
        if !whole.is_finite() {
            return refused(&c.name, "it has no resistance that holds its current");
        }
        for (i, source, r) in own {
            let current = match c.beside {
                true => whole * inner / r,
                false => whole,
            };
            let turned = case.extra.turned.contains(&source);
            all.windings[i].current = if turned { -current } else { current };
        }
    }
    Ok(())
}
