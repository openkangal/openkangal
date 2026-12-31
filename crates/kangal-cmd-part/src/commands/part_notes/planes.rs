// SPDX-License-Identifier: AGPL-3.0-or-later
//! The plane a note is written in (docs/design/part-notes.md, "Planes").

use crate::build::Shape;
use crate::part_notes::{motions::Element, sight, Face, NotePlane};
use glam::DVec3;

/// One of the three main planes.
#[derive(Clone, Copy, Debug)]
pub struct Main {
    name: &'static str,
    x: DVec3,
    y: DVec3,
}

pub const MAIN: [Main; 3] = [
    Main {
        name: "xy",
        x: DVec3::X,
        y: DVec3::Y,
    },
    Main {
        name: "yz",
        x: DVec3::Y,
        y: DVec3::Z,
    },
    Main {
        name: "zx",
        x: DVec3::X,
        y: DVec3::Z,
    },
];

impl Main {
    pub fn plane(&self) -> NotePlane {
        NotePlane::new(0, self.name, DVec3::ZERO, self.x, self.y)
    }
}

pub const KEYS: &[&str] = &[
    "note_plane_seen",
    "note_plane_xy",
    "note_plane_yz",
    "note_plane_zx",
    "note_plane_face",
    "note_plane_kept",
];

#[derive(Clone, Debug, PartialEq)]
pub enum Choice {
    /// The one most square to the sight.
    Seen,
    Main(usize),
    /// The flat face it is on.
    Face,
    /// As it was.
    Kept(NotePlane),
}

impl Choice {
    pub fn index(&self) -> usize {
        match self {
            Choice::Seen => 0,
            Choice::Main(i) => 1 + i,
            Choice::Face => 4,
            Choice::Kept(_) => 5,
        }
    }

    pub fn of(index: usize, now: &Choice) -> Choice {
        match (index, now) {
            (1..=3, _) => Choice::Main(index - 1),
            (4, _) => Choice::Face,
            (5, Choice::Kept(_)) => now.clone(),
            _ => Choice::Seen,
        }
    }

    /// The plane, for a note on `faces` that measures `along`, seen from
    /// `to_eye`; `None` when the faces give none.
    pub fn plane(&self, faces: &[Face], along: Option<DVec3>, to_eye: DVec3) -> Option<NotePlane> {
        match self {
            Choice::Main(i) => Some(MAIN[*i].plane()),
            Choice::Kept(plane) => Some(plane.clone()),
            Choice::Face => of_face(faces),
            Choice::Seen => {
                let mut all: Vec<NotePlane> = MAIN.iter().map(Main::plane).collect();
                all.extend(of_face(faces));
                let normals: Vec<DVec3> = all.iter().map(|p| p.normal()).collect();
                let best = sight::plane_for(&normals, along, to_eye);
                // A slanted size lies in none of them: across the sight.
                let best = best.map(|i| all.swap_remove(i));
                best.or_else(|| along.and_then(|d| holding(d, to_eye)))
            }
        }
    }
}

/// The plane that holds `along` and is as square to the sight as it can be.
fn holding(along: DVec3, to_eye: DVec3) -> Option<NotePlane> {
    let x = along.try_normalize()?;
    let normal = (to_eye - x * to_eye.dot(x)).try_normalize()?;
    let y = normal.cross(x);
    Some(NotePlane::new(0, "Size", DVec3::ZERO, x, y))
}

/// The plane of the first face when it is flat: its up is the axis of the
/// part most in it.
fn of_face(faces: &[Face]) -> Option<NotePlane> {
    let Some(Element::Plane { normal, .. }) = faces.first()?.element else {
        return None;
    };
    let up = match normal.z.abs() < 0.9 {
        true => DVec3::Z,
        false => DVec3::Y,
    };
    let y = (up - normal * up.dot(normal)).try_normalize()?;
    let x = y.cross(normal);
    Some(NotePlane::new(0, "Face", DVec3::ZERO, x, y))
}

/// The middle of the corners of face `face`.
pub fn middle(shape: &Shape, face: usize) -> Option<DVec3> {
    let solid = &shape.solid;
    let edges = solid.faces.get(face)?.loops.iter().flatten();
    let ends = edges.flat_map(|e| [solid.edges[e.edge].start, solid.edges[e.edge].end]);
    let (sum, n) = ends.fold((DVec3::ZERO, 0.0), |(s, n), v| {
        (s + solid.vertices[v], n + 1.0)
    });
    (n > 0.0).then(|| sum / n)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_slanted_size_gets_a_plane_that_holds_it() {
        let along = DVec3::ONE.normalize();
        let sight = DVec3::new(0.3, -0.4, 0.866);
        let plane = Choice::Seen.plane(&[], Some(along), sight).unwrap();
        assert!(plane.normal().dot(along).abs() < 1e-12);
        assert!(plane.normal().dot(sight) > 0.0);
        let flat = Choice::Seen.plane(&[], Some(DVec3::X), sight).unwrap();
        assert_eq!(flat.name, "xy");
        let tall = Choice::Seen.plane(&[], Some(DVec3::Z), sight).unwrap();
        assert_eq!(tall.name, "zx");
    }
}
