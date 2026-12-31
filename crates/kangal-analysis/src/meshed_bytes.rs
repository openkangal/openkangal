// SPDX-License-Identifier: AGPL-3.0-or-later
//! A mesh as bytes: for a computation in another process
//! (docs/design/simulation-jobs.md, "A study in the worker"), and in the file
//! of results, which holds the meshes its solutions were computed on
//! (docs/format/kresults.md, section 6, `form` 1). So a change of the layout
//! needs a new `form` there.

use crate::Meshed;
use glam::DVec3;
use kangal_field::{ElementBlock, ElementType, Mesh};
use kangal_geom::stored::{Damaged, Reader, Writer};
use kangal_volmesh::thickness::{Space, Thickness};
use kangal_volmesh::{MeshStats, Unmet};
use std::collections::BTreeMap;

/// By their place here; new ones only at the end.
const TYPES: [ElementType; 8] = [
    ElementType::Tet4,
    ElementType::Tet10,
    ElementType::Hex8,
    ElementType::Hex20,
    ElementType::Wedge6,
    ElementType::Wedge15,
    ElementType::Pyramid5,
    ElementType::Pyramid13,
];

/// The most faces an element has.
const FACES: usize = 6;

impl Meshed {
    /// `None` when it holds what is not written: fields, or a number that is
    /// none.
    pub fn to_bytes(&self) -> Option<Vec<u8>> {
        if !self.mesh.fields.is_empty() {
            return None;
        }
        let mut w = Writer::default();
        write_mesh(&mut w, &self.mesh);
        write_stats(&mut w, self.stats());
        w.index(self.unmet().len());
        self.unmet().iter().for_each(|u| write_unmet(&mut w, u));
        w.finish()
    }

    /// The mesh [`Meshed::to_bytes`] wrote.
    pub fn from_bytes(bytes: &[u8]) -> Result<Meshed, Damaged> {
        let mut r = Reader::new(bytes);
        let mesh = read_mesh(&mut r)?;
        let stats = read_stats(&mut r)?;
        let unmet = r.list(1, read_unmet)?;
        r.end()?;
        Ok(Meshed::from_parts(mesh, stats, unmet))
    }
}

/// Numbers in lists with names.
type Sets = BTreeMap<String, Vec<u32>>;

fn write_sets(w: &mut Writer, sets: &Sets) {
    w.index(sets.len());
    for (name, items) in sets {
        w.text(name);
        w.index(items.len());
        items.iter().for_each(|i| w.index(*i as usize));
    }
}

/// Sets of numbers below `count`.
fn read_sets(r: &mut Reader, count: usize) -> Result<Sets, Damaged> {
    let one = |r: &mut Reader| {
        let name = r.text()?.to_owned();
        Ok((name, r.list(1, |r| Ok(r.index(count)? as u32))?))
    };
    Ok(r.list(2, one)?.into_iter().collect())
}

fn write_mesh(w: &mut Writer, m: &Mesh) {
    w.index(m.nodes.len());
    m.nodes.iter().for_each(|p| w.vec3(DVec3::from(*p)));
    w.index(m.blocks.len());
    for b in &m.blocks {
        w.place(TYPES.iter().position(|t| *t == b.ty));
        w.index(b.conn.len());
        b.conn.iter().for_each(|n| w.index(*n as usize));
    }
    write_sets(w, &m.node_sets);
    write_sets(w, &m.element_sets);
    w.index(m.side_sets.len());
    for (name, sides) in &m.side_sets {
        w.text(name);
        w.index(sides.len());
        for (element, side) in sides {
            w.index(*element as usize);
            w.u8(*side);
        }
    }
}

fn read_mesh(r: &mut Reader) -> Result<Mesh, Damaged> {
    let nodes = r.list(24, |r| Ok(r.vec3()?.to_array()))?;
    let blocks = r.list(2, |r| {
        let ty = TYPES[r.index(TYPES.len())?];
        let conn = r.list(1, |r| Ok(r.index(nodes.len())? as u32))?;
        match conn.len() % ty.node_count() {
            0 => Ok(ElementBlock { ty, conn }),
            _ => Err(Damaged("an element without all its nodes")),
        }
    })?;
    let elements: usize = blocks.iter().map(ElementBlock::len).sum();
    let node_sets = read_sets(r, nodes.len())?;
    let element_sets = read_sets(r, elements)?;
    let sides = r.list(2, |r| {
        let name = r.text()?.to_owned();
        let one = |r: &mut Reader| Ok((r.index(elements)? as u32, r.index(FACES)? as u8));
        Ok((name, r.list(2, one)?))
    })?;
    // A type has fewer faces than the most there are.
    let ends = blocks.iter().scan(0, |sum, b| {
        *sum += b.len();
        Some((*sum, b.ty.faces().len()))
    });
    let ends: Vec<(usize, usize)> = ends.collect();
    let has = |(element, side): &(u32, u8)| {
        let at = ends.partition_point(|(end, _)| *end <= *element as usize);
        ends.get(at)
            .is_some_and(|(_, faces)| usize::from(*side) < *faces)
    };
    if !sides.iter().flat_map(|(_, own)| own).all(has) {
        return Err(Damaged("a face its element does not have"));
    }
    Ok(Mesh {
        nodes,
        blocks,
        node_sets,
        element_sets,
        side_sets: sides.into_iter().collect(),
        fields: BTreeMap::new(),
    })
}

