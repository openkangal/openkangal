// SPDX-License-Identifier: AGPL-3.0-or-later
//! Solid conductors whose currents come in and leave through faces: which
//! faces belong together, the field that drives each current, and how one
//! that ends inside the room goes on.
//!
//! An end is a face of one voltage, as if a plate that conducts far better
//! lay on it. Where the flat side of a room carries the end, the current goes
//! on there as in a mirror. Else it goes on through all of the room as from
//! the ends of the piece in empty space, which adds nothing to the field: that
//! is the one of Biot and Savart of the piece alone. It leaves the end as the
//! steady current does. How the end is parted at a frequency is not known
//! beforehand, and slowly swinging the piece is to have the inductance of the
//! steady field.

use super::model::SolidDrive;
use crate::far::column;
use crate::magnetic::boundary::held;
use crate::magnetic::flow::between;
use crate::magnetic::gauge::Groups;
use crate::magnetic::potential::{field, gradients, potentials, Piece};
use crate::magnetic::Terminal;
use crate::{ElectroError, ElectroMesh, Outside, SolveOptions, WallEdge, ROUND};
use kangal_field::vec3::{add, dot, V3};
use std::collections::{BTreeMap, BTreeSet, HashSet};

/// The conductors with ends.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Ends {
    /// Of each terminal, then of each conductor that leads through the whole
    /// room without one: it carries no current in all.
    pub drives: Vec<SolidDrive>,
    /// Faces of one voltage each.
    pub faces: Vec<[u32; 3]>,
    /// Which of the terminals end inside the room.
    pub inside: Vec<bool>,
}

/// Nodes of one voltage.
struct End {
    nodes: BTreeSet<u32>,
    on_wall: bool,
    /// The conductor it is on.
    of: u32,
}

fn no_way<T>(name: &str, why: &str) -> Result<T, ElectroError> {
    Err(ElectroError::NoWay(format!("{name}: {why}")))
}

/// Faces that hang together, as sets of nodes.
fn parted(mesh: &ElectroMesh, faces: &[[u32; 3]]) -> Vec<BTreeSet<u32>> {
    let mut groups = Groups::new(mesh.nodes.len());
    for f in faces {
        groups.join(f[0], f[1]);
        groups.join(f[0], f[2]);
    }
    let mut out: BTreeMap<u32, BTreeSet<u32>> = BTreeMap::new();
    for v in faces.iter().flatten() {
        out.entry(groups.of(*v)).or_default().insert(*v);
    }
    out.into_values().collect()
}

struct Metals<'a> {
    mesh: &'a ElectroMesh,
    /// Elements of solid metal and their nodes, by conductor.
    elements: Vec<u32>,
    groups: Groups,
    wall: BTreeSet<u32>,
}

impl Metals<'_> {
    fn ends(&mut self, name: &str, faces: &[[u32; 3]]) -> Result<Vec<End>, ElectroError> {
        let all = parted(self.mesh, faces);
        if all.is_empty() {
            return no_way(name, "it stands on no face");
        }
        let one = |nodes: BTreeSet<u32>| {
            let first = nodes.first().copied().unwrap_or(0);
            End {
                on_wall: nodes.iter().all(|v| self.wall.contains(v)),
                of: self.groups.of(first),
                nodes,
            }
        };
        Ok(all.into_iter().map(one).collect())
    }

    /// The field of 1 V between `nodes` and all else of the conductor.
    fn lifted(&mut self, nodes: &BTreeSet<u32>, of: u32) -> Result<Vec<(u32, V3)>, ElectroError> {
        let mut out = Vec::new();
        for t in &self.elements {
            let corners = self.mesh.tets[*t as usize];
            if self.groups.of(corners[0]) != of || !corners.iter().any(|v| nodes.contains(v)) {
                continue;
            }
            let (g, _) = gradients(self.mesh, *t as usize)?;
            let mut e = [0.0; 3];
            for (v, g) in corners.iter().zip(g) {
                if nodes.contains(v) {
                    add(&mut e, -1.0, g);
                }
            }
            out.push((*t, e));
        }
        Ok(out)
    }
}

