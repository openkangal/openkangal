// SPDX-License-Identifier: AGPL-3.0-or-later
//! Every element of a model as a matrix, one after the other: shells, beams
//! and the elements of `kangal-fe`.

use crate::model::{Model, Place, ShellError};
use crate::parts::Parts;
use crate::system::Unknowns;
use kangal_fe::{element_mass, element_stiffnesses};

/// Asked for at every so many elements.
const POLL: usize = 256;

type Stopped<'a> = &'a dyn Fn() -> bool;
type Take<'a> = &'a mut dyn FnMut(&[usize], &[f64]);

pub(crate) fn poll(n: usize, stopped: Stopped) -> Result<(), ShellError> {
    if n % POLL == 0 && stopped() {
        return Err(ShellError::Solve(kangal_linsolve::SolveError::Stopped));
    }
    Ok(())
}

/// The unknowns of some places in the order of their element.
pub(crate) fn unknowns_of(
    u: &Unknowns,
    places: impl Iterator<Item = Place>,
) -> Result<Vec<usize>, ShellError> {
    let mut out = Vec::new();
    for p in places {
        let first = u.first(p)?;
        out.extend(first..first + u.width(p));
    }
    Ok(out)
}

pub(crate) fn of_shell(u: &Unknowns, corners: &[u32]) -> Result<Vec<usize>, ShellError> {
    unknowns_of(u, corners.iter().map(|c| Place::Point(*c)))
}

pub(crate) fn stiffness(
    model: &Model,
    u: &Unknowns,
    layers: &Parts,
    stopped: Stopped,
    take: Take,
) -> Result<(), ShellError> {
    for n in 0..model.shells.len() {
        poll(n, stopped)?;
        let element = model.element(n, layers)?;
        let shell = &model.shells[n];
        take(
            &of_shell(u, shell.corners())?,
            &element.stiffness(&layers.stiffness[shell.layers]),
        );
    }
    for n in 0..model.beams.len() {
        let (straight, bar) = model.straight(n)?;
        take(&u.of_beam(n)?, &straight.stiffness(bar));
    }
    for hinge in &model.hinges {
        let [on, own] = [hinge.on, hinge.own].map(Place::Point);
        for (places, matrix) in hinge.matrices(u.first(on)?, u.first(own)?) {
            take(&places, &matrix);
        }
    }
    for spring in &model.springs {
        take(&unknowns_of(u, spring.places())?, &spring.matrix());
    }
    for (body, solid) in model.solids.iter().enumerate() {
        let d = solid.material.d_matrix();
        for (e, (nodes, k)) in element_stiffnesses(&solid.mesh, &d).enumerate() {
            poll(e, stopped)?;
            let places = nodes.iter().map(|node| Place::Solid {
                body: body as u32,
                node: *node,
            });
            take(
                &unknowns_of(u, places)?,
                &k.ok_or(ShellError::BadSolid(body))?,
            );
        }
    }
    Ok(())
}

/// A matrix with one number per pair of nodes as that of their displacements.
pub(crate) fn each_way(one: &[f64], count: usize) -> Vec<f64> {
    let mut out = vec![0.0; 9 * count * count];
    for a in 0..count {
        for b in 0..count {
            for i in 0..3 {
                out[(3 * a + i) * 3 * count + 3 * b + i] = one[a * count + b];
            }
        }
    }
    out
}

pub(crate) fn mass(
    model: &Model,
    u: &Unknowns,
    layers: &Parts,
    stopped: Stopped,
    take: Take,
) -> Result<(), ShellError> {
    for n in 0..model.shells.len() {
        poll(n, stopped)?;
        let element = model.element(n, layers)?;
        let shell = &model.shells[n];
        let own = &model.layers[shell.layers];
        let [mass, _, inertia] = own.masses();
        let mut m = element.mass(mass, inertia);
        element.shifted_mass(own.masses()[1], &mut m);
        take(&of_shell(u, shell.corners())?, &m);
    }
    for n in 0..model.beams.len() {
        let (straight, bar) = model.straight(n)?;
        take(&u.of_beam(n)?, &straight.mass(bar));
    }
    for (body, solid) in model.solids.iter().enumerate() {
        if solid.mesh.element_count() == 0 {
            return Err(ShellError::BadSolid(body));
        }
        for (e, _, nodes) in solid.mesh.elements() {
            poll(e, stopped)?;
            let one = element_mass(&solid.mesh, e).map_err(|_| ShellError::BadSolid(body))?;
            let mut m = each_way(&one, nodes.len());
            m.iter_mut().for_each(|v| *v *= solid.density);
            let places = nodes.iter().map(|node| Place::Solid {
                body: body as u32,
                node: *node,
            });
            take(&unknowns_of(u, places)?, &m);
        }
    }
    Ok(())
}
