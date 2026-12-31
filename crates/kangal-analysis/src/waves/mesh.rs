// SPDX-License-Identifier: AGPL-3.0-or-later
//! The mesh waves are computed on: the bodies and the hollows they enclose,
//! or the bodies in a room without end.

use super::{WaveCase, WavePort};
use crate::compute::options;
use crate::field_finer::{limits, limits_of_room, Elements, InRoom};
use crate::structure::BodyFace;
use crate::{bounds, AnalysisError, MeshSpec, Watch, MAX_CORNER_NODES};
use glam::DVec3;
use kangal_fe::error::SizeLimits;
use kangal_field::TET_FACES;
use kangal_volmesh::space::{mesh_space, OuterSide, OuterTriangle};
use kangal_volmesh::space::{Room, SkinTriangle, SpaceBody, SpaceMesh, SpaceOptions};
use kangal_volmesh::SizePoint;
use kangal_waves::{Fill, Port, Wall, WallKind, WaveMesh, WaveModel};
use std::collections::{HashMap, HashSet};

/// Elements grow by this part of their distance from a body.
const GROWTH: f64 = 0.5;
/// The largest element over the radius of the room.
const LARGEST: f64 = 0.25;
/// Faces nearer than this part of the smallest element touch.
const TOUCH: f64 = 1e-3;
/// The room around bodies whose outside does not count, over their radius.
const CLOSE: f64 = 1.2;

/// Elements in a wave length that give a field to about a percent.
pub(super) fn in_a_wave(second_order: bool) -> f64 {
    match second_order {
        true => 4.0,
        false => 12.0,
    }
}

pub(super) struct WaveSpace {
    pub mesh: WaveMesh,
    /// Of each body.
    pub skins: Vec<Vec<SkinTriangle>>,
    pub outer: Vec<OuterTriangle>,
    pub notes: Vec<String>,
}

impl InRoom for WaveSpace {
    fn elements(&self) -> Elements<'_> {
        Elements {
            nodes: &self.mesh.nodes,
            tets: &self.mesh.tets,
            region: &self.mesh.region,
        }
    }
}

/// How small the elements of a mesh have to be.
#[derive(Clone, Debug, Default)]
pub(super) struct Fine {
    /// The shortest wave, in empty space, mm; `None`: it is not known yet.
    pub length: Option<f64>,
    /// Smaller elements at places.
    pub points: Vec<SizePoint>,
}

/// How large elements may be in what is around and in the bodies, for waves of
/// `length`; `radius`: of the room.
pub(super) fn limits_for(case: &WaveCase, length: Option<f64>, radius: f64) -> Vec<SizeLimits> {
    let own: Vec<SizeLimits> = (case.bodies.iter())
        .map(|b| limits(&finer(&b.mesh, &b.fill, length, case.second_order)))
        .collect();
    let largest = largest(case, length, radius);
    let room = limits_of_room(largest, GROWTH, &own);
    std::iter::once(room).chain(own).collect()
}

/// The largest element in what is around.
fn largest(case: &WaveCase, length: Option<f64>, radius: f64) -> f64 {
    let index = case.around.index();
    let wave = length.map(|l| l / (index * in_a_wave(case.second_order)));
    wave.map_or(LARGEST * radius, |w| w.min(LARGEST * radius))
}

/// The radius of the room around bodies whose outside does not count.
pub(super) fn close_radius(case: &WaveCase) -> Result<f64, AnalysisError> {
    let [low, high] = whole(case)?;
    Ok(CLOSE * 0.5 * (high - low).length())
}

/// The mesh of a body, no coarser than a wave of `length` (mm, in empty
/// space) asks for.
fn finer(spec: &MeshSpec, fill: &Fill, length: Option<f64>, second_order: bool) -> MeshSpec {
    let mut out = spec.clone();
    // A metal is seen from its other side.
    let index = match fill {
        Fill::Wave(m) => m.index(),
        Fill::Metal(_) => 1.0,
    };
    if let Some(length) = length {
        out.size = out.size.min(length / (index * in_a_wave(second_order)));
        out.sag = out.sag.min(out.size);
    }
    out
}