/// The drives of `terminals`, whose currents leave through `out`.
/// `conductivity`: S/mm by region, 0 where no current of this sort can flow.
pub fn solid_drives(
    mesh: &ElectroMesh,
    outside: &Outside,
    conductivity: &[f64],
    terminals: &[Terminal],
    out: &[[u32; 3]],
    options: &SolveOptions,
) -> Result<Ends, ElectroError> {
    refuse_mirrors(mesh, outside, terminals, out)?;
    let is_metal = |t: &u32| conductivity[mesh.region[*t as usize] as usize] > 0.0;
    let elements: Vec<u32> = (0..mesh.tets.len() as u32).filter(is_metal).collect();
    let mut groups = Groups::new(mesh.nodes.len());
    for t in &elements {
        let v = mesh.tets[*t as usize];
        (1..4).for_each(|k| {
            groups.join(v[0], v[k]);
        });
    }
    let mut metals = Metals {
        mesh,
        elements,
        groups,
        wall: held(mesh, outside),
    };
    let exits = match terminals.is_empty() {
        true => Vec::new(),
        false => metals.ends("The way out", out)?,
    };
    let mut found = Ends::default();
    let mut net = Vec::new();
    let low = low_side(mesh, outside);
    let through_low = |e: &End| f64::from(u8::from(e.on_wall && e.nodes.is_subset(&low)));
    for t in terminals {
        let own = metals.ends(&t.name, &t.faces)?;
        let of = own[0].of;
        let leaves: Vec<&End> = exits.iter().filter(|e| e.of == of).collect();
        if own.iter().any(|e| e.of != of) {
            return no_way(&t.name, "its faces lie on conductors that do not touch");
        }
        if leaves.is_empty() {
            return no_way(&t.name, "no metal leads from it to a way out");
        }
        for ends in [own.iter().collect::<Vec<_>>(), leaves.clone()] {
            if ends.len() > 1 && !ends.iter().all(|e| e.on_wall) {
                let why = "a current that ends inside the room needs one face to come in and \
                           one to leave; how it parts among several is not known";
                return no_way(&t.name, why);
            }
        }
        let all: BTreeSet<u32> = own.iter().flat_map(|e| &e.nodes).copied().collect();
        if exits.iter().any(|e| !e.nodes.is_disjoint(&all)) {
            let why = "it needs faces of its own, apart from where currents leave";
            return no_way(&t.name, why);
        }
        found.inside.push(!own[0].on_wall || !leaves[0].on_wall);
        // Several pieces of an end on one wall share the current as they
        // like; on two they would short the room.
        let level = |ends: &[&End]| ends.iter().all(|e| through_low(e) == through_low(ends[0]));
        if !level(&leaves) || !level(&own.iter().collect::<Vec<_>>()) {
            return no_way(&t.name, "one end cannot lie on both flat ends of the room");
        }
        net.push(through_low(&own[0]) - through_low(leaves[0]));
        found.drives.push(SolidDrive {
            field: metals.lifted(&all, of)?,
            ..SolidDrive::default()
        });
        found.faces.extend(&t.faces);
    }
    if !terminals.is_empty() {
        found.faces.extend(out);
    }
    let closing = if found.inside.contains(&true) {
        let regions: Vec<u32> = (0..conductivity.len() as u32)
            .filter(|r| conductivity[*r as usize] > 0.0)
            .collect();
        let steady = between(mesh, &regions, terminals, out, conductivity, options)?;
        let own = steady.iter().zip(&found.inside);
        let own = own.map(|(flow, inside)| inside.then_some(&flow.density[..]));
        closings(mesh, &metals.wall, &own.collect::<Vec<_>>(), options)?
    } else {
        vec![Vec::new(); terminals.len()]
    };
    for (k, (drive, closing)) in found.drives.iter_mut().zip(closing).enumerate() {
        // What of it goes up from the low side.
        let mut up = 0.0;
        for (t, j) in &closing {
            let (g, volume) = gradients(mesh, *t as usize)?;
            for (v, g) in mesh.tets[*t as usize].iter().zip(g) {
                if low.contains(v) {
                    up -= volume * dot(*j, g);
                }
            }
        }
        drive.net = net[k] + up;
        drive.closing = closing;
    }
    found
        .drives
        .extend(passing(&mut metals, outside, &found.drives)?);
    Ok(found)
}

