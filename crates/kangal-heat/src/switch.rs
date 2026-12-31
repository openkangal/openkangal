// SPDX-License-Identifier: AGPL-3.0-or-later
//! Loads that follow a temperature felt somewhere: a thermostat that switches
//! them on and off, and a rule that gives their part by the temperature.
//! Design: `docs/design/heat.md`, "Regulated heat".

use crate::curve::Curve;
use crate::error::HeatError;
use crate::model::{Face, HeatModel};
use crate::surface::surface;
use crate::vec3::{cross, dot, sub};
use kangal_field::solid::{depth, functions, Solid};
use kangal_field::Mesh;
use std::cell::Cell;
use std::ops::Range;

/// What a regulation feels.
#[derive(Clone, Debug, PartialEq)]
pub enum Sensor {
    /// The temperature at a place in a body, mm.
    Point { body: usize, place: [f64; 3] },
    /// The mean over faces.
    Mean(Vec<Face>),
    /// The warmest place of these bodies.
    Highest(Vec<usize>),
}

/// On and off between two temperatures.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct OnOff {
    /// K; between them it stays as it was.
    pub low: f64,
    pub high: f64,
    /// On when it is too warm, as a fan; else on when it is too cold.
    pub cools: bool,
    /// The sensor follows its place with this time, s; 0: at once.
    pub lag: f64,
    /// So long after the limit is reached it switches, s.
    pub wait: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Rule {
    OnOff(OnOff),
    /// The part of the loads that acts, by the temperature felt, K; 0 or more.
    By(Curve),
}

/// Conditions and sources that act in part.
#[derive(Clone, Debug, PartialEq)]
pub struct Switch {
    pub name: String,
    pub feels: Sensor,
    pub rule: Rule,
    /// Their numbers in the model. A given temperature cannot be switched.
    pub conditions: Vec<usize>,
    pub sources: Vec<usize>,
}

/// How far outside a body a sensor may lie, in sizes of its element: a face
/// that is round is meshed with flat pieces.
const BESIDE: f64 = 0.2;

/// Where a temperature is read among the freedoms.
pub(crate) enum Felt {
    Weights(Vec<(u32, f64)>),
    Highest(Vec<Range<usize>>),
}

impl Felt {
    fn new(
        model: &HeatModel,
        offsets: &[usize],
        name: &str,
        feels: &Sensor,
    ) -> Result<Felt, HeatError> {
        match feels {
            Sensor::Highest(bodies) => {
                let of = |b: &usize| offsets[*b]..offsets[b + 1];
                Ok(Felt::Highest(bodies.iter().map(of).collect()))
            }
            Sensor::Mean(faces) => {
                let on = surface(&model.bodies, offsets, faces, None);
                let area: f64 = on.iter().map(|f| f.area()).sum();
                let mut out = Vec::new();
                for f in &on {
                    for p in &f.points {
                        let own = f.nodes().iter().zip(p.n);
                        out.extend(own.map(|(i, n)| (*i, n * p.area / area)));
                    }
                }
                Ok(Felt::Weights(out))
            }
            Sensor::Point { body, place } => {
                let found = nodes_at(&model.bodies[*body].mesh, *place).ok_or_else(|| {
                    let on = &model.bodies[*body].name;
                    HeatError::BadValue(format!("{name}: a sensor that lies outside {on}"))
                })?;
                let first = offsets[*body] as u32;
                let own = found.into_iter().map(|(i, w)| (i + first, w));
                Ok(Felt::Weights(own.collect()))
            }
        }
    }

    pub fn at(&self, t: &[f64]) -> f64 {
        match self {
            Felt::Weights(all) => all.iter().map(|(i, w)| w * t[*i as usize]).sum(),
            Felt::Highest(ranges) => {
                let all = ranges.iter().flat_map(|r| &t[r.clone()]);
                all.copied().fold(f64::MIN, kangal_field::larger)
            }
        }
    }
}

/// The nodes of the element at `place` with their shares in it. A place a
/// little outside belongs to the element it is least outside of.
fn nodes_at(mesh: &Mesh, place: [f64; 3]) -> Option<Vec<(u32, f64)>> {
    let mut best: Option<(f64, usize, [f64; 3])> = None;
    for (e, ty, conn) in mesh.elements() {
        let solid = Solid::of(mesh, ty, conn);
        // That of a tetrahedron by its corners, also far outside.
        let at = match ty.is_tet() {
            true => in_corners(&solid, place),
            false => solid.find(place),
        };
        let Some(at) = at else { continue };
        let inside = depth(ty, at);
        if best.is_none_or(|b| inside > b.0) {
            best = Some((inside, e, at));
        }
    }
    let (inside, e, at) = best?;
    let n = functions(mesh.element_type(e), at).n;
    (inside >= -BESIDE).then(|| mesh.element(e).iter().copied().zip(n).collect())
}