impl WaveSpace {
    fn made(
        case: &WaveCase,
        room: &Room,
        fine: Fine,
        watch: &Watch,
    ) -> Result<SpaceMesh, AnalysisError> {
        let specs: Vec<MeshSpec> = (case.bodies.iter())
            .map(|b| finer(&b.mesh, &b.fill, fine.length, case.second_order))
            .collect();
        let smallest = specs.iter().map(|m| m.size).fold(f64::MAX, f64::min);
        let asked = SpaceOptions {
            growth: GROWTH,
            largest: largest(case, fine.length, room.radius),
            touch: TOUCH * smallest,
            points: fine.points,
            max_nodes: MAX_CORNER_NODES,
            stop: Some(watch.stopped),
        };
        let bodies: Vec<SpaceBody> = (case.bodies.iter().zip(&specs))
            .map(|(b, spec)| SpaceBody {
                name: &b.name,
                solid: b.solid,
                options: options(spec, watch.stopped),
            })
            .collect();
        let made = mesh_space(&bodies, room, &asked);
        if (watch.stopped)() {
            return Err(AnalysisError::Stopped);
        }
        let mut made = made.map_err(AnalysisError::Mesh)?;
        if case.bodies.iter().any(|b| !b.mesh.detail.layers.is_empty()) {
            let text = "thin layers of the mesh settings are not made in a mesh for waves";
            made.notes.push(text.into());
        }
        if case.bodies.iter().any(|b| b.mesh.detail.joined.is_set()) {
            let text = "faces joined for the mesh are not joined in a mesh for waves";
            made.notes.push(text.into());
        }
        Ok(made)
    }

    fn of(made: SpaceMesh) -> WaveSpace {
        WaveSpace {
            mesh: WaveMesh {
                nodes: made.nodes.iter().map(DVec3::to_array).collect(),
                tets: made.tets,
                region: made.region,
            },
            skins: made.skins,
            outer: made.outer,
            notes: made.notes,
        }
    }

    /// The bodies and the hollows they enclose; what is around them is left
    /// out.
    pub fn closed(case: &WaveCase, fine: Fine, watch: &Watch) -> Result<WaveSpace, AnalysisError> {
        let [low, high] = whole(case)?;
        let room = Room {
            centre: 0.5 * (low + high),
            radius: close_radius(case)?,
            walls: [None; 6],
        };
        // Also hollows inside the bodies are meshed with the size of the room.
        let mut out = WaveSpace::of(WaveSpace::made(case, &room, fine, watch)?);
        out.leave_out_the_room();
        Ok(out)
    }

    /// The bodies in `room`.
    pub fn open(
        case: &WaveCase,
        room: &Room,
        fine: Fine,
        watch: &Watch,
    ) -> Result<WaveSpace, AnalysisError> {
        Ok(WaveSpace::of(WaveSpace::made(case, room, fine, watch)?))
    }

    /// Takes out the elements of the room that can be reached from its
    /// outside without crossing a body.
    fn leave_out_the_room(&mut self) {
        let mesh = &self.mesh;
        let sorted = |mut f: [u32; 3]| {
            f.sort_unstable();
            f
        };
        let faces = |t: usize| TET_FACES.map(|f| sorted(f.map(|i| mesh.tets[t][i])));
        let in_room = (0..mesh.tets.len()).filter(|t| mesh.region[*t] == 0);
        let mut at: HashMap<[u32; 3], Vec<usize>> = HashMap::new();
        for t in in_room {
            for f in faces(t) {
                at.entry(f).or_default().push(t);
            }
        }
        let mut gone = vec![false; mesh.tets.len()];
        let outer = self.outer.iter().filter_map(|f| at.get(&sorted(f.nodes)));
        let mut next: Vec<usize> = outer.flatten().copied().collect();
        while let Some(t) = next.pop() {
            if std::mem::replace(&mut gone[t], true) {
                continue;
            }
            let beside = faces(t).into_iter().filter_map(|f| at.get(&f)).flatten();
            next.extend(beside.copied().filter(|t| !gone[*t]));
        }
        let kept = |t: &usize| !gone[*t];
        let (tets, region) = (0..mesh.tets.len())
            .filter(kept)
            .map(|t| (mesh.tets[t], mesh.region[t]))
            .unzip();
        (self.mesh.tets, self.mesh.region) = (tets, region);
        self.outer.clear();
    }

