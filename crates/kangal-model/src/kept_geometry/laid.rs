// SPDX-License-Identifier: AGPL-3.0-or-later
//! The plies of a layup on their surface, for a computation in another
//! process (docs/design/simulation-jobs.md, "A study in the worker"). Both
//! ends are the same program, so there is no version: this is in no file.

use super::names::{read_body, write_body};
use crate::layup::Laid;
use glam::DVec3;
use kangal_composite::PlyMaterial;
use kangal_kernel::stored::{Damaged, Pool, PoolReader, Reader, Writer};
use kangal_layup::area::Area;
use kangal_layup::rosette::{Rosette, Turns};
use kangal_layup::skin::Skin;
use kangal_layup::zones::LaidPly;
use kangal_layup::Allowance;
use serde::{Deserialize, Serialize};
use std::sync::Arc;

/// All that is no curve or surface.
#[derive(Serialize, Deserialize)]
struct Head {
    turned: bool,
    materials: Vec<PlyMaterial>,
    names: Vec<String>,
    plies: Vec<LaidPly>,
    pieces: Vec<Vec<Area>>,
    /// Beyond the border and beyond the joints, mm.
    allowance: [f64; 2],
    /// Of the edges of cores, degrees.
    slant: f64,
}

/// Writes `laid`.
pub fn write(w: &mut Writer, laid: &Laid) {
    let head = Head {
        turned: laid.skin.is_turned(),
        materials: laid.materials.clone(),
        names: laid.names.clone(),
        plies: laid.plies.clone(),
        pieces: laid.pieces.clone(),
        allowance: [laid.allowance.border, laid.allowance.joint],
        slant: laid.slant,
    };
    match serde_json::to_string(&head) {
        Ok(text) => w.text(&text),
        Err(_) => w.spoil(),
    }
    let mut pool = Pool::default();
    let mut own = Writer::default();
    write_body(&mut own, &mut pool, &laid.sheet);
    write_rosette(&mut own, &mut pool, &laid.rosette);
    pool.write(w);
    match own.finish() {
        Some(bytes) => w.records([bytes.as_slice()].into_iter()),
        None => w.spoil(),
    }
}

fn write_rosette(own: &mut Writer, pool: &mut Pool, rosette: &Rosette) {
    let (base, turns) = match rosette {
        Rosette::Turned { base, table } => (&**base, &table.0[..]),
        other => (other, &[][..]),
    };
    own.index(turns.len());
    for (at, angle) in turns {
        own.vec3(*at);
        own.f64(*angle);
    }
    match base {
        Rosette::Direction(d) => {
            own.index(0);
            own.vec3(*d);
        }
        Rosette::Along(curves) => {
            own.index(1);
            own.index(curves.len());
            for (curve, [from, to]) in curves {
                own.place(pool.curve(curve));
                own.f64(*from);
                own.f64(*to);
            }
        }
        Rosette::Round { through, axis } => {
            own.index(2);
            own.vec3(*through);
            own.vec3(*axis);
        }
        Rosette::Radial { from, axis } => {
            own.index(3);
            own.vec3(*from);
            own.flag(axis.is_some());
            own.vec3(axis.unwrap_or(DVec3::ZERO));
        }
        // One table is made on what is none.
        Rosette::Turned { .. } => own.spoil(),
    }
}

fn read_rosette(own: &mut Reader, pool: &PoolReader) -> Result<Rosette, Damaged> {
    // A place and an angle are 32 bytes.
    let turns = own.list(32, |r| Ok((r.vec3()?, r.f64()?)))?;
    let base = match own.index(4)? {
        0 => Rosette::Direction(own.vec3()?),
        // A place and two numbers take at least so many bytes.
        1 => Rosette::Along(own.list(17, |r| {
            let curve = pool.curves[r.index(pool.curves.len())?].clone();
            Ok((curve, [r.f64()?, r.f64()?]))
        })?),
        2 => Rosette::Round {
            through: own.vec3()?,
            axis: own.vec3()?,
        },
        _ => {
            let from = own.vec3()?;
            let (has, axis) = (own.flag()?, own.vec3()?);
            Rosette::Radial {
                from,
                axis: has.then_some(axis),
            }
        }
    };
    Ok(match turns.is_empty() {
        true => base,
        false => Rosette::Turned {
            base: Box::new(base),
            table: Turns(turns),
        },
    })
}

/// What [`write()`] wrote.
pub fn read(r: &mut Reader) -> Result<Laid, Damaged> {
    let head: Head =
        serde_json::from_str(r.text()?).map_err(|_| Damaged("plies without their head"))?;
    let pool = PoolReader::read(r)?;
    let records = r.records()?;
    let mut own = Reader::new(records.first().ok_or(Damaged("no surface of plies"))?);
    let sheet = read_body(&mut own, &pool)?;
    let rosette = read_rosette(&mut own, &pool)?;
    own.end()?;
    let skin = Skin::new(&sheet.solid, head.turned);
    let [border, joint] = head.allowance;
    Ok(Laid {
        skin: skin.map_err(|_| Damaged("a surface that takes no plies"))?,
        sheet: Arc::new(sheet),
        rosette,
        materials: head.materials,
        names: head.names,
        plies: head.plies,
        pieces: head.pieces,
        allowance: Allowance { border, joint },
        source: None,
        slant: head.slant,
        // Told where the layup is built; no study asks for it.
        ends: Vec::new(),
        kept: Vec::new(),
        in_field: Vec::new(),
        seamed: Vec::new(),
    })
}
