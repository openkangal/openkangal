// SPDX-License-Identifier: AGPL-3.0-or-later
//! The notes of a part in space (docs/design/part-notes.md): what each says
//! now, where it points and what is wrong with it. A size is measured on the
//! solid at every update and never typed; a note whose face is gone stays
//! where it was, marked as lost.

mod hand_over;
mod measured;
mod outline;
mod strokes;

pub use hand_over::{for_drawing, for_step};
pub use kangal_notes::{
    frame_check, motions, sight, Characteristic, Note, NoteKind, NotePlane, NoteTable,
};
pub use measured::{measure, Direction, Measured};
pub use outline::{letters_missing, outlines, Outline};
pub use strokes::{lines, strokes, Eye};

use crate::build::Build;
use crate::doc::{Document, FeatureKind, HoleTolerance, Reference};
use crate::drafting_symbols::Style;
use crate::naming::{SubName, SubRef};
use crate::units::UnitSystem;
use frame_check::{Known, Place, Said, Wrong};
use glam::DVec3;
use kangal_kernel::surface::Surface;
use kangal_notes::{DatumRef, Material};
use motions::Element;

/// A face a note is on, in the solid as it is now.
#[derive(Clone, Debug, PartialEq)]
pub struct Face {
    /// The shape among those of the build, and its face.
    pub shape: usize,
    pub face: usize,
    /// The plane, axis or middle it is or has.
    pub element: Option<Element>,
    /// A round face: its radius.
    pub radius: Option<f64>,
}

/// A note as it is now.
#[derive(Clone, Debug, PartialEq)]
pub struct Shown {
    pub note: Note,
    pub plane: NotePlane,
    /// The point of the target it points at.
    pub anchor: DVec3,
    pub faces: Vec<Face>,
    /// What it says of the size comes from the hole it is on.
    pub from_hole: bool,
    /// What a size measures; `None` for the others and for one that is lost.
    pub measured: Option<Measured>,
    /// What it says, a line break between lines: `Ø25 H7`.
    pub said: String,
    /// Why it cannot be read off the part any more (an i18n key).
    pub lost: Option<&'static str>,
    /// What is wrong with a frame.
    pub wrong: Vec<Wrong>,
}

/// The face `target` is in `build`.
pub fn face_of(build: &Build, target: &Reference) -> Result<Face, &'static str> {
    let Reference::Sub(name @ SubName::Face(of)) = target else {
        return Err("err_note_face");
    };
    let body = build.home(of.feature);
    let at = build.shapes.iter().position(|s| s.feature == body);
    let shape = at.ok_or("note_face_gone")?;
    let solid = &build.shapes[shape].solid;
    let Ok(SubRef::Face(face)) = build.shapes[shape].resolve(name) else {
        return Err("note_face_gone");
    };
    let surface = &solid.faces.get(face).ok_or("note_face_gone")?.surface;
    let (element, radius) = match surface {
        Surface::Plane(p) => {
            let (at, normal) = (p.origin, p.normal());
            (Some(Element::Plane { at, normal }), None)
        }
        Surface::Cylinder(c) => {
            let (at, along) = (c.frame.origin, c.frame.z);
            (Some(Element::Axis { at, along }), Some(c.radius))
        }
        Surface::Cone(c) => {
            let (at, along) = (c.frame.origin, c.frame.z);
            (Some(Element::Axis { at, along }), None)
        }
        Surface::Sphere(s) => (Some(Element::Point(s.frame.origin)), Some(s.radius)),
        _ => (None, None),
    };
    Ok(Face {
        shape,
        face,
        element,
        radius,
    })
}

