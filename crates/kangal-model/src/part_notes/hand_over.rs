// SPDX-License-Identifier: AGPL-3.0-or-later
//! The notes of a part for its drawing and for a STEP file. One that is lost
//! goes to neither (docs/design/part-notes.md).

use super::{deviations, shown, Direction, Face, NoteKind, Shown};
use crate::build::Build;
use crate::doc::{Document, FeatureId};
use crate::drawing_dim::NoteKind as Drawn;
use crate::drawing_part_notes::{About, PartNote};
use crate::export::step::notes::{FaceOf, Off, Says, StepNote};
use crate::units::UnitSystem;
use kangal_notes::motions::Element;
use kangal_notes::DatumRef;

/// The notes a drawing of `doc` can take.
pub fn for_drawing(doc: &Document, build: &Build, units: Option<UnitSystem>) -> Vec<PartNote> {
    let all = shown(doc, build, units);
    let all = all.into_iter().filter(|s| s.lost.is_none());
    // One taken over before it was marked is kept up to date still.
    all.map(drawn).collect()
}

fn drawn(s: Shown) -> PartNote {
    let measured = s.measured.map(|m| m.direction);
    let about = match (measured, s.faces.first().and_then(|f| f.element)) {
        (Some(Direction::Along(d)), _) => About::Along(d),
        (_, Some(Element::Axis { along, .. })) => About::Round(along),
        (_, Some(Element::Plane { normal, .. })) => About::Flat(normal),
        _ => About::Other,
    };
    let kind = match s.note.kind {
        NoteKind::Frame {
            characteristic,
            diameter_zone,
            value,
            modifier,
            datums,
        } => Drawn::Frame {
            characteristic,
            diameter_zone,
            value,
            datums,
            modifier,
            all_around: false,
            second: None,
            marks: Vec::new(),
            ball_zone: false,
            above: match s.faces.len() {
                0 | 1 => String::new(),
                n => format!("{n}x"),
            },
            below: String::new(),
        },
        NoteKind::Datum { letter } => Drawn::Datum { letter },
        _ => Drawn::Said { text: s.said },
    };
    PartNote {
        id: s.note.id,
        stays: s.note.stays,
        kind,
        at: s.anchor,
        about,
    }
}

/// The notes a STEP file of `doc` can hold, when its bodies are written in
/// the order `bodies`. Surface textures and texts have no place in it.
pub fn for_step(doc: &Document, build: &Build, bodies: &[FeatureId]) -> Vec<StepNote> {
    let all = shown(doc, build, None);
    let all = all.iter().filter(|s| s.lost.is_none());
    all.filter_map(|s| stated(s, build, bodies)).collect()
}

fn stated(s: &Shown, build: &Build, bodies: &[FeatureId]) -> Option<StepNote> {
    let of = |f: &Face| -> Option<FaceOf> {
        let feature = build.shapes[f.shape].feature;
        let body = bodies.iter().position(|b| *b == feature)?;
        Some((body, f.face))
    };
    let mut faces: Vec<FaceOf> = s.faces.iter().map(of).collect::<Option<_>>()?;
    if faces.is_empty() {
        return None;
    }
    let says = match &s.note.kind {
        NoteKind::Size { class, .. } => {
            let measured = s.measured?;
            let off = match deviations(&s.note.kind, measured.value) {
                Ok(Some((upper, lower))) if upper > lower => match read_class(class) {
                    Some((letters, hole, grade)) => Off::Class(letters, hole, grade),
                    None => Off::Limits(lower, upper),
                },
                _ => Off::Unsaid,
            };
            let value = measured.value;
            match measured.direction {
                Direction::Across(_) => Says::Diameter { value, off },
                Direction::Along(_) => Says::Distance {
                    to: vec![faces.pop()?],
                    value,
                    off,
                },
            }
        }
        NoteKind::Datum { letter } => Says::Datum {
            letter: letter.clone(),
        },
        NoteKind::Frame {
            characteristic,
            diameter_zone,
            value,
            modifier,
            datums,
        } => {
            let letter = |m: &str| m.trim().chars().next();
            let datum = |d: &String| {
                let read = DatumRef::read(d);
                let letters = read.letters().map(str::to_owned).collect();
                let modifier = read.modifier.and_then(|m| letter(m.letter()));
                (letters, modifier)
            };
            Says::Tolerance {
                characteristic: characteristic.clone(),
                value: value.trim().replace(',', ".").parse().ok()?,
                round: *diameter_zone,
                modifier: modifier.as_deref().and_then(letter),
                datums: datums.iter().map(datum).collect(),
            }
        }
        NoteKind::Roughness { .. } | NoteKind::Text { .. } => return None,
    };
    Some(StepNote { faces, says })
}

/// The letters, whether it is a hole's, and the grade of a class (`H7`).
fn read_class(class: &str) -> Option<(String, bool, String)> {
    let of = kangal_standard::iso286::ToleranceClass::parse(class).ok()?;
    let hole = of.is_hole();
    Some((of.position, hole, of.grade.to_string()))
}
