// SPDX-License-Identifier: AGPL-3.0-or-later
//! Structured test-mesh generator. Not the real mesher: it only splits a
//! rectilinear grid into tets or other shapes so engines can be verified on
//! known problems.

use crate::{ElementBlock, ElementType, Mesh};
use std::collections::BTreeMap;

/// Which number the node at `[i, j, k]` of a grid has.
#[derive(Clone, Copy)]
struct Grid([usize; 3]);

impl Grid {
    fn id(self, [i, j, k]: [usize; 3]) -> u32 {
        let [nx, ny, _] = self.0;
        (i + nx * (j + ny * k)) as u32
    }

    /// The first corner of each cell, `x` fastest.
    fn cells(self) -> impl Iterator<Item = [usize; 3]> {
        let [nx, ny, nz] = self.0;
        (0..nz - 1)
            .flat_map(move |k| (0..ny - 1).flat_map(move |j| (0..nx - 1).map(move |i| [i, j, k])))
    }

    /// The six tetrahedra round the main diagonal of a cell.
    fn split(self, nodes: &[[f64; 3]], cell: [usize; 3]) -> [[u32; 4]; 6] {
        // Paths from corner (0,0,0) to (1,1,1) through steps along the axes.
        const PATHS: [[usize; 3]; 6] = [
            [0, 1, 2],
            [0, 2, 1],
            [1, 0, 2],
            [1, 2, 0],
            [2, 0, 1],
            [2, 1, 0],
        ];
        PATHS.map(|path| {
            let mut c = cell;
            let mut tet = [self.id(c); 4];
            for (s, axis) in path.into_iter().enumerate() {
                c[axis] += 1;
                tet[s + 1] = self.id(c);
            }
            turned_out(nodes, tet)
        })
    }
}

/// The tetrahedron with a positive volume.
fn turned_out(nodes: &[[f64; 3]], mut tet: [u32; 4]) -> [u32; 4] {
    if mesh_vol(nodes, tet) < 0.0 {
        tet.swap(1, 2);
    }
    tet
}

/// The nodes of a grid between rising coordinates and the sets `x0 x1 y0 y1
/// z0 z1` of those on its sides.
fn grid(xs: &[f64], ys: &[f64], zs: &[f64]) -> (Mesh, Grid) {
    let grid = Grid([xs.len(), ys.len(), zs.len()]);
    let mut mesh = Mesh::default();
    let mut sets: [Vec<u32>; 6] = Default::default();
    for (k, &z) in zs.iter().enumerate() {
        for (j, &y) in ys.iter().enumerate() {
            for (i, &x) in xs.iter().enumerate() {
                mesh.nodes.push([x, y, z]);
                for (axis, at) in [i, j, k].into_iter().enumerate() {
                    if at == 0 {
                        sets[2 * axis].push(grid.id([i, j, k]));
                    }
                    if at == grid.0[axis] - 1 {
                        sets[2 * axis + 1].push(grid.id([i, j, k]));
                    }
                }
            }
        }
    }
    for (name, s) in ["x0", "x1", "y0", "y1", "z0", "z1"].iter().zip(sets) {
        mesh.node_sets.insert((*name).to_string(), s);
    }
    (mesh, grid)
}

/// Grid of cells between the given strictly increasing coordinates, each cell
/// split into six tets around its main diagonal (Kuhn split, conforming
/// across cells). Node sets `x0 x1 y0 y1 z0 z1` hold the face nodes.
pub fn box_tet4(xs: &[f64], ys: &[f64], zs: &[f64]) -> Mesh {
    let (mut mesh, grid) = grid(xs, ys, zs);
    let cells = grid.cells().flat_map(|c| grid.split(&mesh.nodes, c));
    let conn = cells.flatten().collect();
    mesh.blocks.push(ElementBlock {
        ty: ElementType::Tet4,
        conn,
    });
    mesh
}

/// What a cell of [`box_mixed`] is made of.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cell {
    /// One brick.
    Brick,
    /// Two wedges that stand along `z`.
    Wedges,
    /// Six tetrahedra, as in [`box_tet4`].
    Tets,
    /// Elements that meet in the middle of the cell: a pyramid on each side,
    /// but two tetrahedra on one that lies on triangles. So it joins the
    /// others.
    Joint,
}