/// Ends on a side the field stands on: there a current cannot cross.
fn refuse_mirrors(
    mesh: &ElectroMesh,
    outside: &Outside,
    terminals: &[Terminal],
    out: &[[u32; 3]],
) -> Result<(), ElectroError> {
    let sorted = |mut f: [u32; 3]| {
        f.sort_unstable();
        f
    };
    let across: HashSet<[u32; 3]> = (mesh.outer.iter())
        .filter(|f| f.side != ROUND && outside.walls[usize::from(f.side)] == WallEdge::Across)
        .map(|f| sorted(f.nodes))
        .collect();
    let mut ends = terminals.iter().map(|t| (t.name.as_str(), &t.faces[..]));
    let exit = ("The way out", out);
    let on = |faces: &[[u32; 3]]| faces.iter().any(|f| across.contains(&sorted(*f)));
    match ends.by_ref().chain([exit]).find(|(_, f)| on(f)) {
        Some((name, _)) => no_way(
            name,
            "it lies on a flat end of the room that no current crosses; let the field run along \
             that end",
        ),
        None => Ok(()),
    }
}

/// The nodes of the low side of a column that currents can cross.
fn low_side(mesh: &ElectroMesh, outside: &Outside) -> BTreeSet<u32> {
    let Some(axis) = column(outside) else {
        return BTreeSet::new();
    };
    let side = 2 * axis as u8;
    let own = |s: u8| outside.walls[usize::from(s)] == WallEdge::Along;
    let faces = mesh.outer.iter().filter(|f| f.side == side && own(side));
    faces.flat_map(|f| f.nodes).collect()
}

/// The currents through the room that take the steady ones of 1 A, by drive,
/// from one end to the other; none where the walls do so.
fn closings(
    mesh: &ElectroMesh,
    wall: &BTreeSet<u32>,
    steady: &[Option<&[(u32, V3)]>],
    options: &SolveOptions,
) -> Result<Vec<Vec<(u32, V3)>>, ElectroError> {
    let of = |density: &&[(u32, V3)]| -> Vec<Piece> {
        let mut case: Vec<Piece> = (0..mesh.tets.len() as u32)
            .map(|t| (t, 1.0, [0.0; 3]))
            .collect();
        density.iter().for_each(|(t, j)| case[*t as usize].2 = *j);
        case
    };
    let cases: Vec<Vec<Piece>> = steady.iter().flatten().map(of).collect();
    let fixed = |_: usize, v: u32| wall.contains(&v).then_some(0.0);
    let mut volts = potentials(mesh, &cases, &fixed, options)?.into_iter();
    let one = |density: &Option<&[(u32, V3)]>| -> Result<Vec<(u32, V3)>, ElectroError> {
        let Some(v) = density.and_then(|_| volts.next()) else {
            return Ok(Vec::new());
        };
        (0..mesh.tets.len())
            .map(|t| Ok((t as u32, field(mesh, t, &v, [0.0; 3])?)))
            .collect()
    };
    steady.iter().map(one).collect()
}

/// Conductors without a terminal that lead from one flat end of a column to
/// the other: in a slice of something long they are cut off somewhere.
fn passing(
    metals: &mut Metals,
    outside: &Outside,
    driven: &[SolidDrive],
) -> Result<Vec<SolidDrive>, ElectroError> {
    let Some(axis) = column(outside) else {
        return Ok(Vec::new());
    };
    let mesh = metals.mesh;
    let [low, high] = [0, 1].map(|k| {
        let side = 2 * axis as u8 + k;
        let carries = outside.walls[usize::from(side)] == WallEdge::Along;
        let own = mesh.outer.iter().filter(|f| carries && f.side == side);
        own.flat_map(|f| f.nodes).collect::<BTreeSet<u32>>()
    });
    let mut ends: BTreeMap<u32, [bool; 2]> = BTreeMap::new();
    for t in metals.elements.clone() {
        for v in mesh.tets[t as usize] {
            let own = ends.entry(metals.groups.of(v)).or_default();
            own[0] |= low.contains(&v);
            own[1] |= high.contains(&v);
        }
    }
    for d in driven {
        for (t, _) in &d.field {
            ends.remove(&metals.groups.of(mesh.tets[*t as usize][0]));
        }
    }
    let mut out = Vec::new();
    for (of, _) in ends.into_iter().filter(|(_, e)| *e == [true, true]) {
        out.push(SolidDrive {
            field: metals.lifted(&low, of)?,
            closing: Vec::new(),
            net: 1.0,
        });
    }
    Ok(out)
}