/// A size without a tolerance of its own on the bore of a hole that has one
/// says the hole's: one truth, not two.
fn of_hole(doc: &Document, note: &Note, faces: &[Face]) -> Option<NoteKind> {
    let NoteKind::Size {
        upper: None,
        lower: None,
        class,
    } = &note.kind
    else {
        return None;
    };
    let (true, [target], [face]) = (class.is_empty(), note.targets.as_slice(), faces) else {
        return None;
    };
    let Reference::Sub(SubName::Face(name)) = target else {
        return None;
    };
    let FeatureKind::Hole(hole) = &doc.feature(name.feature)?.kind else {
        return None;
    };
    // The bore, not its recess.
    if (2.0 * face.radius? - hole.diameter).abs() > 1e-6 {
        return None;
    }
    Some(match hole.tolerance.as_ref()? {
        HoleTolerance::Deviations { upper, lower } => NoteKind::Size {
            upper: Some(*upper),
            lower: Some(*lower),
            class: String::new(),
        },
        HoleTolerance::Class(class) => NoteKind::Size {
            upper: None,
            lower: None,
            class: class.clone(),
        },
    })
}

/// The point of the first face nearest to `last`.
fn anchor(build: &Build, faces: &[Face], last: DVec3) -> Option<DVec3> {
    use kangal_kernel::measure::{closest, Target};
    let of = faces.first()?;
    let solid = &build.shapes[of.shape].solid;
    let face = Target::Face {
        solid,
        face: of.face,
    };
    closest(&Target::Point(last), &face).map(|c| c.b)
}

/// The datums of `doc` with where they are.
fn datums(doc: &Document, build: &Build) -> Vec<Known> {
    let of = |n: &Note| {
        let NoteKind::Datum { letter } = &n.kind else {
            return None;
        };
        let faces: Vec<Face> = (n.targets.iter())
            .filter_map(|t| face_of(build, t).ok())
            .collect();
        Some(Known {
            letter: letter.clone(),
            size: has_size(&faces),
            elements: faces.iter().filter_map(|f| f.element).take(1).collect(),
        })
    };
    doc.state.notes.notes.iter().filter_map(of).collect()
}

/// Has what `faces` are a size, as a hole or two parallel faces?
fn has_size(faces: &[Face]) -> Option<bool> {
    match faces {
        [] => None,
        [one] => Some(one.radius.is_some()),
        many => Some(many.iter().all(|f| f.radius.is_some()) || measure(many).is_ok()),
    }
}

/// The part's size, mm.
fn size_of(build: &Build) -> f64 {
    let boxes = build.shapes.iter().filter_map(|s| s.extents());
    let all = boxes.reduce(|(a, b), (c, d)| (a.min(c), b.max(d)));
    all.map_or(100.0, |(lo, hi)| lo.distance(hi).max(1.0))
}

/// What is wrong with the frame `kind` on `faces`.
fn faults(kind: &NoteKind, faces: &[Face], known: &[Known], part: f64) -> Vec<Wrong> {
    let NoteKind::Frame {
        characteristic,
        diameter_zone,
        value,
        modifier,
        datums,
    } = kind
    else {
        return Vec::new();
    };
    let datums: Vec<DatumRef> = datums.iter().map(|d| DatumRef::read(d)).collect();
    let said = Said {
        characteristic: Characteristic::of_name(characteristic).unwrap_or(Characteristic::Position),
        round_zone: *diameter_zone,
        value,
        modifier: modifier.as_deref().and_then(Material::of_letter),
        datums: &datums,
    };
    // Several faces are a pattern, whose places need not agree.
    let zone = match faces {
        [one] => one.element,
        _ => None,
    };
    let place = Place {
        known: Some(known),
        count: Some(faces.len()).filter(|&n| n > 0),
        size: has_size(faces),
        zone,
        part,
    };
    frame_check::check(&said, &place)
}

/// What `note` is now; `style` writes its lengths.
fn shown_one(
    note: &Note,
    table: &NoteTable,
    (doc, build): (&Document, &Build),
    known: &[Known],
    (part, style): (f64, &Style),
) -> Option<Shown> {
    let plane = table.plane(note.plane)?.clone();
    let faces: Result<Vec<Face>, &'static str> =
        (note.targets.iter()).map(|t| face_of(build, t)).collect();
    let mut lost = faces.as_ref().err().copied();
    let faces = faces.unwrap_or_default();
    let mut note = note.clone();
    let held = of_hole(doc, &note, &faces);
    let from_hole = held.is_some();
    if let Some(kind) = held {
        note.kind = kind;
    }
    let measured = match &note.kind {
        NoteKind::Size { .. } if lost.is_none() => match measure(&faces) {
            Ok(measured) => Some(measured),
            Err(why) => {
                lost = Some(why);
                None
            }
        },
        _ => None,
    };
    let last = DVec3::from(note.anchor);
    let anchor = anchor(build, &faces, last).unwrap_or(last);
    let said = said(&note.kind, measured.as_ref(), style);
    Some(Shown {
        plane,
        anchor,
        measured,
        said,
        wrong: faults(&note.kind, &faces, known, part),
        faces,
        lost,
        from_hole,
        note,
    })
}

