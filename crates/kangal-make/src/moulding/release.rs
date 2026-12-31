// SPDX-License-Identifier: AGPL-3.0-or-later
//! How a part leaves its mould: which half makes each face, what neither
//! half can, and the line where the halves meet.

use crate::part::Part;
use glam::DVec3;
use kangal_kernel::brep::{EdgeId, FaceId};
use kangal_kernel::parallel;
use kangal_kernel::surface::Surface;

/// A face less of which than this hangs behind another is no undercut: the
/// rays along a wall graze its rounds.
const LEFT: f64 = 0.03;
/// A face square to the pull this nearly stands along it (sine).
const ALONG: f64 = 1e-4;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Half {
    /// Made by the half that goes off along the pull.
    Upper,
    /// Made by the half that goes off against it.
    Lower,
    /// Along the pull and free both ways: either.
    Either,
    /// Neither gets out: a slide or a loose piece is needed.
    None,
}

/// A part in a mould opening along `pull`.
#[derive(Clone, Debug)]
pub struct Release {
    pub pull: DVec3,
    /// By face.
    pub halves: Vec<Half>,
    /// The part of each face neither half gets to, 0 to 1.
    pub hidden: Vec<f64>,
    /// The area neither half gets to.
    pub undercut: f64,
    /// The area seen along the pull, which the press must hold.
    pub projected: f64,
}

pub fn release(part: &Part, pull: DVec3) -> Release {
    let sides = parallel::map(part.spots.len(), |i| {
        let s = &part.spots[i];
        let lean = s.n.dot(pull);
        let from = s.p + s.n * part.off();
        let free = |d: DVec3, lean: f64| lean > -ALONG && part.open(from, d);
        [free(pull, lean), free(-pull, -lean)]
    });
    let count = part.solid.faces.len();
    let mut area = vec![[0.0_f64; 4]; count];
    let mut projected = 0.0;
    for (s, [up, down]) in part.spots.iter().zip(&sides) {
        let of = &mut area[s.face];
        of[0] += s.area;
        of[1] += if *up { s.area } else { 0.0 };
        of[2] += if *down { s.area } else { 0.0 };
        of[3] += if *up || *down { 0.0 } else { s.area };
        if *up {
            projected += s.area * s.n.dot(pull).max(0.0);
        }
    }
    let half = |a: &[f64; 4]| {
        let most = (1.0 - LEFT) * a[0];
        match (a[3] > LEFT * a[0], a[1] >= most, a[2] >= most) {
            (true, ..) => Half::None,
            (_, true, true) => Half::Either,
            (_, true, _) => Half::Upper,
            (_, _, true) => Half::Lower,
            // Partly one half, partly the other: a ball.
            _ if a[1] >= a[2] => Half::Upper,
            _ => Half::Lower,
        }
    };
    let hidden: Vec<f64> = area
        .iter()
        .map(|a| a[3] / a[0].max(f64::MIN_POSITIVE))
        .collect();
    let behind = area.iter().filter(|a| a[3] > LEFT * a[0]);
    Release {
        pull,
        halves: area.iter().map(half).collect(),
        undercut: behind.map(|a| a[3]).sum(),
        hidden,
        projected,
    }
}

impl Release {
    /// The edges where a face of one half meets one of the other. A wall
    /// either half could make is given to the lower one.
    pub fn parting(&self, part: &Part) -> Vec<EdgeId> {
        let upper = |f: FaceId| self.halves[f] == Half::Upper;
        let lower = |f: FaceId| matches!(self.halves[f], Half::Lower | Half::Either);
        let joints = part.joints.iter();
        joints
            .filter(|j| {
                let [a, b] = j.faces;
                (upper(a) && lower(b)) || (upper(b) && lower(a))
            })
            .map(|j| j.edge)
            .collect()
    }
}

/// The pull with the least undercut and then the least area to hold, of the
/// normals of the flat faces and the axes of the round ones.
pub fn best(part: &Part) -> DVec3 {
    let mut tried: Vec<(DVec3, f64)> = [DVec3::Z, DVec3::X, DVec3::Y].map(|d| (d, 0.0)).to_vec();
    for (i, f) in part.solid.faces.iter().enumerate() {
        let d = match &f.surface {
            Surface::Plane(p) => p.normal(),
            Surface::Cylinder(c) => c.frame.z,
            Surface::Cone(c) => c.frame.z,
            _ => continue,
        };
        match tried.iter_mut().find(|t| t.0.dot(d).abs() > 0.9999) {
            Some(t) => t.1 += part.area(i),
            None => tried.push((d, part.area(i))),
        }
    }
    tried.sort_by(|a, b| b.1.total_cmp(&a.1));
    tried.truncate(12);
    let whole = part.mesh.area();
    let cost = |r: &Release| r.undercut / whole * 10.0 - r.projected / whole;
    let all = tried.into_iter().map(|(d, _)| release(part, d));
    // A shallow mould is the cheaper one: of equal undercuts the pull that
    // sees the most area.
    let best = all.reduce(|a, b| if cost(&b) < cost(&a) - 1e-9 { b } else { a });
    best.map_or(DVec3::Z, |r| r.pull)
}