    /// The triangles of faces, each once.
    pub fn on(&self, faces: &[BodyFace]) -> Vec<[u32; 3]> {
        let mut found = HashSet::new();
        let mut out = Vec::new();
        for f in faces {
            for t in self.skins[f.body].iter().filter(|t| t.face == f.face) {
                let mut own = t.nodes;
                own.sort_unstable();
                if found.insert(own) {
                    out.push(own);
                }
            }
        }
        out
    }

    /// mm², of triangles of the mesh.
    fn area(&self, faces: &[[u32; 3]]) -> f64 {
        let one = |f: &[u32; 3]| {
            let [a, b, c] = f.map(|v| DVec3::from(self.mesh.nodes[v as usize]));
            0.5 * (b - a).cross(c - a).length()
        };
        faces.iter().map(one).sum()
    }

    /// The model of `case` on this mesh, without ports.
    pub fn model(&self, case: &WaveCase) -> WaveModel<'_> {
        let fills = case.bodies.iter().map(|b| b.fill);
        let wall = |w: &super::WaveWall| {
            let faces = self.on(&w.on);
            let kind = match (w.kind, w.apart) {
                (WallKind::Sheet(sheet), Some(apart)) => {
                    WallKind::Sheet(sheet.with_length(apart * apart / self.area(&faces)))
                }
                (kind, _) => kind,
            };
            Wall { faces, kind }
        };
        WaveModel {
            mesh: &self.mesh,
            fills: std::iter::once(Fill::Wave(case.around))
                .chain(fills)
                .collect(),
            walls: case.walls.iter().map(wall).collect(),
            ports: Vec::new(),
            rest: WallKind::Metal(case.outside),
            open: None,
        }
    }

    pub fn ports(&self, ports: &[WavePort]) -> Vec<Port> {
        let one = |p: &WavePort| Port {
            name: p.name.clone(),
            faces: self.on(&p.on),
            kind: p.kind,
        };
        ports.iter().map(one).collect()
    }

    /// The outside on one flat side of the room.
    pub fn on_side(&self, side: u8) -> Vec<[u32; 3]> {
        let own = self
            .outer
            .iter()
            .filter(|t| t.side == OuterSide::Wall(side));
        own.map(|t| t.nodes).collect()
    }

    /// Says so when the elements are too large for waves of the wave number
    /// `k`.
    pub fn note_if_coarse(&self, case: &WaveCase, k: f64) -> Option<String> {
        let mesh = &self.mesh;
        let most = std::f64::consts::TAU / (0.6 * in_a_wave(case.second_order) * k);
        let index = |r: u32| match r.checked_sub(1).map(|b| &case.bodies[b as usize].fill) {
            None => Some(case.around.index()),
            Some(Fill::Wave(m)) => Some(m.index()),
            Some(Fill::Metal(_)) => None,
        };
        let coarse = |t: &usize| {
            let p = mesh.corners(*t).map(DVec3::from);
            let edges = kangal_field::TET_EDGES
                .iter()
                .map(|(a, b)| p[*a].distance(p[*b]));
            let longest = edges.fold(0.0, kangal_field::larger);
            index(mesh.region[*t]).is_some_and(|i| longest * i > most)
        };
        let count = (0..mesh.tets.len()).filter(coarse).count();
        (count > 0).then(|| {
            format!(
                "{count} of {} elements are large for the shortest wave: smaller ones tell more",
                mesh.tets.len()
            )
        })
    }
}

/// The box around the bodies.
pub(super) fn whole(case: &WaveCase) -> Result<[DVec3; 2], AnalysisError> {
    let boxes = case.bodies.iter().map(|b| bounds(b.solid));
    let whole = boxes.reduce(|a, b| [a[0].min(b[0]), a[1].max(b[1])]);
    whole.ok_or(AnalysisError::BadInput("no body"))
}