impl Cell {
    /// Has its side across `axis` four corners, or is it two triangles?
    /// `None`: as the neighbour wants it.
    fn is_square(self, axis: usize) -> Option<bool> {
        match self {
            Cell::Brick => Some(true),
            Cell::Wedges => Some(axis != 2),
            Cell::Tets => Some(false),
            Cell::Joint => None,
        }
    }
}

/// The corners of a cell in the order of a brick.
const BRICK: [[usize; 3]; 8] = [
    [0, 0, 0],
    [1, 0, 0],
    [1, 1, 0],
    [0, 1, 0],
    [0, 0, 1],
    [1, 0, 1],
    [1, 1, 1],
    [0, 1, 1],
];

/// The grid of [`box_tet4`] with cells of different shapes, one block for each
/// type of element: bricks, wedges, pyramids, tetrahedra. `cell` tells what
/// the cell at `[i, j, k]` is.
///
/// # Panics
/// Where a four-sided face would lie on two triangles: a [`Cell::Joint`] has
/// to stand between.
pub fn box_mixed(xs: &[f64], ys: &[f64], zs: &[f64], cell: impl Fn([usize; 3]) -> Cell) -> Mesh {
    let (mut mesh, grid) = grid(xs, ys, zs);
    let square = |at: [usize; 3], axis: usize, up: bool| {
        let own = cell(at).is_square(axis);
        let mut next = at;
        let there = if up {
            next[axis] += 1;
            next[axis] + 1 < grid.0[axis]
        } else {
            next[axis] = next[axis].wrapping_sub(1);
            at[axis] > 0
        };
        let theirs = there.then(|| cell(next).is_square(axis)).flatten();
        let fits = own.is_none() || theirs.is_none() || own == theirs;
        assert!(fits, "the cells at {at:?} and {next:?} do not fit");
        own.or(theirs).unwrap_or(true)
    };
    let [mut bricks, mut wedges, mut pyramids, mut tets]: [Vec<u32>; 4] = Default::default();
    for at in grid.cells() {
        let corners = BRICK.map(|c| grid.id([at[0] + c[0], at[1] + c[1], at[2] + c[2]]));
        let sides = ElementType::Hex8.faces().iter();
        // Of each side: the axis across it, and whether it is the upper one.
        let across = [
            (2, false),
            (2, true),
            (1, false),
            (0, true),
            (1, true),
            (0, false),
        ];
        let sides: Vec<_> = sides
            .zip(across)
            .map(|(own, (axis, up))| {
                let own: [u32; 4] = std::array::from_fn(|i| corners[own[i]]);
                (own, square(at, axis, up))
            })
            .collect();
        match cell(at) {
            Cell::Brick => bricks.extend(corners),
            Cell::Wedges => {
                // The cut goes from the first corner to the third.
                let [a, b, c, d, e, f, g, h] = corners;
                wedges.extend([a, b, c, e, f, g]);
                wedges.extend([a, c, d, e, g, h]);
            }
            Cell::Tets => tets.extend(grid.split(&mesh.nodes, at).as_flattened()),
            Cell::Joint => {
                let ends = [corners[0], corners[6]].map(|n| mesh.nodes[n as usize]);
                let top = mesh.nodes.len() as u32;
                let middle = std::array::from_fn(|k| 0.5 * (ends[0][k] + ends[1][k]));
                mesh.nodes.push(middle);
                for ([a, b, c, d], square) in sides {
                    if square {
                        // Seen from the middle the base is anticlockwise.
                        pyramids.extend([a, d, c, b, top]);
                        continue;
                    }
                    // The cut joins the lowest and the highest corner, which
                    // have the lowest and the highest number.
                    let own = [a, b, c, d];
                    let first = (0..4).min_by_key(|i| own[*i]).unwrap_or(0);
                    let [p, q, r, s] = std::array::from_fn(|i| own[(first + i) % 4]);
                    tets.extend(turned_out(&mesh.nodes, [p, q, r, top]));
                    tets.extend(turned_out(&mesh.nodes, [p, r, s, top]));
                }
            }
        }
    }
    for (ty, conn) in [
        (ElementType::Hex8, bricks),
        (ElementType::Wedge6, wedges),
        (ElementType::Pyramid5, pyramids),
        (ElementType::Tet4, tets),
    ] {
        if !conn.is_empty() {
            mesh.blocks.push(ElementBlock { ty, conn });
        }
    }
    mesh
}

