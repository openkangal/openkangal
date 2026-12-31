// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the graph of an Artisan feature published, as bytes: the numbers
//! formulas read, the points patterns read, how each block went. Not the
//! geometry its reference blocks read: that is in the part.

use crate::artisan::{parameter_in, PointOutput, Preview, Results};
use crate::artisan_dimension::Write;
use crate::item::Bought;
use crate::params::expr::stored_ref;
use glam::DVec3;
use kangal_artisan::{NodeId, NodeState};
use kangal_kernel::stored::{Damaged, Reader, Writer};

pub(super) fn write(w: &mut Writer, r: &Results) {
    w.index(r.numbers.len());
    for (path, value) in &r.numbers {
        w.text(path);
        w.f64(*value);
    }
    w.index(r.points.len());
    for o in &r.points {
        w.number(o.id.into());
        w.text(&o.name);
        w.index(o.points.len());
        o.points.iter().for_each(|p| w.vec3(*p));
    }
    w.index(r.states.len());
    for (node, state) in &r.states {
        w.number(node.0.into());
        match state {
            NodeState::Ok => w.u8(0),
            NodeState::Warning(texts) => {
                w.u8(1);
                w.index(texts.len());
                texts.iter().for_each(|t| w.text(t));
            }
            NodeState::Error(text) => {
                w.u8(2);
                w.text(text);
            }
            NodeState::Stale => w.u8(3),
        }
    }
    w.flag(r.error.is_some());
    if let Some(e) = &r.error {
        w.text(e);
    }
    w.index(r.previews.len());
    for p in &r.previews {
        w.number(p.node.0.into());
        w.text(&p.port);
        w.number(p.items as u64);
        w.index(p.summaries.len());
        p.summaries.iter().for_each(|t| w.text(t));
        w.flag(p.bounds.is_some());
        if let Some((lo, hi)) = p.bounds {
            w.vec3(lo);
            w.vec3(hi);
        }
    }
    w.index(r.writes.len());
    for x in &r.writes {
        w.number(x.node.0.into());
        w.text(&stored_ref(&x.target));
        w.f64(x.value);
    }
    w.f64(r.took);
}

/// The items of catalogues a graph uses.
pub(super) fn write_bought(w: &mut Writer, all: &[Bought]) {
    w.index(all.len());
    for b in all {
        for t in [&b.name, &b.maker, &b.order, &b.kind] {
            w.text(t);
        }
        w.f64(b.count);
        w.flag(b.mass.is_some());
        w.f64(b.mass.unwrap_or_default());
        let price = serde_json::to_string(&b.price);
        w.text(&price.expect("a price is plain data"));
    }
}

pub(super) fn read_bought(r: &mut Reader) -> Result<Vec<Bought>, Damaged> {
    r.list(22, |r| {
        let [name, maker, order, kind] = [text(r)?, text(r)?, text(r)?, text(r)?];
        let count = r.f64()?;
        let (has_mass, mass) = (r.flag()?, r.f64()?);
        let price = serde_json::from_str(r.text()?).map_err(|_| Damaged("no price"))?;
        Ok(Bought {
            name,
            maker,
            order,
            kind,
            count,
            mass: has_mass.then_some(mass),
            price,
        })
    })
}

fn read_u32(r: &mut Reader) -> Result<u32, Damaged> {
    u32::try_from(r.number()?).map_err(|_| Damaged("a number too large"))
}

fn node(r: &mut Reader) -> Result<NodeId, Damaged> {
    read_u32(r).map(NodeId)
}

fn text(r: &mut Reader) -> Result<String, Damaged> {
    r.text().map(str::to_owned)
}

fn corners(r: &mut Reader) -> Result<(DVec3, DVec3), Damaged> {
    Ok((r.vec3()?, r.vec3()?))
}

/// `stamp` is the reader's to set: it knows the document they are of.
pub(super) fn read(r: &mut Reader) -> Result<Results, Damaged> {
    Ok(Results {
        numbers: r.list(9, |r| Ok((text(r)?, r.f64()?)))?,
        points: r.list(3, |r| {
            Ok(PointOutput {
                id: read_u32(r)?,
                name: text(r)?,
                points: r.list(24, |r| r.vec3())?,
            })
        })?,
        states: r.list(2, |r| {
            let node = node(r)?;
            let state = match r.u8()? {
                0 => NodeState::Ok,
                1 => NodeState::Warning(r.list(1, text)?),
                2 => NodeState::Error(text(r)?),
                3 => NodeState::Stale,
                _ => return Err(Damaged("a block in an unknown state")),
            };
            Ok((node, state))
        })?,
        error: r.flag()?.then(|| text(r)).transpose()?,
        previews: r.list(5, |r| {
            Ok(Preview {
                node: node(r)?,
                port: text(r)?,
                items: usize::try_from(r.number()?).map_err(|_| Damaged("a number too large"))?,
                summaries: r.list(1, text)?,
                bounds: r.flag()?.then(|| corners(r)).transpose()?,
            })
        })?,
        writes: r.list(10, |r| {
            Ok(Write {
                node: node(r)?,
                target: parameter_in(r.text()?).ok_or(Damaged("no parameter"))?,
                value: r.f64()?,
            })
        })?,
        took: r.f64()?,
        from_file: true,
        ..Results::default()
    })
}
