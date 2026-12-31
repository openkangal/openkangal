// SPDX-License-Identifier: AGPL-3.0-or-later
//! One plate of the window Print Plate as a file: 3MF with an object for each
//! part and its supports marked as such, or STL with all of it in one skin.

use super::plate_piece::{Piece, Stood};
use crate::export::threemf::{encode_plate, turn, PlateItem, PlatePart};
use crate::export::{encode, Body, Format};
use kangal_kernel::geom::{Mesh, Tri};
use kangal_make::nest::Laid;
use kangal_make::printing::plate::Tri3;

/// The names of supports and of what lies under a print.
pub(super) struct Names {
    pub supports: String,
    pub foot: String,
}

fn mesh(tris: impl IntoIterator<Item = Tri3>) -> Mesh {
    let tri = |p: Tri3| Tri {
        p,
        normal: (p[1] - p[0]).cross(p[2] - p[0]).normalize_or_zero(),
        face: 0,
    };
    Mesh {
        tris: tris.into_iter().map(tri).collect(),
        ..Mesh::default()
    }
}

fn body(name: &str, tris: &[Tri3]) -> Body {
    Body {
        name: name.to_owned(),
        mesh: mesh(tris.iter().copied()),
        beams: None,
        appearance: None,
    }
}

/// `laid`: the copies on this plate, by the numbers of `pieces`.
pub(super) fn three_mf(pieces: &[Piece], laid: &[Laid], names: &Names) -> Vec<u8> {
    let part = |p: &Piece| {
        let of = |f: fn(&Stood) -> &[Tri3]| p.made.as_ref().map_or(&[][..], f);
        let helps = [
            (&names.supports, of(|s| &s.supports)),
            (&names.foot, of(|s| &s.foot)),
        ];
        let there = helps.into_iter().filter(|h| !h.1.is_empty());
        PlatePart {
            name: p.name.clone(),
            part: body(&p.name, of(|s| &s.part)),
            helps: there.map(|(name, tris)| body(name, tris)).collect(),
        }
    };
    let parts: Vec<PlatePart> = pieces.iter().map(part).collect();
    let item = |l: &Laid| PlateItem {
        part: l.part,
        turn: l.turn,
        at: l.at.extend(0.0),
    };
    let items: Vec<PlateItem> = laid.iter().map(item).collect();
    encode_plate(&parts, &items)
}

pub(super) fn stl(pieces: &[Piece], laid: &[Laid]) -> Vec<u8> {
    let copy = |l: &Laid| {
        let (turn, at) = (turn(l.turn), l.at.extend(0.0));
        let own = pieces[l.part].made.iter();
        let tris = own.flat_map(|s| s.part.iter().chain(&s.supports).chain(&s.foot));
        Body {
            name: pieces[l.part].name.clone(),
            mesh: mesh(tris.map(|t| t.map(|p| turn * p + at))),
            beams: None,
            appearance: None,
        }
    };
    let all: Vec<Body> = laid.iter().map(copy).collect();
    encode(Format::StlBinary, &all)
}
