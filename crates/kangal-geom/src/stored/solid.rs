// SPDX-License-Identifier: AGPL-3.0-or-later
//! A body of any kind ([`Solid`]) as bytes: its vertices and topology, with
//! the curves and surfaces by their place in the [`Pool`].

use super::bytes::{Damaged, Reader, Writer};
use super::pool::{Pool, PoolReader};
use crate::brep::{CoEdge, Edge, Face, Lump, Shell, Solid};

pub fn write(w: &mut Writer, pool: &mut Pool, s: &Solid) {
    w.index(s.vertices.len());
    s.vertices.iter().for_each(|p| w.vec3(*p));
    w.index(s.edges.len());
    for e in &s.edges {
        w.place(pool.curve(&e.curve));
        if e.t1 <= e.t0 {
            w.spoil();
        }
        w.f64(e.t0);
        w.f64(e.t1);
        w.index(e.start);
        w.index(e.end);
        // A gap takes the next bit of the seam's flag and comes after it, so
        // bodies without one are written as ever.
        w.u8(u8::from(e.seam) + 2 * u8::from(e.gap > 0.0));
        if e.gap > 0.0 {
            w.f64(e.gap);
        }
    }
    w.index(s.faces.len());
    for f in &s.faces {
        w.place(pool.surface(&f.surface));
        w.flag(f.reversed);
        w.index(f.loops.len());
        for l in &f.loops {
            w.index(l.len());
            for ce in l {
                w.index(2 * ce.edge + usize::from(ce.reversed));
            }
        }
    }
    let lists = |w: &mut Writer, all: &mut dyn ExactSizeIterator<Item = &Vec<usize>>| {
        w.index(all.len());
        for list in all {
            w.index(list.len());
            list.iter().for_each(|i| w.index(*i));
        }
    };
    lists(w, &mut s.shells.iter().map(|x| &x.faces));
    lists(w, &mut s.lumps.iter().map(|x| &x.shells));
}

/// Every index is in range, every curve and surface is one and every edge
/// runs forwards; whether the body holds together [`super::sound`] says, and
/// whether it is valid the checker ([`crate::check_body`]).
pub fn read(r: &mut Reader, pool: &PoolReader) -> Result<Solid, Damaged> {
    let vertices = r.list(24, Reader::vec3)?;
    let edges = r.list(20, |r| {
        let curve = pool.curves[r.index(pool.curves.len())?].clone();
        let (t0, t1) = (r.f64()?, r.f64()?);
        if t1 <= t0 {
            return Err(Damaged("an edge that runs backwards"));
        }
        let (start, end) = (r.index(vertices.len())?, r.index(vertices.len())?);
        let flags = r.u8()?;
        if flags > 3 {
            return Err(Damaged("not the flags of an edge"));
        }
        let gap = if flags & 2 != 0 { r.f64()? } else { 0.0 };
        if gap.is_nan() || gap < 0.0 {
            return Err(Damaged("the gap of an edge"));
        }
        Ok(Edge {
            curve,
            t0,
            t1,
            start,
            end,
            seam: flags & 1 != 0,
            gap,
        })
    })?;
    let faces = r.list(3, |r| {
        let surface = pool.surfaces[r.index(pool.surfaces.len())?].clone();
        let reversed = r.flag()?;
        let loops = r.list(1, |r| {
            r.list(1, |r| {
                let x = r.index(2 * edges.len())?;
                Ok(CoEdge {
                    edge: x / 2,
                    reversed: x % 2 == 1,
                })
            })
        })?;
        Ok(Face {
            surface,
            reversed,
            loops,
        })
    })?;
    let lists = |r: &mut Reader, len: usize| r.list(1, |r| r.list(1, |r| r.index(len)));
    let shells: Vec<Shell> = lists(r, faces.len())?
        .into_iter()
        .map(|faces| Shell { faces })
        .collect();
    let lumps = lists(r, shells.len())?
        .into_iter()
        .map(|shells| Lump { shells })
        .collect();
    Ok(Solid {
        vertices,
        edges,
        faces,
        shells,
        lumps,
    })
}