/// Not `Writer::f64`: a measure of a bad mesh may be infinite.
fn write_measure(w: &mut Writer, x: f64) {
    w.u64(x.to_bits());
}

fn read_measure(r: &mut Reader) -> Result<f64, Damaged> {
    Ok(f64::from_bits(r.u64()?))
}

fn write_stats(w: &mut Writer, s: &MeshStats) {
    for n in [s.nodes, s.tets, s.boundary_triangles, s.below_10_deg] {
        w.index(n);
    }
    let measures = [
        s.min_dihedral,
        s.max_dihedral,
        s.max_radius_edge,
        s.min_jacobian_ratio,
    ];
    (measures.into_iter().chain(s.seconds)).for_each(|x| write_measure(w, x));
    w.index(s.notes.len());
    s.notes.iter().for_each(|n| w.text(n));
}

fn read_count(r: &mut Reader) -> Result<usize, Damaged> {
    usize::try_from(r.number()?).map_err(|_| Damaged("a number too large"))
}

fn read_stats(r: &mut Reader) -> Result<MeshStats, Damaged> {
    let mut s = MeshStats {
        nodes: read_count(r)?,
        tets: read_count(r)?,
        boundary_triangles: read_count(r)?,
        below_10_deg: read_count(r)?,
        min_dihedral: read_measure(r)?,
        max_dihedral: read_measure(r)?,
        max_radius_edge: read_measure(r)?,
        min_jacobian_ratio: read_measure(r)?,
        ..MeshStats::default()
    };
    for t in &mut s.seconds {
        *t = read_measure(r)?;
    }
    s.notes = r.list(1, |r| Ok(r.text()?.to_owned()))?;
    Ok(s)
}

fn write_unmet(w: &mut Writer, u: &Unmet) {
    let t = &u.thinnest;
    w.flag(t.space == Space::Gap);
    w.f64(t.value);
    t.at.iter().for_each(|p| w.vec3(*p));
    t.faces.iter().for_each(|f| w.index(*f));
    w.u32(u.wanted);
    w.u32(u.expected);
    w.flag(u.sharp);
}

fn read_unmet(r: &mut Reader) -> Result<Unmet, Damaged> {
    Ok(Unmet {
        thinnest: Thickness {
            space: match r.flag()? {
                true => Space::Gap,
                false => Space::Wall,
            },
            value: r.f64()?,
            at: [r.vec3()?, r.vec3()?],
            faces: [read_count(r)?, read_count(r)?],
        },
        wanted: r.u32()?,
        expected: r.u32()?,
        sharp: r.flag()?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    fn meshed() -> Meshed {
        let set = |items: &[u32]| BTreeMap::from([("face 0".to_owned(), items.to_vec())]);
        let mesh = Mesh {
            nodes: vec![[0.0; 3], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.1, 1.0]],
            blocks: vec![ElementBlock {
                ty: ElementType::Tet4,
                conn: vec![0, 1, 2, 3],
            }],
            node_sets: set(&[0, 1, 2]),
            element_sets: set(&[0]),
            side_sets: BTreeMap::from([("face 0".to_owned(), vec![(0, 3)])]),
            fields: BTreeMap::new(),
        };
        let stats = MeshStats {
            nodes: 4,
            max_radius_edge: f64::INFINITY,
            seconds: [0.1, 0.2, 0.3, 0.4, 0.5],
            notes: vec!["a note".into()],
            ..MeshStats::default()
        };
        let unmet = Unmet {
            thinnest: Thickness {
                space: Space::Gap,
                value: 0.1,
                at: [DVec3::X, DVec3::Y],
                faces: [2, 700],
            },
            wanted: 3,
            expected: 1,
            sharp: true,
        };
        Meshed::from_parts(mesh, stats, vec![unmet])
    }

    #[test]
    fn a_mesh_comes_back_as_it_was() {
        let (was, now) = (meshed(), Meshed::from_bytes(&meshed().to_bytes().unwrap()));
        assert_eq!(format!("{:?}", now.unwrap()), format!("{was:?}"));
    }

    #[test]
    fn damage_is_an_error_and_no_panic() {
        let bytes = meshed().to_bytes().unwrap();
        for end in 0..bytes.len() {
            assert!(Meshed::from_bytes(&bytes[..end]).is_err(), "{end}");
        }
        let mut other = bytes;
        // Its one element is a tetrahedron, which has no fifth side.
        let mut fifth = meshed();
        let mesh = Arc::make_mut(&mut fifth.mesh);
        mesh.side_sets.insert("face 0".to_owned(), vec![(0, 4)]);
        assert!(Meshed::from_bytes(&fifth.to_bytes().unwrap()).is_err());
        // The type of the first block, after four nodes.
        other[1 + 4 * 24 + 1] = 9;
        assert!(Meshed::from_bytes(&other).is_err());
    }
}
