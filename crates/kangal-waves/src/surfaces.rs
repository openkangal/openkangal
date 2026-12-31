// SPDX-License-Identifier: AGPL-3.0-or-later
//! The part of the mesh waves are in, and what is at its skin: which faces
//! are metal, which take waves in, which are ports.

use crate::faces::Sheet;
use crate::model::{Fill, Metal, WallKind, WaveModel};
use crate::WaveError;
use kangal_field::TET_FACES;
use std::collections::HashMap;

/// A face of an element waves are in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Side {
    /// A place in [`Surfaces::tets`].
    pub tet: usize,
    /// A place in [`TET_FACES`].
    pub face: usize,
}

/// A triangle at which something is said of the field.
#[derive(Clone, Debug)]
pub(crate) struct Skin {
    /// Anticlockwise seen from outside of its first side.
    pub nodes: [u32; 3],
    /// The one or two elements at it.
    pub sides: Vec<Side>,
    pub metal: Option<Metal>,
    pub sheet: Option<Sheet>,
    /// The region of the metal body behind it.
    pub behind: Option<u32>,
}

pub(crate) struct Surfaces {
    /// The elements waves are in.
    pub tets: Vec<[u32; 4]>,
    /// Which element of the mesh each is.
    pub of_mesh: Vec<u32>,
    /// Metal, sheets, and with neither faces that take waves in.
    pub skins: Vec<Skin>,
    pub ports: Vec<Vec<Skin>>,
}

#[derive(Clone, Copy)]
enum Said {
    Port(usize),
    Wall(WallKind),
}

pub(crate) fn rising(mut f: [u32; 3]) -> [u32; 3] {
    f.sort_unstable();
    f
}

impl Surfaces {
    pub fn of(model: &WaveModel) -> Result<Surfaces, WaveError> {
        let mesh = model.mesh;
        let mut said: HashMap<[u32; 3], Said> = HashMap::new();
        for w in &model.walls {
            for f in &w.faces {
                said.insert(rising(*f), Said::Wall(w.kind));
            }
        }
        for (i, p) in model.ports.iter().enumerate() {
            for f in &p.faces {
                if let Some(Said::Port(j)) = said.insert(rising(*f), Said::Port(i)) {
                    if i != j {
                        let why = format!("it stands on a face of {}", model.ports[j].name);
                        return Err(WaveError::Port(p.name.clone(), why));
                    }
                }
            }
        }
        // The elements at each face, of every region.
        let mut at: HashMap<[u32; 3], [Option<(u32, usize)>; 2]> = HashMap::new();
        for (t, v) in mesh.tets.iter().enumerate() {
            for (k, f) in TET_FACES.iter().enumerate() {
                let own = at.entry(rising(f.map(|i| v[i]))).or_default();
                let free = own.iter_mut().find(|s| s.is_none());
                let Some(free) = free else {
                    let why = "three elements share a face".to_owned();
                    return Err(WaveError::BadMesh(why));
                };
                *free = Some((t as u32, k));
            }
        }
        let mut number = vec![usize::MAX; mesh.tets.len()];
        let mut out = Surfaces {
            tets: Vec::new(),
            of_mesh: Vec::new(),
            skins: Vec::new(),
            ports: vec![Vec::new(); model.ports.len()],
        };
        for (t, v) in mesh.tets.iter().enumerate() {
            if model.medium(mesh.region[t]).is_some() {
                number[t] = out.tets.len();
                out.tets.push(*v);
                out.of_mesh.push(t as u32);
            }
        }
        for t in 0..out.tets.len() {
            let v = out.tets[t];
            for (k, f) in TET_FACES.iter().enumerate() {
                let nodes = f.map(|i| v[i]);
                let key = rising(nodes);
                let both = at[&key];
                let own = out.of_mesh[t];
                let other = both.into_iter().flatten().find(|s| s.0 != own);
                let beyond = other.map(|(o, k)| (o, k, number[o as usize]));
                let inside = beyond.filter(|b| b.2 != usize::MAX);
                // A face between two of them is seen from the first one.
                if inside.is_some_and(|b| b.2 < t) {
                    continue;
                }
                let mut sides = vec![Side { tet: t, face: k }];
                sides.extend(inside.map(|(_, face, tet)| Side { tet, face }));
                let usual = match (beyond, inside) {
                    (_, Some(_)) => WallKind::Mirror,
                    (Some((o, ..)), None) => match model.fills[mesh.region[o as usize] as usize] {
                        Fill::Metal(m) => WallKind::Metal(m),
                        Fill::Wave(_) => WallKind::Mirror,
                    },
                    (None, _) => model.rest,
                };
                let behind = match (beyond, inside) {
                    (Some((o, ..)), None) => Some(mesh.region[o as usize]),
                    _ => None,
                };
                let kind = match said.get(&key) {
                    Some(Said::Port(i)) => {
                        out.ports[*i].push(Skin {
                            nodes,
                            sides,
                            metal: None,
                            sheet: None,
                            behind,
                        });
                        continue;
                    }
                    Some(Said::Wall(kind)) => *kind,
                    None => usual,
                };
                let (metal, sheet) = match kind {
                    WallKind::Metal(m) => (Some(m), None),
                    WallKind::Absorbing => (None, None),
                    WallKind::Sheet(s) if inside.is_some() => (None, Some(s)),
                    WallKind::Sheet(_) => {
                        let what = "a sheet on the outside or on metal: it needs a body waves are \
                                    in on both of its sides, and";
                        return Err(WaveError::BadValue(what.into()));
                    }
                    WallKind::Mirror => continue,
                };
                out.skins.push(Skin {
                    nodes,
                    sides,
                    metal,
                    sheet,
                    behind,
                });
            }
        }
        for (p, faces) in model.ports.iter().zip(&out.ports) {
            if faces.is_empty() {
                let why = "it touches no body a wave can be in".to_owned();
                return Err(WaveError::Port(p.name.clone(), why));
            }
        }
        Ok(out)
    }
}
