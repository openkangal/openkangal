// SPDX-License-Identifier: AGPL-3.0-or-later
//! The numbers of the connections of an analysis as parameters a study can
//! vary (docs/design/parameter-study.md, "Values of connections"): the
//! preload of a bolt, the throat of a weld, a friction, a stiffness. The
//! reference has the id of the connection in the place of a feature's, and
//! the name of the number as its path.

use super::connections::{Behaviour, Start};
use super::fastener_values::{Motion, WeldForm};
use super::{Analysis, Connection, ItemId};
use crate::doc::FeatureId;
use crate::params::{ParamKind, ParamRef, ParamRow};

const ALONG: [&str; 3] = [
    "Stiffness X (N/mm)",
    "Stiffness Y (N/mm)",
    "Stiffness Z (N/mm)",
];
const ABOUT: [&str; 3] = [
    "Stiffness about X (N\u{b7}m/rad)",
    "Stiffness about Y (N\u{b7}m/rad)",
    "Stiffness about Z (N\u{b7}m/rad)",
];
/// Of a joint: along its axis and the two directions beside it, then about
/// them.
const DRIVEN: [&str; 6] = [
    "Move along axis",
    "Move along 2nd",
    "Move along 3rd",
    "Turn about axis",
    "Turn about 2nd",
    "Turn about 3rd",
];
const ELASTIC: [&str; 6] = [
    "Stiffness along axis (N/mm)",
    "Stiffness along 2nd (N/mm)",
    "Stiffness along 3rd (N/mm)",
    "Stiffness about axis (N\u{b7}m/rad)",
    "Stiffness about 2nd (N\u{b7}m/rad)",
    "Stiffness about 3rd (N\u{b7}m/rad)",
];

type Number<'a> = (&'static str, ParamKind, &'a mut f64);

/// The numbers of `c` that are given; one left to the program is none.
fn numbers(c: &mut Connection) -> Vec<Number<'_>> {
    use ParamKind::{Angle, Length, Real};
    let mut out: Vec<Number> = match &mut c.behaviour {
        Behaviour::Friction(mu) => vec![("Friction", Real, mu)],
        Behaviour::Bolt(b) => {
            let preload = b.preload.as_mut().map(|v| ("Preload (N)", Real, v));
            let shank = b.diameter.as_mut().map(|v| ("Diameter", Length, v));
            let head = b.head.as_mut().map(|v| ("Head diameter", Length, v));
            preload.into_iter().chain(shank).chain(head).collect()
        }
        Behaviour::Spring(s) => {
            let along = ALONG.into_iter().zip(&mut s.stiffness);
            let all = along.chain(ABOUT.into_iter().zip(&mut s.turning));
            let given = all.filter(|(_, v)| **v != 0.0);
            given.map(|(name, v)| (name, Real, v)).collect()
        }
        Behaviour::Weld(w) => match &mut w.form {
            WeldForm::Fillet { throat } => vec![("Throat", Length, throat)],
            WeldForm::Butt { throat } => {
                let own = throat.as_mut().map(|v| ("Throat", Length, v));
                own.into_iter().collect()
            }
            WeldForm::Spots {
                diameter,
                pitch,
                inset,
            } => {
                let mut own = vec![("Pitch", Length, pitch), ("Inset", Length, inset)];
                own.extend(diameter.as_mut().map(|v| ("Spot diameter", Length, v)));
                own
            }
        },
        Behaviour::Glued(g) => vec![
            ("Glue thickness", Length, &mut g.thickness),
            ("Glue modulus (MPa)", Real, &mut g.young),
        ],
        Behaviour::Joint(j) => {
            let mut own: Vec<Number> = Vec::new();
            for (i, motion) in j.motions.iter_mut().enumerate() {
                match motion {
                    Motion::Driven(by) => {
                        let kind = if i < 3 { Length } else { Angle };
                        own.push((DRIVEN[i], kind, by));
                    }
                    Motion::Elastic(k) => own.push((ELASTIC[i], Real, k)),
                    Motion::Free | Motion::Held => {}
                }
            }
            own
        }
        Behaviour::Strut(s) => vec![
            ("Stiffness (N/mm)", Real, &mut s.stiffness),
            ("Tension (N)", Real, &mut s.tension),
            ("Damping (N\u{b7}s/mm)", Real, &mut s.damping),
        ],
        Behaviour::Bonded | Behaviour::Sliding | Behaviour::Touching | Behaviour::Rough => {
            Vec::new()
        }
    };
    if let Start::Gap(gap) = &mut c.start {
        out.push(("Gap", Length, gap));
    }
    out
}

impl Analysis {
    /// The numbers of its connections in use. Those alike with the same
    /// value are one, under the first of them.
    pub fn connection_numbers(&self) -> Vec<ParamRow> {
        let mut out: Vec<ParamRow> = Vec::new();
        let mut known: Vec<(ItemId, &'static str, f64)> = Vec::new();
        for c in self.connections.iter().filter(|c| c.on) {
            for (path, kind, value) in numbers(&mut c.clone()) {
                if let Some(family) = c.alike {
                    let one = (family, path, *value);
                    if known.contains(&one) {
                        continue;
                    }
                    known.push(one);
                }
                out.push(ParamRow {
                    target: ParamRef::feature(FeatureId(c.id), path),
                    name: format!("{}\\{path}", c.name),
                    kind,
                    value: *value,
                    text: String::new(),
                    relation: None,
                    user: false,
                    known: true,
                });
            }
        }
        out
    }

    /// What `number`, one of [`Analysis::connection_numbers`], is now.
    pub fn connection_number(&self, number: &ParamRef) -> Option<f64> {
        let ParamRef::Feature { feature, path } = number else {
            return None;
        };
        let mut own = self.connection(feature.0)?.clone();
        let found = numbers(&mut own).into_iter().find(|n| n.0 == path)?;
        Some(*found.2)
    }

    /// Gives `number` a value, in the connections alike too that have the
    /// value it had. False, and nothing changed: there is no such number, or
    /// it cannot be that.
    pub fn set_connection_number(&mut self, number: &ParamRef, value: f64) -> bool {
        let ParamRef::Feature { feature, path } = number else {
            return false;
        };
        let Some(old) = self.connection_number(number) else {
            return false;
        };
        let alike = self.alike_to(feature.0);
        let mut next = self.connections.clone();
        for c in next.iter_mut().filter(|c| alike.contains(&c.id)) {
            for (own, _, v) in numbers(c) {
                if own == path && *v == old {
                    *v = value;
                }
            }
            let endless = matches!(c.start, Start::Gap(gap) if !gap.is_finite());
            if endless || !c.behaviour.is_usable() {
                return false;
            }
        }
        self.connections = next;
        true
    }
}

#[cfg(test)]
#[path = "connection_numbers_tests.rs"]
mod tests;
