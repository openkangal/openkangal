// SPDX-License-Identifier: AGPL-3.0-or-later
//! Which of the two sides of each wall leads, and the skin of the leading sides
//! moved into the middle.

use crate::chosen::Choices;
use crate::walls::{area, Walls};
use crate::{Midsurface, MidsurfaceError};
use glam::DVec3;
use kangal_geom::brep::{FaceId, Solid};
use kangal_volmesh::SurfaceMesh;
use std::collections::{BTreeMap, BTreeSet};

/// Normals closer than this belong to one smooth wall (15 degrees).
const SMOOTH: f64 = 0.966;

/// For each face whether it leads. The largest side starts; neighbours of a
/// leading side come first, so that connected walls lead on the same side. Those of
/// `first` lead before all others, but for one across from another of them.
pub(crate) fn leaders(skin: &SurfaceMesh, walls: &Walls, first: &[FaceId]) -> Vec<bool> {
    let count = skin.faces.iter().max().map_or(0, |f| f + 1);
    // How much of each side lies across which other one.
    let mut across: Vec<BTreeMap<FaceId, f64>> = vec![BTreeMap::new(); count];
    let mut at: BTreeMap<(u32, u32), Vec<FaceId>> = BTreeMap::new();
    for (n, (t, f)) in skin.triangles.iter().zip(&skin.faces).enumerate() {
        if let (_, Some(other)) = walls.thickness(n, *f) {
            let own = area(t.map(|p| skin.points[p as usize]));
            *across[*f].entry(other).or_default() += own;
        }
        for k in 0..3 {
            let (a, b) = (t[k], t[(k + 1) % 3]);
            at.entry((a.min(b), a.max(b))).or_default().push(*f);
        }
    }
    let mut next: Vec<BTreeSet<FaceId>> = vec![BTreeSet::new(); count];
    for faces in at.values() {
        if let [a, b] = faces[..] {
            if a != b {
                next[a].insert(b);
                next[b].insert(a);
            }
        }
    }
    let mut leads = vec![false; count];
    let mut open: BTreeSet<FaceId> = (0..count).filter(|f| walls.is_side(*f)).collect();
    // Does it lie mostly across leading sides?
    let is_covered = |f: FaceId, leads: &[bool]| {
        let covered = across[f].iter().filter(|(other, _)| leads[**other]);
        covered.map(|(_, area)| area).sum::<f64>() >= 0.5 * walls.area(f)
    };
    for face in first {
        if open.remove(face) && !is_covered(*face, &leads) {
            leads[*face] = true;
        }
    }
    open.retain(|f| !is_covered(*f, &leads));
    while !open.is_empty() {
        let larger = |a: &&FaceId, b: &&FaceId| {
            // Ties go to the lower number.
            let own = walls.area(**a).total_cmp(&walls.area(**b));
            own.then(b.cmp(a))
        };
        let beside = open.iter().filter(|f| next[**f].iter().any(|n| leads[*n]));
        let Some(face) = beside.max_by(larger).or_else(|| open.iter().max_by(larger)) else {
            break;
        };
        let face = *face;
        open.remove(&face);
        leads[face] = true;
        // What lies mostly across leading sides follows.
        open.retain(|f| !is_covered(*f, &leads));
    }
    leads
}

/// The triangles of the leading sides, half the thickness further in.
pub(crate) fn moved_in(
    solid: &Solid,
    skin: &SurfaceMesh,
    (walls, choices): (&Walls, &Choices),
    leads: &[bool],
) -> Result<Midsurface, MidsurfaceError> {
    let mut out = Midsurface {
        points: Vec::new(),
        triangles: Vec::new(),
        cells: Vec::new(),
        thickness: Vec::new(),
        drawn: Vec::new(),
        offsets: Vec::new(),
        tops: Vec::new(),
        bottoms: Vec::new(),
        ties: Vec::new(),
        left: Vec::new(),
        volume: 0.0,
    };
    let mut number = vec![u32::MAX; skin.points.len()];
    // For each point the walls it lies on: normal, thickness and their count.
    let mut on: Vec<Vec<(DVec3, f64, f64)>> = Vec::new();
    for (n, (t, f)) in skin.triangles.iter().zip(&skin.faces).enumerate() {
        if !leads[*f] {
            continue;
        }
        let (usual, mut bottom) = walls.thickness(n, *f);
        let across = walls.across[n];
        if choices.is_everywhere(*f) {
            bottom = across.map(|a| a.face);
        }
        let middle = t.iter().map(|p| skin.points[*p as usize]).sum::<DVec3>() / 3.0;
        let seen = (usual, across.map(|a| a.thickness), walls.usual(*f));
        let own = choices.under(*f, middle, seen)?;
        let drawn = own.drawn;
        let corners = t.map(|p| {
            let own = &mut number[p as usize];
            if *own == u32::MAX {
                *own = out.points.len() as u32;
                out.points.push(skin.points[p as usize]);
                on.push(Vec::new());
            }
            let x = skin.points[p as usize];
            let face = &solid.faces[*f];
            let normal = face.normal(face.surface.project(x));
            let walls = &mut on[*own as usize];
            let same = walls
                .iter_mut()
                .find(|w| w.0.normalize().dot(normal) > SMOOTH);
            match same {
                Some(w) => {
                    w.0 += normal;
                    w.1 += drawn;
                    w.2 += 1.0;
                }
                None => walls.push((normal, drawn, 1.0)),
            }
            *own
        });
        out.triangles.push(corners);
        out.thickness.push(own.thickness);
        out.drawn.push(drawn);
        out.offsets.push(own.offset);
        out.tops.push(*f);
        out.bottoms.push(bottom);
    }
    for (x, walls) in out.points.iter_mut().zip(on) {
        // The shortest way that goes in by half the thickness of every wall: each
        // one adds a step square to the normals before it.
        let (mut way, mut square) = (DVec3::ZERO, Vec::new());
        for (sum, thickness, count) in walls {
            let n = sum.normalize();
            let own: DVec3 = square.iter().fold(n, |r, q: &DVec3| r - *q * q.dot(n));
            let length = own.length();
            // Little of its own: the walls before it decide.
            if length < 0.1 {
                continue;
            }
            let own = own / length;
            way += own * ((-0.5 * thickness / count - n.dot(way)) / length);
            square.push(own);
        }
        *x += way;
    }
    Ok(out)
}
