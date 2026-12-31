// SPDX-License-Identifier: AGPL-3.0-or-later
//! Names of faces, bodies with their names, and failures as bytes. Texts
//! that are `&'static` in the program are interned when they are read.

use crate::body::{Body, Detail, Failure, Word};
use crate::doc::FeatureId;
use crate::intern;
use crate::naming::{FaceName, Instance, Role, SubRef};
use crate::sketch::ElementId;
use kangal_kernel::stored::{solid, Damaged, Pool, PoolReader, Reader, Writer};

/// The roles by the number they are written with. A role that is missing
/// here is not written: the result it belongs to is not kept.
const ROLES: [Role; 12] = [
    Role::StartCap,
    Role::EndCap,
    Role::Side,
    Role::Chamfer,
    Role::Corner,
    Role::Fillet,
    Role::FilletCorner,
    Role::OtherSide,
    Role::Extracted,
    Role::Imported,
    Role::Bend,
    Role::Facet,
];

/// The longest key or separator that is read.
const LONGEST_KEY: usize = 80;

/// The most keys and separators that are held: several times those of the
/// program. A file with more was not written by it.
const MOST_KEYS: usize = 10_000;

fn read_u32(r: &mut Reader) -> Result<u32, Damaged> {
    u32::try_from(r.number()?).map_err(|_| Damaged("a number too large"))
}

pub(super) fn write_id(w: &mut Writer, id: FeatureId) {
    w.number(id.0);
}

pub(super) fn read_id(r: &mut Reader) -> Result<FeatureId, Damaged> {
    Ok(FeatureId(r.number()?))
}

fn write_role(w: &mut Writer, role: Role) {
    match ROLES.iter().position(|r| *r == role) {
        Some(k) => w.u8(k as u8),
        None => w.spoil(),
    }
}

fn read_role(r: &mut Reader) -> Result<Role, Damaged> {
    Ok(ROLES[r.index(ROLES.len())?])
}

fn write_face(w: &mut Writer, n: &FaceName) {
    write_id(w, n.feature);
    write_role(w, n.role);
    w.number(n.element.0.into());
    w.number(n.piece.into());
    w.flag(n.instance.is_some());
    if let Some(i) = n.instance {
        write_id(w, i.of);
        w.number(i.number.into());
    }
}

fn read_face(r: &mut Reader) -> Result<FaceName, Damaged> {
    Ok(FaceName {
        feature: read_id(r)?,
        role: read_role(r)?,
        element: ElementId(read_u32(r)?),
        piece: read_u32(r)?,
        instance: if r.flag()? {
            Some(Instance {
                of: read_id(r)?,
                number: read_u32(r)?,
            })
        } else {
            None
        },
        seen: None,
    })
}

pub(super) fn write_body(w: &mut Writer, pool: &mut Pool, b: &Body) {
    solid::write(w, pool, &b.solid);
    w.index(b.faces.len());
    b.faces.iter().for_each(|n| write_face(w, n));
    w.index(b.merged.len());
    for (face, name) in &b.merged {
        w.index(*face);
        write_face(w, name);
    }
    w.index(b.lone.len());
    for (sub, name) in &b.lone {
        let (kind, k) = match *sub {
            SubRef::Face(k) => (0, k),
            SubRef::Edge(k) => (1, k),
            SubRef::Vertex(k) => (2, k),
        };
        w.u8(kind);
        w.index(k);
        write_face(w, name);
    }
}

pub(super) fn read_body(r: &mut Reader, pool: &PoolReader) -> Result<Body, Damaged> {
    let solid = solid::read(r, pool)?;
    let (faces, edges, vertices) = (solid.faces.len(), solid.edges.len(), solid.vertices.len());
    let names = r.list(5, read_face)?;
    if names.len() != faces {
        return Err(Damaged("names and faces that do not match"));
    }
    let merged = r.list(6, |r| Ok((r.index(faces)?, read_face(r)?)))?;
    let lone = r.list(7, |r| {
        let sub = match r.u8()? {
            0 => SubRef::Face(r.index(faces)?),
            1 => SubRef::Edge(r.index(edges)?),
            2 => SubRef::Vertex(r.index(vertices)?),
            _ => return Err(Damaged("a name of an unknown kind")),
        };
        Ok((sub, read_face(r)?))
    })?;
    Ok(Body {
        solid,
        faces: names,
        merged,
        lone,
    })
}

fn write_key(w: &mut Writer, key: &str) {
    if key.len() > LONGEST_KEY {
        w.spoil();
    }
    w.text(key);
}

fn read_key(r: &mut Reader) -> Result<&'static str, Damaged> {
    let text = r.text()?;
    if text.len() > LONGEST_KEY {
        return Err(Damaged("a key too long"));
    }
    intern::text_within(text, MOST_KEYS).ok_or(Damaged("too many keys"))
}

pub(super) fn write_failure(w: &mut Writer, f: &Failure) {
    write_key(w, f.key);
    w.flag(f.detail.is_some());
    if let Some(Detail(words)) = &f.detail {
        w.index(words.len());
        words.iter().for_each(|x| write_word(w, x));
    }
}

pub(super) fn read_failure(r: &mut Reader) -> Result<Failure, Damaged> {
    Ok(Failure {
        key: read_key(r)?,
        detail: if r.flag()? {
            Some(Detail(r.list(2, read_word)?))
        } else {
            None
        },
    })
}

fn write_word(w: &mut Writer, word: &Word) {
    match word {
        Word::Face {
            id,
            feature,
            role,
            element,
            piece,
            instance,
        } => {
            w.u8(0);
            write_id(w, *id);
            w.text(feature);
            write_role(w, *role);
            w.number((*element).into());
            w.number((*piece).into());
            w.flag(instance.is_some());
            if let Some((number, of, name)) = instance {
                w.number((*number).into());
                write_id(w, *of);
                w.text(name);
            }
        }
        Word::Feature { id, name } => {
            w.u8(1);
            write_id(w, *id);
            w.text(name);
        }
        Word::Element(id) => {
            w.u8(2);
            w.number((*id).into());
        }
        Word::Raw(text) => {
            w.u8(3);
            w.text(text);
        }
        Word::Sep(text) => {
            w.u8(4);
            write_key(w, text);
        }
        Word::Key(key) => {
            w.u8(5);
            write_key(w, key);
        }
        // A broken formula is found anew at every update, never by a step.
        Word::Formula(_) => w.spoil(),
    }
}

fn read_word(r: &mut Reader) -> Result<Word, Damaged> {
    Ok(match r.u8()? {
        0 => Word::Face {
            id: read_id(r)?,
            feature: r.text()?.to_owned(),
            role: read_role(r)?,
            element: read_u32(r)?,
            piece: read_u32(r)?,
            instance: if r.flag()? {
                Some((read_u32(r)?, read_id(r)?, r.text()?.to_owned()))
            } else {
                None
            },
        },
        1 => Word::Feature {
            id: read_id(r)?,
            name: r.text()?.to_owned(),
        },
        2 => Word::Element(read_u32(r)?),
        3 => Word::Raw(r.text()?.to_owned()),
        4 => Word::Sep(read_key(r)?),
        5 => Word::Key(read_key(r)?),
        _ => return Err(Damaged("a word of an unknown kind")),
    })
}