/// `n+1` coordinates from `a` to `b`, evenly spaced.
pub fn linspace(a: f64, b: f64, n: usize) -> Vec<f64> {
    (0..=n).map(|i| a + (b - a) * i as f64 / n as f64).collect()
}

fn mesh_vol(nodes: &[[f64; 3]], t: [u32; 4]) -> f64 {
    let p = |i: usize| nodes[t[i] as usize];
    let s = |a: [f64; 3], b: [f64; 3]| [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
    let (a, b, d) = (s(p(1), p(0)), s(p(2), p(0)), s(p(3), p(0)));
    a[0] * (b[1] * d[2] - b[2] * d[1]) - a[1] * (b[0] * d[2] - b[2] * d[0])
        + a[2] * (b[0] * d[1] - b[1] * d[0])
}

fn length(p: [f64; 3]) -> f64 {
    p.iter().map(|c| c * c).sum::<f64>().sqrt()
}

/// The place in the direction of `p` that is `radius` away from the origin.
fn on_ball(p: [f64; 3], radius: f64) -> [f64; 3] {
    let long = length(p);
    p.map(|c| radius * c / long)
}

/// The eighth of a thin ball round the origin in parabolic tetrahedra, one over
/// its wall, `cells` along each of its three patches: its middle at `radius`,
/// its flat sides in the planes of the axes, its round ones the side sets `in`
/// and `out`.
pub fn thin_ball(radius: f64, thick: f64, cells: usize) -> Mesh {
    // The outermost cells of a cube, which are then blown up to a ball. A
    // place is a point of the cube's skin times 1 inside and 2 outside.
    let mut lines = linspace(0.0, 1.0, cells);
    lines.push(2.0);
    let cube = box_tet4(&lines, &lines, &lines);
    let mut nodes: Vec<[f64; 3]> = Vec::new();
    let mut known: BTreeMap<[i64; 4], u32> = BTreeMap::new();
    let mut conn = Vec::new();
    let block = &cube.blocks[0];
    for e in 0..block.len() {
        let own = block.element(e);
        let far = |k: usize| own.iter().any(|n| cube.nodes[*n as usize][k] > 1.5);
        if (0..3).filter(|k| far(*k)).count() != 1 {
            continue;
        }
        for n in own {
            let p = cube.nodes[*n as usize];
            let layer = if p.iter().any(|c| *c > 1.5) { 2.0 } else { 1.0 };
            let on = p.map(|c| c.min(1.0));
            let [x, y, z] = on.map(|c| (c * 1e6).round() as i64);
            // Patches meet in nodes of their own that lie in one place.
            let number = *known.entry([x, y, z, layer as i64]).or_insert_with(|| {
                nodes.push(on.map(|c| layer * c));
                nodes.len() as u32 - 1
            });
            conn.push(number);
        }
    }
    let mut mesh = Mesh {
        nodes,
        blocks: vec![ElementBlock {
            ty: ElementType::Tet4,
            conn,
        }],
        ..Mesh::default()
    };
    let most = |p: &[f64; 3]| p[0].max(p[1]).max(p[2]);
    for (name, layer) in [("in", 1.0), ("out", 2.0)] {
        let on = |&(e, f): &(usize, usize)| {
            let nodes = mesh.face_nodes(e, f).unwrap_or_default();
            (nodes.iter()).all(|n| (most(&mesh.nodes[*n as usize]) - layer).abs() < 1e-9)
        };
        let faces = mesh.boundary_faces(0).into_iter().filter(on);
        let faces = faces.map(|(e, f)| (e as u32, f as u8)).collect();
        mesh.side_sets.insert(name.into(), faces);
    }
    mesh.map_nodes(|p| on_ball(p, radius + thick * (most(&p) - 1.5)));
    let mut mesh = mesh.to_tet10();
    // The middles in the middle of their arcs. The middle on the cube would lie
    // beside it, and in a coarse mesh so far that the thin elements fold over.
    let Mesh { nodes, blocks, .. } = &mut mesh;
    for own in blocks[0].conn.chunks_exact(10) {
        let long = |n: u32| length(nodes[n as usize]);
        let ends = ElementType::Tet10.edges().iter();
        let to: Vec<f64> = ends
            .map(|&(a, b)| 0.5 * (long(own[a]) + long(own[b])))
            .collect();
        for (n, to) in own[4..].iter().zip(to) {
            let middle = &mut nodes[*n as usize];
            *middle = on_ball(*middle, to);
        }
    }
    mesh
}
