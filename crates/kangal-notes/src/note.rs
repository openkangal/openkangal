// SPDX-License-Identifier: AGPL-3.0-or-later
//! The notes of a part and the planes they are written in, as its file has
//! them.

use glam::DVec3;
use kangal_sketch::refs::Reference;
use serde::{Deserialize, Serialize};

/// What a note says.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum NoteKind {
    /// The diameter of a round face or the distance of two faces, measured;
    /// with what it may be off.
    Size {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        upper: Option<f64>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        lower: Option<f64>,
        /// A class of ISO 286 (`H7`) in place of the two.
        #[serde(default, skip_serializing_if = "String::is_empty")]
        class: String,
    },
    /// A tolerance frame.
    Frame {
        /// [`crate::Characteristic::name`].
        characteristic: String,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        diameter_zone: bool,
        /// As written, mm.
        value: String,
        /// `M` or `L`.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        modifier: Option<String>,
        /// `A`, `A-B`, `A(M)`; three at most.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        datums: Vec<String>,
    },
    /// A datum feature.
    Datum {
        letter: String,
    },
    /// The mean roughness Ra asked for, µm.
    Roughness {
        value: f64,
    },
    Text {
        text: String,
    },
}

/// A note on faces of a part.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Note {
    /// Never used again in the part.
    pub id: u32,
    pub kind: NoteKind,
    /// The faces it is about, by name.
    pub targets: Vec<Reference>,
    /// The plane it is written in ([`NotePlane::id`]).
    pub plane: u32,
    /// From its anchor to the letters, along the axes of the plane, mm.
    pub offset: [f64; 2],
    /// Where on the target it pointed last; it follows the face.
    pub anchor: [f64; 3],
    /// The height of its letters on the part, mm; none: the same on the
    /// screen at every zoom.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub height: Option<f64>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub hidden: bool,
    /// It stays in the part: a drawing is not offered it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub stays: bool,
}

/// A plane notes are written in.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct NotePlane {
    pub id: u32,
    pub name: String,
    pub origin: [f64; 3],
    /// The reading direction and the up of the letters, of length 1.
    pub x: [f64; 3],
    pub y: [f64; 3],
}

impl NotePlane {
    pub fn new(id: u32, name: &str, origin: DVec3, x: DVec3, y: DVec3) -> NotePlane {
        NotePlane {
            id,
            name: name.to_owned(),
            origin: origin.to_array(),
            x: x.to_array(),
            y: y.to_array(),
        }
    }

    pub fn origin(&self) -> DVec3 {
        self.origin.into()
    }

    pub fn x(&self) -> DVec3 {
        self.x.into()
    }

    pub fn y(&self) -> DVec3 {
        self.y.into()
    }

    /// Towards the reader.
    pub fn normal(&self) -> DVec3 {
        self.x().cross(self.y())
    }

    /// `p` moved into the plane, square to it.
    pub fn foot(&self, p: DVec3) -> DVec3 {
        let n = self.normal();
        p - n * (p - self.origin()).dot(n)
    }
}

/// The notes of a part.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct NoteTable {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub planes: Vec<NotePlane>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub notes: Vec<Note>,
    /// The id the last note or plane got.
    pub last: u32,
    /// The view shows only the notes whose plane it looks at.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub facing: bool,
}

impl NoteTable {
    pub fn is_empty(&self) -> bool {
        *self == NoteTable::default()
    }

    pub fn note(&self, id: u32) -> Option<&Note> {
        self.notes.iter().find(|n| n.id == id)
    }

    pub fn plane(&self, id: u32) -> Option<&NotePlane> {
        self.planes.iter().find(|p| p.id == id)
    }

    /// The plane like `plane`, whatever its id and name: the one there is, or
    /// `plane` itself put in. Its id.
    pub fn take_plane(&mut self, mut plane: NotePlane) -> u32 {
        let near = |a: DVec3, b: DVec3| a.abs_diff_eq(b, 1e-9);
        let same = |p: &&NotePlane| {
            let level = (p.origin() - plane.origin()).dot(p.normal()).abs() < 1e-9;
            near(p.x(), plane.x()) && near(p.y(), plane.y()) && level
        };
        if let Some(there) = self.planes.iter().find(same) {
            return there.id;
        }
        self.last += 1;
        plane.id = self.last;
        self.planes.push(plane);
        self.last
    }

    /// Writes `note` over the one of its id, or as a new one when its id is
    /// 0. Its id.
    pub fn put(&mut self, mut note: Note) -> u32 {
        if note.id == 0 {
            self.last += 1;
            note.id = self.last;
        }
        let id = note.id;
        match self.notes.iter_mut().find(|n| n.id == id) {
            Some(old) => *old = note,
            None => self.notes.push(note),
        }
        self.tidy();
        id
    }

    pub fn remove(&mut self, id: u32) {
        self.notes.retain(|n| n.id != id);
        self.tidy();
    }

    /// Planes no note is in go.
    fn tidy(&mut self) {
        let notes = &self.notes;
        self.planes
            .retain(|p| notes.iter().any(|n| n.plane == p.id));
    }

    /// The first letter no datum has: `A`, `B`, ... without `I`, `O` and `Q`,
    /// which are read as numbers.
    pub fn next_letter(&self) -> String {
        let used = |letter: &String| {
            let has = |n: &Note| matches!(&n.kind, NoteKind::Datum { letter: l } if l == letter);
            self.notes.iter().any(has)
        };
        let letters = ('A'..='Z').filter(|c| !"IOQ".contains(*c));
        let mut letters = letters.map(String::from);
        letters.find(|l| !used(l)).unwrap_or_else(|| "AA".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn planes_are_shared_and_go_with_their_last_note() {
        let mut table = NoteTable::default();
        let plane = |z: f64| NotePlane::new(0, "xy", DVec3::Z * z, DVec3::X, DVec3::Y);
        let a = table.take_plane(plane(0.0));
        assert_eq!(table.take_plane(plane(0.0)), a);
        let note = |kind, plane| Note {
            id: 0,
            kind,
            targets: Vec::new(),
            plane,
            offset: [0.0; 2],
            anchor: [0.0; 3],
            height: None,
            hidden: false,
            stays: false,
        };
        let letter = table.next_letter();
        assert_eq!(letter, "A");
        let first = table.put(note(NoteKind::Datum { letter }, a));
        assert_eq!(table.next_letter(), "B");
        let b = table.take_plane(plane(5.0));
        assert_ne!(a, b);
        table.put(note(NoteKind::Text { text: "x".into() }, b));
        table.remove(first);
        assert_eq!(table.planes.len(), 1);
        assert_eq!(table.planes[0].id, b);
    }
}
