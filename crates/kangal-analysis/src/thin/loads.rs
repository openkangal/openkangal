// SPDX-License-Identifier: AGPL-3.0-or-later
//! Loads on faces of a thin part as loads of its shell.

use super::faces::{Faces, OnFace, Rim};
use super::{bearing, Wall};
use crate::frequency::TONNE_PER_MM3;
use crate::{Action, AnalysisError, Load};
use glam::{DMat3, DVec3};
use kangal_geom::brep::FaceId;
use kangal_shell::{Load as Own, Model, Place};

pub(super) fn refuse(words: &str) -> AnalysisError {
    AnalysisError::Condition(words.into())
}

/// A pull per area on the ends of walls, as it is at a place, over their
/// thickness.
pub(super) fn on_rims(faces: &Faces, rims: &[Rim], of: impl Fn(u32) -> DVec3, out: &mut Vec<Own>) {
    for r in rims {
        let force = r.ends.map(|p| of(p) * r.thickness);
        out.push(Own::OnEdge {
            shell: r.shell,
            ends: r.ends,
            force,
        });
        if r.offset == 0.0 {
            continue;
        }
        // The pull is on the middle of the wall, which lies beside the points.
        let [a, b] = r.ends.map(|p| faces.middle.points[p as usize]);
        let arm = faces.up(r.shell) * (r.offset * a.distance(b) / 6.0);
        let shares = [force[0] * 2.0 + force[1], force[0] + force[1] * 2.0];
        out.extend((0..2).map(|k| Own::Force {
            place: Place::Point(r.ends[k]),
            force: DVec3::ZERO,
            moment: arm.cross(shares[k]),
        }));
    }
}

/// The loads, and what heat does to the layers of the model.
pub(super) fn add(
    model: &mut Model,
    faces: &Faces,
    wall: &Wall,
    loads: &[Load],
) -> Result<Vec<Own>, AnalysisError> {
    let mut out = Vec::new();
    let free = |l: &kangal_shell::Layers| l.layers.iter().any(|l| l.free != [0.0; 3]);
    let mut warmed = wall.is_layered() && model.layers.iter().any(free);
    for load in loads {
        if !load.action.is_usable() {
            return Err(AnalysisError::BadInput("the value of a load"));
        }
        match load.action {
            Action::Pressure(p) => pressure(faces, &load.faces, |_| p, &mut out)?,
            Action::NormalForce(f) => {
                let whole = area(faces, &load.faces)?;
                pressure(faces, &load.faces, |_| f / whole, &mut out)?;
            }
            Action::Along { .. } => {
                return Err(AnalysisError::Condition(
                    "a pressure in a direction does not act on walls yet: take a force, or a \
                     pressure square to them"
                        .into(),
                ))
            }
            Action::Liquid {
                surface,
                down,
                density,
                pull,
            } => {
                let down = down.normalize();
                let weight = density * TONNE_PER_MM3 * pull;
                let under = |x: DVec3| weight * (x - surface).dot(down).max(0.0);
                pressure(faces, &load.faces, under, &mut out)?;
            }
            Action::Force(f) => {
                let whole = area(faces, &load.faces)?;
                for &face in &load.faces {
                    match faces.on(face)? {
                        OnFace::Side(shells) => {
                            out.extend(shells.into_iter().map(|(shell, _)| Own::OnShell {
                                shell,
                                force: f / whole,
                            }))
                        }
                        OnFace::End(rims) => on_rims(faces, &rims, |_| f / whole, &mut out),
                    }
                }
            }
            Action::Remote {
                force: f,
                moment,
                at,
                ..
            } => remote(faces, &load.faces, f, moment, at, &mut out)?,
            Action::Bearing {
                force,
                point,
                direction,
            } => bearing::add(faces, &load.faces, force, point, direction, &mut out)?,
            Action::Gravity { pull, density } => {
                weigh(model, faces, wall, density, |_| pull, &mut out)
            }
            Action::Spin {
                point,
                direction,
                speed,
                spin_up,
                density,
            } => {
                let axis = direction.normalize();
                let pull = |x: DVec3| {
                    let arm = (x - point) - axis * (x - point).dot(axis);
                    arm * (speed * speed) - axis.cross(arm) * spin_up
                };
                weigh(model, faces, wall, density, pull, &mut out);
            }
            Action::Heat { rise, expansion } => {
                warm(model, wall, rise, expansion)?;
                warmed = true;
            }
        }
    }
    if warmed {
        out.push(Own::Free(1.0));
    }
    Ok(out)
}

/// Lets the layers grow with the heat; those of a laminate as they are made, not
/// by `expansion`.
fn warm(model: &mut Model, wall: &Wall, rise: f64, expansion: f64) -> Result<(), AnalysisError> {
    let own: Vec<&[[f64; 2]]> = match wall {
        Wall::Even { .. } => Vec::new(),
        Wall::Layered { heat, .. } => vec![heat.as_slice()],
        Wall::Laid { heat, .. } => heat.iter().map(Vec::as_slice).collect(),
    };
    for (n, set) in model.layers.iter_mut().enumerate() {
        let known = own.get(n).copied().unwrap_or_default();
        if wall.is_layered() && known.len() != set.layers.len() {
            return Err(refuse(
                "the laminate does not say how much its layers grow with heat",
            ));
        }
        for (k, layer) in set.layers.iter_mut().enumerate() {
            let by = known.get(k).copied().unwrap_or([expansion; 2]);
            (0..2).for_each(|i| layer.free[i] += rise * by[i]);
        }
    }
    Ok(())
}

