// SPDX-License-Identifier: AGPL-3.0-or-later
//! Bodies that are stiffer in one element than in another, or have a stress in
//! them before any load. The stress is taken as the elastic strain that goes
//! with it: the law answers to that strain and the one of the motion together,
//! so yielding and creep see the whole stress. Design:
//! `docs/design/values-by-place.md`, "Nonlinear studies".

use super::element::Ask;
use super::forces::Sum;
use super::plastic::Memory;
use super::setup::Ready;
use super::solid::Solid;
use super::tensor::{deviator, M3, UNIT, V6};
use super::warming::FreeStrain;
use super::{Law, NonlinearError, Study};
use crate::element::von_mises;

/// How the elements of a body differ from its law.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Uneven {
    /// How many times as stiff each element is; empty: once. What it can carry
    /// before it yields stays.
    pub times: Vec<f64>,
    /// The stress in each element before any load, MPa, along the axes of the
    /// part: `xx yy zz yz xz xy`; empty: none.
    pub stress: Vec<[f64; 6]>,
}

impl Uneven {
    fn has_stress(&self) -> bool {
        self.stress.iter().flatten().any(|s| *s != 0.0)
    }

    /// Is it a body like any other?
    fn is_even(&self) -> bool {
        self.times.iter().all(|t| *t == 1.0) && !self.has_stress()
    }
}

/// How a place differs from the law of its body.
#[derive(Clone, Copy, Debug)]
pub(super) struct Here {
    pub times: f64,
    /// The strain without its mean part, with engineering shear, that goes with
    /// the stress before the loads.
    pub strain: V6,
}

impl Here {
    pub const PLAIN: Here = Here {
        times: 1.0,
        strain: [0.0; 6],
    };

    /// The strain of a motion with that of before.
    pub fn with(&self, strain: &V6) -> V6 {
        std::array::from_fn(|k| strain[k] + self.strain[k])
    }

    /// The same for a point that counts its strain from `start`: one that began anew
    /// (`renewed.rs`) has the strain of before in its start shape already.
    pub fn from(&self, start: &M3) -> Here {
        match *start == UNIT {
            true => *self,
            false => Here {
                times: self.times,
                ..Here::PLAIN
            },
        }
    }
}

/// The same made ready on the elements and pieces of a body.
pub(super) struct Unlike {
    elements: Vec<Here>,
    /// Of each piece that has one change of volume: how many times as stiff it
    /// is, and the strain in each direction that goes with its mean stress.
    pieces: Vec<[f64; 2]>,
    stressed: bool,
}

impl Solid {
    /// Takes over how the elements differ.
    pub fn differ(&mut self, by: &Uneven) {
        if by.is_even() {
            return;
        }
        let (shear, bulk) = (self.law.shear(), self.law.bulk());
        let times = |e: usize| by.times.get(e).copied().unwrap_or(1.0);
        let stress = |e: usize| by.stress.get(e).copied().unwrap_or_default();
        let here = |e: usize| {
            let (times, s) = (times(e), deviator(&stress(e)));
            let strain = |k: usize| s[k] / (if k < 3 { 2.0 } else { 1.0 } * shear * times);
            Here {
                times,
                strain: std::array::from_fn(strain),
            }
        };
        let elements = (0..self.elements()).map(here).collect();
        let over = |of: &dyn Fn(usize) -> f64| {
            let elements = 0..self.elements();
            let own: Vec<f64> = elements
                .flat_map(|e| self.of_points[self.points(e)].iter().map(move |v| (e, v)))
                .map(|(e, v)| v * of(e))
                .collect();
            self.shared(&own)
        };
        let stiff = over(&times);
        let mean = over(&|e| stress(e)[..3].iter().sum::<f64>() / 3.0);
        let piece = |((t, m), v): ((f64, f64), &f64)| match *v > 0.0 && t > 0.0 {
            true => [t / v, m / (3.0 * bulk * t)],
            // Nodes without elements.
            false => [1.0, 0.0],
        };
        let pieces = stiff.into_iter().zip(mean).zip(&self.volumes).map(piece);
        self.unlike = Some(Unlike {
            elements,
            pieces: pieces.collect(),
            stressed: by.has_stress(),
        });
    }

