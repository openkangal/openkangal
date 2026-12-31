// SPDX-License-Identifier: AGPL-3.0-or-later
//! The description of the `.kpart` format ([`TYPES`]), joined from one file
//! per family of types.

mod artisan;
mod bar_frame;
mod bladed_wheel;
mod cable_bundle;
mod document;
mod form_finding;
mod freeform;
mod gsd;
mod imported;
mod layup;
mod lens;
mod mould_holes;
mod organisation;
mod parameters;
mod part_notes;
mod pipes;
mod placed;
mod reference;
mod sheet_metal;
mod sketch;
mod solid;
mod standard_part;
mod surface_ops;
mod surface_options;
mod texture;
mod volute;
mod wireframe;

use super::{Ty, TypeDef};
pub(crate) use artisan::ARTISAN;
use bar_frame::BAR_FRAME;
use bladed_wheel::BLADED_WHEEL;
use cable_bundle::CABLE_BUNDLE;
use document::DOCUMENT;
use form_finding::FORM_FINDING;
use freeform::FREEFORM;
use gsd::GSD;
use imported::IMPORTED;
use layup::LAYUP;
use lens::LENS;
use mould_holes::MOULD_HOLES;
use organisation::ORGANISATION;
use parameters::PARAMETERS;
use part_notes::PART_NOTES;
use pipes::PIPES;
use placed::PLACED;
use reference::REFERENCE;
use sheet_metal::SHEET_METAL;
use sketch::SKETCH;
use solid::SOLID;
use standard_part::STANDARD_PART;
use surface_ops::SURFACE_OPS;
use surface_options::SURFACE_OPTIONS;
use texture::TEXTURE;
use volute::VOLUTE;
use wireframe::WIREFRAME;

const STR: &Ty = &Ty::Str;
const NUM: &Ty = &Ty::Num;
const UINT: &Ty = &Ty::Uint;
const VEC2: &Ty = &Ty::Vec2;
const REF: Ty = Ty::Obj("Ref");
const LIMIT: Ty = Ty::Obj("Limit");
/// An edge or vertex name: the faces that meet there, numbered or not.
const MEET: Ty = Ty::Either(&[Ty::Arr(&Ty::Obj("FaceName")), Ty::Obj("NumberedMeet")]);

/// The parts of [`TYPES`], one per file.
const PARTS: &[&[TypeDef]] = &[
    DOCUMENT,
    ORGANISATION,
    ARTISAN,
    PARAMETERS,
    REFERENCE,
    SKETCH,
    SOLID,
    WIREFRAME,
    IMPORTED,
    GSD,
    SHEET_METAL,
    FREEFORM,
    TEXTURE,
    SURFACE_OPS,
    BLADED_WHEEL,
    VOLUTE,
    LENS,
    MOULD_HOLES,
    CABLE_BUNDLE,
    PIPES,
    STANDARD_PART,
    BAR_FRAME,
    LAYUP,
    SURFACE_OPTIONS,
    FORM_FINDING,
    PLACED,
    PART_NOTES,
];

/// The number of entries of `parts`.
pub(crate) const fn count(parts: &[&[TypeDef]]) -> usize {
    let (mut n, mut part) = (0, 0);
    while part < parts.len() {
        n += parts[part].len();
        part += 1;
    }
    n
}

/// The entries of `parts`, one after the other.
pub(crate) const fn joined<const N: usize>(parts: &[&[TypeDef]]) -> [TypeDef; N] {
    let mut all = [parts[0][0]; N];
    let (mut n, mut part) = (0, 0);
    while part < parts.len() {
        let mut entry = 0;
        while entry < parts[part].len() {
            all[n] = parts[part][entry];
            n += 1;
            entry += 1;
        }
        part += 1;
    }
    all
}

/// The envelope is the first entry; the others follow in reading order.
pub const TYPES: &[TypeDef] = &joined::<{ count(PARTS) }>(PARTS);

pub fn type_def(name: &str) -> Option<&'static TypeDef> {
    TYPES.iter().find(|t| t.name == name)
}