/// Where `place` lies in a tetrahedron with straight edges.
fn in_corners(tet: &Solid, place: [f64; 3]) -> Option<[f64; 3]> {
    let [a, b, c] = [1, 2, 3].map(|i| sub(tet.x[i], tet.x[0]));
    let p = sub(place, tet.x[0]);
    let whole = dot(a, cross(b, c));
    let at = [
        dot(p, cross(b, c)) / whole,
        dot(a, cross(p, c)) / whole,
        dot(a, cross(b, p)) / whole,
    ];
    at.iter().all(|v| v.is_finite()).then_some(at)
}

/// The switches on the meshes, and how much of its loads each lets act now.
#[derive(Default)]
pub(crate) struct Switches {
    pub felt: Vec<Felt>,
    parts: Vec<Cell<f64>>,
    /// The switches of each condition and each source.
    conditions: Vec<Vec<usize>>,
    sources: Vec<Vec<usize>>,
}

impl Switches {
    pub fn new(model: &HeatModel, offsets: &[usize]) -> Result<Switches, HeatError> {
        let of = |count: usize, own: &dyn Fn(&Switch) -> &[usize]| -> Vec<Vec<usize>> {
            let driven = |i: usize| {
                let all = model.switches.iter().enumerate();
                let on = all.filter(|(_, s)| own(s).contains(&i));
                on.map(|(k, _)| k).collect()
            };
            (0..count).map(driven).collect()
        };
        let felt = |s: &Switch| Felt::new(model, offsets, &s.name, &s.feels);
        Ok(Switches {
            felt: model.switches.iter().map(felt).collect::<Result<_, _>>()?,
            parts: model.switches.iter().map(|_| Cell::new(1.0)).collect(),
            conditions: of(model.conditions.len(), &|s| &s.conditions),
            sources: of(model.sources.len(), &|s| &s.sources),
        })
    }

    pub fn part(&self, switch: usize) -> f64 {
        self.parts[switch].get()
    }

    pub fn set(&self, switch: usize, part: f64) {
        self.parts[switch].set(part);
    }

    pub fn all(&self) -> Vec<f64> {
        self.parts.iter().map(Cell::get).collect()
    }

    pub fn set_all(&self, parts: &[f64]) {
        self.parts.iter().zip(parts).for_each(|(c, p)| c.set(*p));
    }

    /// The part of condition `c` that acts.
    pub fn of_condition(&self, c: usize) -> f64 {
        self.conditions[c].iter().map(|s| self.part(*s)).product()
    }

    pub fn of_source(&self, s: usize) -> f64 {
        self.sources[s].iter().map(|s| self.part(*s)).product()
    }

    pub fn drives(&self, c: usize) -> bool {
        !self.conditions[c].is_empty()
    }
}

impl Rule {
    /// The least and the most it lets act.
    pub(crate) fn reach(&self) -> [f64; 2] {
        match self {
            Rule::OnOff(_) => [0.0, 1.0],
            Rule::By(curve) => [curve.least(), curve.most()],
        }
    }

    /// What is missing of the part `part` when `felt` is felt: above zero, more
    /// has to act. On and off have no steady state; what is found then is the
    /// share of the time that keeps the middle between the limits.
    pub(crate) fn missing(&self, part: f64, felt: f64) -> f64 {
        match self {
            Rule::By(curve) => curve.at(felt) - part,
            Rule::OnOff(s) => {
                let off = (0.5 * (s.low + s.high) - felt) / (s.high - s.low);
                if s.cools {
                    -off
                } else {
                    off
                }
            }
        }
    }

    pub(crate) fn is_usable(&self) -> bool {
        match self {
            Rule::By(curve) => curve.least() >= 0.0,
            Rule::OnOff(s) => {
                let waits = [s.lag, s.wait];
                s.low >= 0.0
                    && s.high > s.low
                    && s.high.is_finite()
                    && waits.iter().all(|v| *v >= 0.0 && v.is_finite())
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kangal_field::generate::{box_mixed, linspace, Cell};

    /// The shares give a linear temperature back wherever the place lies, also
    /// a little outside, in every shape.
    #[test]
    fn a_sensor_lies_in_an_element_of_any_shape() {
        let cells = [Cell::Wedges, Cell::Brick, Cell::Joint, Cell::Tets];
        let across = linspace(0.0, 2.0, 2);
        let linear = box_mixed(&linspace(0.0, 4.0, 4), &across, &across, |[i, _, _]| {
            cells[i]
        });
        let warm = |p: [f64; 3]| 20.0 + 3.0 * p[0] - p[1] + 2.0 * p[2];
        for mesh in [linear.to_parabolic(), linear] {
            for x in [0.3, 1.4, 2.2, 3.7] {
                for place in [[x, 0.6, 1.3], [x, -0.05, 0.4]] {
                    let own = nodes_at(&mesh, place).expect("it lies in the box");
                    let each = own.iter().map(|(n, w)| w * warm(mesh.nodes[*n as usize]));
                    let got: f64 = each.sum();
                    assert!((got - warm(place)).abs() < 1e-9, "{place:?}: {got}");
                }
            }
            assert!(nodes_at(&mesh, [2.0, 5.0, 1.0]).is_none());
        }
    }
}