/// Of all faces together, mm².
fn area(faces: &Faces, all: &[FaceId]) -> Result<f64, AnalysisError> {
    let mut sum = 0.0;
    for &face in all {
        sum += faces.on(face)?.area(faces);
    }
    if sum > 0.0 {
        Ok(sum)
    } else {
        Err(AnalysisError::BadInput("a load has no face"))
    }
}

/// `of` a place, positive into the part.
fn pressure(
    faces: &Faces,
    all: &[FaceId],
    of: impl Fn(DVec3) -> f64,
    out: &mut Vec<Own>,
) -> Result<(), AnalysisError> {
    for &face in all {
        match faces.on(face)? {
            OnFace::Side(shells) => {
                out.extend(shells.into_iter().map(|(shell, is_top)| {
                    let p = of(faces.centre(shell));
                    // Positive on the lower side pushes up.
                    Own::Pressure {
                        shell,
                        pressure: if is_top { -p } else { p },
                    }
                }));
            }
            OnFace::End(rims) => {
                let at = |p: u32| faces.middle.points[p as usize];
                on_rims(faces, &rims, |p| faces.normal(face, p) * -of(at(p)), out);
            }
        }
    }
    Ok(())
}

/// A force and a moment at a point as a pull on the faces that is even for the
/// force and grows with the way from their middle for the moment, as if a stiff
/// body turned on them.
fn remote(
    faces: &Faces,
    all: &[FaceId],
    f: DVec3,
    moment: DVec3,
    at: Option<DVec3>,
    out: &mut Vec<Own>,
) -> Result<(), AnalysisError> {
    let whole = area(faces, all)?;
    let place = |p: u32| faces.middle.points[p as usize];
    let (mut shells, mut rims) = (Vec::new(), Vec::new());
    for &face in all {
        match faces.on(face)? {
            OnFace::Side(own) => shells.extend(own.into_iter().map(|s| s.0)),
            OnFace::End(own) => rims.extend(own),
        }
    }
    // Places with their area, so that sums over a rim are exact for squares.
    let mut spots: Vec<(DVec3, f64)> = Vec::new();
    spots.extend(shells.iter().map(|n| (faces.centre(*n), faces.area(*n))));
    for r in &rims {
        let [a, b] = r.ends.map(place);
        let own = a.distance(b) * r.thickness / 6.0;
        spots.extend([(a, own), (0.5 * (a + b), 4.0 * own), (b, own)]);
    }
    let middle: DVec3 = spots.iter().map(|(x, a)| *x * (a / whole)).sum();
    let moment = moment + (at.unwrap_or(middle) - middle).cross(f);
    // How much moment a turn about each axis takes.
    let around = |v: DVec3| DMat3::from_cols(v * v.x, v * v.y, v * v.z);
    let mut resist = DMat3::ZERO;
    for (x, a) in &spots {
        let r = *x - middle;
        resist += (DMat3::from_diagonal(DVec3::splat(r.length_squared())) - around(r)) * *a;
    }
    // Over the thickness of a rim the pull goes from one side to the other.
    let through = |r: &Rim| {
        let [a, b] = r.ends;
        let up = faces.normals[a as usize] + faces.normals[b as usize];
        let up = up.normalize_or_zero();
        let area = place(a).distance(place(b)) * r.thickness;
        (DMat3::IDENTITY - around(up)) * (area * r.thickness * r.thickness / 12.0)
    };
    for r in &rims {
        resist += through(r);
    }
    let size = resist.x_axis.x + resist.y_axis.y + resist.z_axis.z;
    let turn = if moment.length() <= 1e-12 * f.length() * size.sqrt() {
        DVec3::ZERO
    } else if resist.determinant() > 1e-18 * size.powi(3) {
        resist.inverse() * moment
    } else {
        return Err(refuse(
            "the faces of a remote load are too narrow for its moment: add a face beside them",
        ));
    };
    let pull = |x: DVec3| f / whole + turn.cross(x - middle);
    for shell in shells {
        out.push(Own::OnShell {
            shell,
            force: pull(faces.centre(shell)),
        });
    }
    on_rims(faces, &rims, |p| pull(place(p)), out);
    for r in &rims {
        let half = through(r) * turn * 0.5;
        out.extend(r.ends.map(|p| Own::Force {
            place: Place::Point(p),
            force: DVec3::ZERO,
            moment: half,
        }));
    }
    Ok(())
}

/// Every mass pulled with an acceleration, mm/s²; `density` in kg/m³, that of
/// layers is their own.
fn weigh(
    model: &Model,
    faces: &Faces,
    wall: &Wall,
    density: f64,
    pull: impl Fn(DVec3) -> DVec3,
    out: &mut Vec<Own>,
) {
    for (n, shell) in model.shells.iter().enumerate() {
        let own = &model.layers[shell.layers];
        let mass = match wall {
            Wall::Even { .. } => density * TONNE_PER_MM3 * own.thickness(),
            Wall::Layered { .. } | Wall::Laid { .. } => own.masses()[0],
        };
        out.push(Own::OnShell {
            shell: n,
            force: pull(faces.centre(n)) * mass,
        });
    }
}
