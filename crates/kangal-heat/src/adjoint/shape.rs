// SPDX-License-Identifier: AGPL-3.0-or-later
//! `w · R` with temperatures and `w` held at the nodes, and the nodes moved.
//!
//! Moving node `a` with the gradient `g` of its shape function changes the
//! volume by `g`, a gradient `h` of what the nodes hold by `-(h · way) g`,
//! and the area of a face by the part of `g` along it.

use crate::curve::Moment;
use crate::error::HeatError;
use crate::steady::BEGINNING;
use crate::system::System;
use crate::vec3::{add, dot, norm, times, V3};
use kangal_field::tet::{on_face, Tet, TRIANGLE};
use kangal_field::Bary;

const NOW: Moment = BEGINNING;

/// A field of the nodes at a point of an element: its value and gradient.
fn read(conn: &[u32], values: &[f64], n: &[f64; 10], g: &[V3; 10]) -> (f64, V3) {
    let (mut value, mut slope) = (0.0, [0.0; 3]);
    for (a, i) in conn.iter().enumerate() {
        value += n[a] * values[*i as usize];
        add(&mut slope, values[*i as usize], g[a]);
    }
    (value, slope)
}

pub(super) fn by_place(system: &System, t: &[f64], w: &[f64]) -> Result<Vec<V3>, HeatError> {
    let mut out = vec![[0.0; 3]; system.size()];
    conducted(system, t, w, &mut out)?;
    made(system, w, &mut out)?;
    for c in 0..system.surfaces.len() {
        on_faces(system, c, t, w, &mut out)?;
    }
    Ok(out)
}

fn flat(system: &System, element: usize) -> HeatError {
    HeatError::BadElement {
        body: system.model.bodies[0].name.clone(),
        element,
    }
}

fn conducted(system: &System, t: &[f64], w: &[f64], out: &mut [V3]) -> Result<(), HeatError> {
    let body = &system.model.bodies[0];
    let law = &body.material.conductivity;
    let block = &body.mesh.blocks[0];
    for e in 0..block.len() {
        let (tet, conn) = (Tet::of(&body.mesh, e), block.element(e));
        for (l, weight) in law.rule(&tet) {
            let p = tet.at(l).ok_or_else(|| flat(system, e))?;
            let (warm, slope) = read(conn, t, &p.n, &p.gradient);
            let (_, own) = read(conn, w, &p.n, &p.gradient);
            // The matrix of the material is symmetric.
            let k = law.tensor(warm, tet.place(l));
            let (flux, other) = (times(&k, slope), times(&k, own));
            let dv = weight * p.volume;
            for (i, g) in conn.iter().zip(p.gradient) {
                let to = &mut out[*i as usize];
                add(to, -dv * dot(flux, own), g);
                add(to, dv * dot(flux, g), own);
                add(to, dv * dot(other, g), slope);
            }
        }
    }
    Ok(())
}

/// Heat made in the body: that per volume grows with it, a total one is
/// spread thinner.
fn made(system: &System, w: &[f64], out: &mut [V3]) -> Result<(), HeatError> {
    use crate::Strength;
    let body = &system.model.bodies[0];
    let volume = system.volumes[0];
    let (mut dense, mut total) = (0.0, 0.0);
    for s in &system.model.sources {
        match &s.strength {
            Strength::PerVolume(q) => dense += q.at(NOW),
            Strength::Total(q) => total += q.at(NOW),
            // Refused before.
            Strength::AtNodes(_) | Strength::ByTemperature(_) => {}
        }
    }
    if dense == 0.0 && total == 0.0 {
        return Ok(());
    }
    let whole: f64 = w.iter().zip(&system.shares).map(|(w, v)| w * v).sum();
    let mean = whole / volume;
    let block = &body.mesh.blocks[0];
    for e in 0..block.len() {
        let (tet, conn) = (Tet::of(&body.mesh, e), block.element(e));
        for (l, weight) in tet.product_rule() {
            let p = tet.at(l).ok_or_else(|| flat(system, e))?;
            let (own, _) = read(conn, w, &p.n, &p.gradient);
            let change = dense * own + total / volume * (own - mean);
            for (i, g) in conn.iter().zip(p.gradient) {
                add(&mut out[*i as usize], weight * p.volume * change, g);
            }
        }
    }
    Ok(())
}

/// Condition `c`: more area takes or gives more, or shares a total.
fn on_faces(
    system: &System,
    c: usize,
    t: &[f64],
    w: &[f64],
    out: &mut [V3],
) -> Result<(), HeatError> {
    use crate::FaceAction;
    let action = &system.model.conditions[c].action;
    if matches!(action, FaceAction::Temperature(_)) {
        return Ok(());
    }
    let (faces, area) = &system.surfaces[c];
    let body = &system.model.bodies[0];
    let work = |f: &crate::surface::SurfaceFace, p: &crate::surface::FacePoint| {
        system.heat_at(c, NOW, p, p.value(&f.pick(t)), None) * p.value(&f.pick(w))
    };
    // A total heat is the same however large the faces are.
    let mean = match action {
        FaceAction::Flow(_) => {
            let all = faces
                .iter()
                .flat_map(|f| f.points.iter().map(move |p| (f, p)));
            all.map(|(f, p)| p.area * work(f, p)).sum::<f64>() / area
        }
        _ => 0.0,
    };
    for f in faces {
        let (_, element, side) = f.of;
        let (tet, conn) = (
            Tet::of(&body.mesh, element),
            body.mesh.blocks[0].element(element),
        );
        // The points of a whole face stand in the order of the rule.
        for (p, (at, _)) in f.points.iter().zip(TRIANGLE) {
            let l: Bary = on_face(side, at);
            let own = tet.at(&l).ok_or_else(|| flat(system, element))?;
            let normal = tet.area(side, &l);
            let normal = normal.map(|v| v / norm(normal));
            let more = p.area * (work(f, p) - mean);
            for (i, g) in conn.iter().zip(own.gradient) {
                let to = &mut out[*i as usize];
                add(to, more, g);
                add(to, -more * dot(g, normal), normal);
            }
        }
    }
    Ok(())
}