/// Every note of `doc` as `build` has it, in `units`.
pub fn shown(doc: &Document, build: &Build, units: Option<UnitSystem>) -> Vec<Shown> {
    let table = &doc.state.notes;
    if table.notes.is_empty() {
        return Vec::new();
    }
    let (known, part) = (datums(doc, build), size_of(build));
    let style = Style::default().written_in(units);
    let of = |n: &Note| shown_one(n, table, (doc, build), &known, (part, &style));
    table.notes.iter().filter_map(of).collect()
}

/// `note` as if it were in the part already, for its window. Its plane may
/// be one the part does not have yet.
pub fn preview(
    doc: &Document,
    build: &Build,
    note: &Note,
    plane: &NotePlane,
    units: Option<UnitSystem>,
) -> Option<Shown> {
    let mut table = NoteTable::default();
    table.planes.push(NotePlane {
        id: note.plane,
        ..plane.clone()
    });
    let style = Style::default().written_in(units);
    let known = datums(doc, build);
    shown_one(note, &table, (doc, build), &known, (size_of(build), &style))
}

/// `+0.021`, `-0.05`, `0`.
fn signed(v: f64, style: &Style) -> String {
    let text = style.in_unit(v, 0.001);
    match v > 0.0 && !text.starts_with('+') {
        true => format!("+{text}"),
        false => text,
    }
}

/// What a note says in words.
fn said(kind: &NoteKind, measured: Option<&Measured>, style: &Style) -> String {
    match kind {
        NoteKind::Size {
            upper,
            lower,
            class,
        } => {
            let Some(measured) = measured else {
                return "?".to_owned();
            };
            let mut text = measured.sign.to_owned() + &style.length(measured.value);
            if !class.is_empty() {
                text.push_str(&format!(" {class}"));
            }
            match (upper, lower) {
                (Some(u), Some(l)) if (u + l).abs() < 1e-12 && *u > 0.0 => {
                    text.push_str(&format!(" \u{b1}{}", style.in_unit(*u, 0.001)));
                }
                (Some(u), Some(l)) => {
                    let (u, l) = (signed(*u, style), signed(*l, style));
                    text.push_str(&format!(" {u} / {l}"));
                }
                _ => {}
            }
            text
        }
        NoteKind::Frame {
            characteristic,
            value,
            datums,
            ..
        } => {
            let mut text = format!("{characteristic} {value}");
            for d in datums {
                text.push_str(&format!(" {d}"));
            }
            text
        }
        NoteKind::Datum { letter } => letter.clone(),
        NoteKind::Roughness { value } => format!("Ra {value}"),
        NoteKind::Text { text } => text.clone(),
    }
}

/// The deviations `(upper, lower)` of a size, mm, from its class or as
/// typed; `None` when nothing is said.
pub fn deviations(kind: &NoteKind, value: f64) -> Result<Option<(f64, f64)>, &'static str> {
    let NoteKind::Size {
        upper,
        lower,
        class,
    } = kind
    else {
        return Ok(None);
    };
    if !class.is_empty() {
        let of = kangal_standard::iso286::deviations(class, value);
        return of.map(Some).map_err(|_| "err_note_class");
    }
    match (upper, lower) {
        (Some(u), Some(l)) if u >= l => Ok(Some((*u, *l))),
        (Some(_), Some(_)) => Err("err_tolerance_order"),
        (None, None) => Ok(None),
        _ => Err("err_note_both"),
    }
}
