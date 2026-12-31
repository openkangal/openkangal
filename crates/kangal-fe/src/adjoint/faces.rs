// SPDX-License-Identifier: AGPL-3.0-or-later
//! The terms of the loads on faces. They go with the faces: a pressure turns
//! and grows with them, a total force is spread over the area they have.

use super::{FaceLoad, Push, State};
use crate::conditions::quadrature::{FaceNodes, Stretched};
use crate::conditions::vector::{add as plus, cross, dot, norm, scale, sub, V3};
use crate::conditions::ConditionError;

/// What a load does at a point of a face.
struct Point {
    /// The work of the load on `w` for the area vector `area`.
    work: f64,
    /// How it changes with the area vector, and with the place.
    by_area: V3,
    by_place: V3,
}

/// `v` with the length 1. Where a face has no area there is no way to go: 0.
fn unit(v: V3) -> V3 {
    let size = norm(v);
    // What is no number stays none.
    match size == 0.0 {
        true => [0.0; 3],
        false => scale(v, 1.0 / size),
    }
}

fn point(push: Push, w: V3, x: V3, area: V3) -> Point {
    match push {
        Push::Pressure(p) => Point {
            work: -p * dot(w, area),
            by_area: scale(w, -p),
            by_place: [0.0; 3],
        },
        // For 1 MPa; `add` brings the sum to what it is.
        Push::Total(_) => point(Push::Pressure(1.0), w, x, area),
        Push::Force(f) => {
            let along = dot(f, w);
            Point {
                work: along * norm(area),
                by_area: scale(unit(area), along),
                by_place: [0.0; 3],
            }
        }
        Push::Liquid {
            surface,
            down,
            weight,
        } => {
            let depth = dot(sub(x, surface), down);
            if depth <= 0.0 {
                return Point {
                    work: 0.0,
                    by_area: [0.0; 3],
                    by_place: [0.0; 3],
                };
            }
            Point {
                by_place: scale(down, -weight * dot(w, area)),
                ..point(Push::Pressure(weight * depth), w, x, area)
            }
        }
    }
}

/// Adds the slopes of `by_area` and `by_place` at a point to the nodes.
fn push_down(at: &Stretched, face: &FaceNodes, by_area: V3, by_place: V3, out: &mut [V3]) {
    // The area vector is `along0 x along1`.
    let first = cross(at.along[1], by_area);
    let second = cross(by_area, at.along[0]);
    for (i, &n) in face.ids().iter().enumerate() {
        let turned = plus(scale(first, at.dn[i][0]), scale(second, at.dn[i][1]));
        let to = &mut out[n as usize];
        *to = plus(*to, plus(turned, scale(by_place, at.n[i])));
    }
}

fn value(face: &FaceNodes, at: &Stretched, w: &[f64]) -> V3 {
    let mut out = [0.0; 3];
    for (i, &n) in face.ids().iter().enumerate() {
        let from = 3 * n as usize;
        out = plus(out, scale([w[from], w[from + 1], w[from + 2]], at.n[i]));
    }
    out
}

fn add_one(
    state: &State,
    load: &FaceLoad,
    w: &[f64],
    out: &mut [V3],
) -> Result<(), ConditionError> {
    let faces = load.sides.iter().map(|s| FaceNodes::new(state.mesh, *s));
    let faces: Vec<FaceNodes> = faces.collect::<Result<_, _>>()?;
    // A sum that stays needs the area and the work of all of it first.
    let (mut area, mut work) = (0.0, 0.0);
    let spreads = matches!(load.push, Push::Total(_) | Push::Force(_));
    if spreads {
        for f in &faces {
            f.visit(|at, weight| {
                let own = cross(at.along[0], at.along[1]);
                area += weight * norm(own);
                work += weight * point(load.push, value(f, at, w), at.x, own).work;
            });
        }
        if !(area > 0.0 && area.is_finite()) {
            return Err(ConditionError::Empty("faces"));
        }
    }
    let share = match load.push {
        Push::Total(force) => force / area,
        Push::Force(_) => 1.0 / area,
        Push::Pressure(_) | Push::Liquid { .. } => 1.0,
    };
    for f in &faces {
        f.visit(|at, weight| {
            let own = cross(at.along[0], at.along[1]);
            let p = point(load.push, value(f, at, w), at.x, own);
            let mut by_area = p.by_area;
            if spreads {
                // More area, less on each mm² of it.
                by_area = plus(by_area, scale(unit(own), -work / area));
            }
            let by = |v: V3| scale(v, share * weight);
            push_down(at, f, by(by_area), by(p.by_place), out);
        });
    }
    Ok(())
}

pub(super) fn add(state: &State, w: &[f64], out: &mut [V3]) -> Result<(), ConditionError> {
    let mut all = state.acting.faces.iter();
    all.try_for_each(|load| add_one(state, load, w, out))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A face drawn together to a line has no area: it adds nothing, and not
    /// something that is no number.
    #[test]
    fn a_face_without_area_adds_nothing() {
        let w = [1.0, 2.0, 3.0];
        for push in [
            Push::Force([1.0, 0.0, 0.0]),
            Push::Total(5.0),
            Push::Pressure(5.0),
        ] {
            let p = point(push, w, [0.0; 3], [0.0; 3]);
            assert_eq!(p.work, 0.0);
            assert!(p.by_area.iter().chain(&p.by_place).all(|v| v.is_finite()));
        }
        assert_eq!(unit([0.0; 3]), [0.0; 3]);
        assert_eq!(unit([0.0, -2.0, 0.0]), [0.0, -1.0, 0.0]);
        assert!(unit([f64::NAN, 0.0, 0.0])[0].is_nan());
    }
}
