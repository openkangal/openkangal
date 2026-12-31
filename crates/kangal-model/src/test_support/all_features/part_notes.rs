// SPDX-License-Identifier: AGPL-3.0-or-later
//! One note of every kind on a face of the pad.

use crate::doc::{FeatureId, Reference};
use crate::naming::{FaceName, Role, SubName};
use crate::part_notes::{Note, NoteKind, NotePlane, NoteTable};
use crate::sketch::ElementId;
use glam::DVec3;

pub(super) fn notes(pad: FeatureId) -> NoteTable {
    let mut table = NoteTable::default();
    let flat = NotePlane::new(0, "xy", DVec3::ZERO, DVec3::X, DVec3::Y);
    let plane = table.take_plane(flat);
    let kinds = [
        NoteKind::Size {
            upper: Some(0.1),
            lower: Some(-0.1),
            class: String::new(),
        },
        NoteKind::Size {
            upper: None,
            lower: None,
            class: "H7".into(),
        },
        NoteKind::Datum { letter: "A".into() },
        NoteKind::Frame {
            characteristic: "Position".into(),
            diameter_zone: true,
            value: "0.1".into(),
            modifier: Some("M".into()),
            datums: vec!["A".into()],
        },
        NoteKind::Roughness { value: 1.6 },
        NoteKind::Text {
            text: "No burrs".into(),
        },
    ];
    let face = Reference::Sub(SubName::Face(FaceName {
        feature: pad,
        role: Role::EndCap,
        element: ElementId(1),
        piece: 0,
        instance: None,
        seen: None,
    }));
    for (i, kind) in kinds.into_iter().enumerate() {
        table.put(Note {
            id: 0,
            kind,
            targets: vec![face.clone()],
            plane,
            offset: [15.0, 10.0 * i as f64],
            anchor: [0.0, 0.0, 10.0],
            height: (i == 0).then_some(3.5),
            hidden: i == 5,
            stays: i == 5,
        });
    }
    table.facing = true;
    table
}
