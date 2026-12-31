// SPDX-License-Identifier: AGPL-3.0-or-later
//! Loads that change with time, and the work they do.

use crate::bodies::{Bodies, State};
use crate::skin::{of_side, Facet};
use crate::vec3::{add_to, dot, doubled, sub, V3};
use crate::{ImpactError, Load, Study};

enum Acting {
    /// `(node, force)` at the value 1.
    Forces(Vec<(u32, V3)>, usize),
    Pressure(Vec<(usize, usize, Vec<Facet>)>, f64, usize),
}

pub(crate) struct Loads {
    acting: Vec<Acting>,
    /// On every node now; empty without loads.
    now: Vec<V3>,
}

/// The triangles of a face with their outer side to the pressure. A wall has two
/// faces: 0 is the one from which its corners go round anticlockwise.
fn pressed(bodies: &Bodies, body: usize, (e, side): (u32, u8)) -> Option<Vec<Facet>> {
    let e = e as usize;
    if let Some(wall) = body.checked_sub(bodies.solids.len()) {
        let [a, b, c] = *bodies.sheets.get(wall)?.triangles.get(e)?;
        return match side {
            0 => Some(vec![[a, b, c]]),
            1 => Some(vec![[a, c, b]]),
            _ => None,
        };
    }
    let solid = bodies.solids.get(body)?;
    (solid.has_side((e as u32, side))).then(|| of_side(solid, e, side as usize))
}

impl Loads {
    pub fn new(study: &Study, bodies: &Bodies) -> Result<Loads, ImpactError> {
        let mut acting = Vec::with_capacity(study.loads.len());
        for load in &study.loads {
            let (Load::Forces { body, curve, .. } | Load::Pressure { body, curve, .. }) = load;
            let span = bodies.span(*body);
            let Some((first, nodes)) = span.filter(|_| *curve < study.curves.len()) else {
                return Err(ImpactError::Input(
                    "a load names a body or curve that is not there",
                ));
            };
            acting.push(match load {
                Load::Forces { values, .. } => {
                    if values.len() != 3 * nodes || !values.iter().all(|v| v.is_finite()) {
                        return Err(ImpactError::Input("a load needs a force for every node"));
                    }
                    let each = (first as u32..).zip(values.chunks_exact(3));
                    let own = each.map(|(n, f)| (n, [f[0], f[1], f[2]]));
                    Acting::Forces(own.filter(|f| f.1 != [0.0; 3]).collect(), *curve)
                }
                Load::Pressure { faces, value, .. } => {
                    if !value.is_finite() {
                        return Err(ImpactError::Input("a pressure is not a number"));
                    }
                    let own: Option<Vec<_>> = (faces.iter())
                        .map(|f| Some((*body, f.0 as usize, pressed(bodies, *body, *f)?)))
                        .collect();
                    let own = own.ok_or(ImpactError::Input(
                        "a pressure acts on a face that is not there",
                    ))?;
                    Acting::Pressure(own, *value, *curve)
                }
            });
        }
        let count = if acting.is_empty() {
            0
        } else {
            bodies.places.len()
        };
        Ok(Loads {
            acting,
            now: vec![[0.0; 3]; count],
        })
    }

    /// Adds the loads at `time`, at a jump those before it, to `force` and gives
    /// the work they did over the step that led here, `v` being the speeds in it.
    pub fn push(
        &mut self,
        study: &Study,
        bodies: &Bodies,
        state: &State,
        (time, step): (f64, f64),
        force: &mut [V3],
    ) -> f64 {
        if self.acting.is_empty() {
            return 0.0;
        }
        let now = self.at(bodies, state, &|c| study.curves[c].before(time));
        let before = std::mem::replace(&mut self.now, now);
        let mut work = 0.0;
        for ((now, before), (v, f)) in
            (self.now.iter().zip(&before)).zip(state.v.iter().zip(force.iter_mut()))
        {
            work += 0.5 * step * (dot(*now, *v) + dot(*before, *v));
            add_to(f, *now, 1.0);
        }
        work
    }

    /// What the loads that jump at `time` push more from then on, on every node;
    /// `None` when none does.
    pub fn jump(
        &mut self,
        study: &Study,
        bodies: &Bodies,
        state: &State,
        time: f64,
    ) -> Option<Vec<V3>> {
        let jumps = |acting: &Acting| {
            let (Acting::Forces(_, c) | Acting::Pressure(_, _, c)) = acting;
            study.curves[*c].jumps_at(time)
        };
        if !self.acting.iter().any(jumps) {
            return None;
        }
        let now = self.at(bodies, state, &|c| study.curves[c].at(time));
        let before = std::mem::replace(&mut self.now, now);
        let each = self.now.iter().zip(before);
        Some(each.map(|(now, before)| sub(*now, before)).collect())
    }

    /// The loads on every node, `value` that of a curve now.
    fn at(&self, bodies: &Bodies, state: &State, value: &dyn Fn(usize) -> f64) -> Vec<V3> {
        let mut out = vec![[0.0; 3]; bodies.places.len()];
        for acting in &self.acting {
            match acting {
                Acting::Forces(own, curve) => {
                    let value = value(*curve);
                    for (n, f) in own {
                        add_to(&mut out[*n as usize], *f, value);
                    }
                }
                Acting::Pressure(faces, one, curve) => {
                    let value = one * value(*curve);
                    for (b, e, facets) in faces {
                        // Those of walls do not break.
                        if state.cells.get(*b).is_some_and(|own| !own[*e].whole) {
                            continue;
                        }
                        for f in facets {
                            let area = doubled(f.map(|n| bodies.at(state, n as usize)));
                            for &n in f {
                                add_to(&mut out[n as usize], area, -value / 6.0);
                            }
                        }
                    }
                }
            }
        }
        out
    }
}