    /// What is special at element `e`.
    pub fn here(&self, e: usize) -> Here {
        self.unlike.as_ref().map_or(Here::PLAIN, |u| u.elements[e])
    }

    /// How many times as stiff against a change of volume piece `i` is, and the
    /// strain in each direction it has before any load.
    pub fn special(&self, i: usize) -> [f64; 2] {
        self.unlike.as_ref().map_or([1.0, 0.0], |u| u.pieces[i])
    }

    fn is_stressed(&self) -> bool {
        self.unlike.as_ref().is_some_and(|u| u.stressed)
    }
}

/// What a study begins with when bodies have stress in them.
pub(super) struct AtRest {
    /// The forces of the elements on all freedoms.
    pub inner: Vec<f64>,
    pub heat: Vec<Vec<f64>>,
    pub energy: f64,
}

impl Ready<'_> {
    /// `None` when no body has stress before the loads.
    pub fn at_rest(&self) -> Option<AtRest> {
        if !self.solids.iter().any(Solid::is_stressed) {
            return None;
        }
        let equations = self.equations();
        let still = vec![0.0; self.layout.freedoms()];
        let large = self.study.large;
        let ask = Ask {
            large,
            stiffness: false,
            stressed: false,
            hours: 0.0,
        };
        let mut sum = Sum::new(self, &equations, still.len(), None);
        let mut heat = vec![Vec::new(); self.solids.len()];
        for (solid, heat) in self.solids.iter().zip(&mut heat) {
            if !solid.is_stressed() || solid.asleep {
                continue;
            }
            let swelling = solid.swell(&still, &FreeStrain::default(), large);
            let Ok(swelling) = swelling else { continue };
            heat.clone_from(&swelling.heat);
            let new = vec![Memory::NEW; solid.of_points.len()];
            sum.add_solid(solid, &still, swelling, &new, ask);
        }
        Some(AtRest {
            inner: sum.out.inner,
            heat,
            energy: sum.out.energies.elastic,
        })
    }
}

/// Refuses what cannot be computed.
pub(super) fn check(study: &Study) -> Result<(), NonlinearError> {
    if study.uneven.is_empty() {
        return Ok(());
    }
    if study.uneven.len() != study.laws.len() {
        return Err(NonlinearError::Input(
            "what differs in a body is not given for all of them",
        ));
    }
    let bodies = study.model.bodies.iter().enumerate();
    for (((b, body), law), by) in bodies.zip(&study.laws).zip(&study.uneven) {
        let comes = study.there.iter().any(|t| t.bodies.get(b) == Some(&false));
        let what = unusable(by, law, body.mesh.element_count(), comes);
        if let Some(what) = what {
            return Err(NonlinearError::Material {
                body: body.name.clone(),
                what,
            });
        }
    }
    Ok(())
}

/// Why a body cannot differ so, in words.
fn unusable(by: &Uneven, law: &Law, elements: usize, comes: bool) -> Option<&'static str> {
    let fits = |n: usize| n == 0 || n == elements;
    if !fits(by.times.len()) || !fits(by.stress.len()) {
        return Some("what differs from place to place is of another mesh");
    }
    if !by.times.iter().all(|t| *t > 0.0 && t.is_finite()) {
        return Some("how many times as stiff it is has to be above 0 everywhere");
    }
    if !by.stress.iter().flatten().all(|s| s.is_finite()) {
        return Some("the stress in it before the loads is not a number");
    }
    if by.is_even() {
        return None;
    }
    if matches!(law.at_once(), Law::Rubber { .. } | Law::Own(_)) {
        return Some(
            "rubber and materials with a law of their own are the same everywhere and without \
             stress before the loads",
        );
    }
    if !by.has_stress() {
        return None;
    }
    if law.relaxation().is_some() {
        return Some("a stress before the loads does not go with one that relaxes");
    }
    if comes {
        return Some("a body with a stress before the loads cannot come or go in a step");
    }
    let yields = law.hardening().map(|h| h.points[0][1]);
    let most = by
        .stress
        .iter()
        .map(von_mises)
        .fold(0.0, kangal_field::larger);
    if yields.is_some_and(|y| most > y) {
        return Some("the stress in it before the loads is above the one at which it yields");
    }
    None
}

#[cfg(test)]
#[path = "uneven_tests.rs"]
mod tests;
