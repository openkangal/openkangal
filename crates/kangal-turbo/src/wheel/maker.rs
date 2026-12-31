// SPDX-License-Identifier: AGPL-3.0-or-later
//! Blades put into a solid: their faces, the faces at their ends, and the
//! uses of their edges that the walls around them have to make.

use super::body::surface_of;
use super::patches::Patches;
use super::{Band, BladeFace, Built, Row, WheelError, WheelFace};
use crate::blade::camber::turned;
use crate::blade::skin::Piece;
use crate::blade::Wall;
use glam::{DVec2, DVec3};
use kangal_kernel::brep::{CoEdge, Curve, EdgeId, Face, Solid, Surface, VertexId};
use kangal_kernel::bspline::BsplineSurface;
use kangal_kernel::check_solid;
use kangal_kernel::curve::Circle;
use kangal_kernel::geom::Frame;
use kangal_kernel::surface::Cylinder;
use kangal_kernel::transform::Transform;
use std::f64::consts::TAU;
use std::sync::Arc;

/// One blade in the solid: the uses of its edges its neighbours make.
pub(super) struct Standing {
    pub row: usize,
    pub index: usize,
    /// Along the hub and along the outer wall, as a path in the direction
    /// those faces run it.
    pub feet: [Vec<CoEdge>; 2],
    /// From the hub outwards and back, as the face at the rim runs them.
    pub rise: Vec<CoEdge>,
    pub fall: Vec<CoEdge>,
}

/// A solid while it is put together.
#[derive(Default)]
pub(super) struct Maker {
    pub solid: Solid,
    pub faces: Vec<WheelFace>,
    pub blades: Vec<Standing>,
}

impl Maker {
    /// Adds every blade of a row.
    pub fn crown(&mut self, row: usize, data: &Row, patches: &Patches, rows: usize) {
        for index in 0..data.count {
            self.stand(data, patches, (row, rows), index);
        }
    }

    /// Adds the blade `index` of the row `row` of `rows`.
    pub fn stand(
        &mut self,
        data: &Row,
        patches: &Patches,
        (row, rows): (usize, usize),
        index: usize,
    ) {
        let out = data.skin.round_points_out();
        let angle = TAU * (index as f64 + row as f64 / rows as f64) / data.count as f64;
        let turn = Transform::rotation(DVec3::ZERO, DVec3::Z, angle).expect("the axis");
        let standing = self.blade(patches, out, &turn, (row, index));
        self.blades.push(standing);
    }

    fn blade(
        &mut self,
        p: &Patches,
        out: bool,
        turn: &Transform,
        (row, index): (usize, usize),
    ) -> Standing {
        let (np, nb) = (p.pieces.len(), p.bands.len());
        let joints = if p.closed { np } else { np + 1 };
        let s = &mut self.solid;
        let surfaces: Vec<Vec<_>> = p
            .faces
            .iter()
            .map(|f| f.iter().map(|f| Arc::new(f.transformed(turn))).collect())
            .collect();
        // Vertices and edges across the round at the joints.
        let side = |s: &mut Solid, f: &BsplineSurface, dir, at, a, b| {
            let c = f.iso(dir, at).expect("an edge of the face");
            s.add_edge(Curve::Bspline(Arc::new(c)), [0.0, 1.0], a, b, false)
        };
        let corner = |j: usize, level: usize| {
            let (piece, u) = if j < np { (j, 0.0) } else { (np - 1, 1.0) };
            let (band, v) = if level < nb {
                (level, 0.0)
            } else {
                (nb - 1, 1.0)
            };
            surfaces[piece][band].eval(DVec2::new(u, v))
        };
        let v: Vec<Vec<VertexId>> = (0..joints)
            .map(|j| (0..=nb).map(|l| s.add_vertex(corner(j, l))).collect())
            .collect();
        let joint = |j: usize| j % joints;
        let across: Vec<Vec<EdgeId>> = (0..joints)
            .map(|j| {
                let (piece, u) = if j < np { (j, 0.0) } else { (np - 1, 1.0) };
                (0..nb)
                    .map(|b| side(s, &surfaces[piece][b], 0, u, v[j][b], v[j][b + 1]))
                    .collect()
            })
            .collect();
        let along: Vec<Vec<EdgeId>> = (0..np)
            .map(|k| {
                (0..=nb)
                    .map(|l| {
                        let (band, at) = if l < nb { (l, 0.0) } else { (nb - 1, 1.0) };
                        side(s, &surfaces[k][band], 1, at, v[k][l], v[joint(k + 1)][l])
                    })
                    .collect()
            })
            .collect();
        for k in 0..np {
            for b in 0..nb {
                let mut face = Face {
                    surface: Surface::Bspline(surfaces[k][b].clone()),
                    reversed: false,
                    loops: vec![vec![
                        CoEdge::fwd(along[k][b]),
                        CoEdge::fwd(across[joint(k + 1)][b]),
                        CoEdge::rev(along[k][b + 1]),
                        CoEdge::rev(across[k][b]),
                    ]],
                };
                if !out {
                    face.invert();
                }
                s.faces.push(face);
                self.faces.push(WheelFace::Blade {
                    row,
                    index,
                    face: match p.pieces[k] {
                        Piece::Side(sign) if sign > 0.0 => BladeFace::Plus,
                        Piece::Side(_) => BladeFace::Minus,
                        Piece::Nose => BladeFace::Leading,
                        Piece::Tail => BladeFace::Trailing,
                    },
                    band: p.bands[b],
                });
            }
        }
        // What the faces above leave to the neighbours.
        let path = |edges: Vec<EdgeId>, forward: bool| -> Vec<CoEdge> {
            if forward {
                edges.into_iter().map(CoEdge::fwd).collect()
            } else {
                edges.into_iter().rev().map(CoEdge::rev).collect()
            }
        };
        let level = |l: usize| along.iter().map(|a| a[l]).collect::<Vec<_>>();
        let (mut rise, mut fall) = (Vec::new(), Vec::new());
        if !p.closed {
            let (start, end) = (across[0].clone(), across[np].clone());
            let (up, down) = if out { (start, end) } else { (end, start) };
            rise = path(up, true);
            fall = path(down, false);
        }
        Standing {
            row,
            index,
            feet: [path(level(0), !out), path(level(nb), out)],
            rise,
            fall,
        }
    }

    /// The faces at the ends of the blades: on the rim and at free tips.
    pub fn close_ends(
        &mut self,
        outer: &Wall,
        free: bool,
        rim: Option<f64>,
        arcs: &[Vec<CoEdge>],
    ) -> Result<(), WheelError> {
        let tip = if free {
            Some(surface_of(&outer.line)?)
        } else {
            None
        };
        for (k, b) in self.blades.iter().enumerate() {
            let s = &mut self.solid;
            let mut heads = b.feet[1].clone();
            if let Some(radius) = rim {
                let head = match arcs.get(1) {
                    Some(ring) => ring[k],
                    None => {
                        let [a, c] = path_ends(s, &heads);
                        let arc = short_arc(s, radius, a, c);
                        heads.push(CoEdge {
                            edge: arc.edge,
                            reversed: !arc.reversed,
                        });
                        arc
                    }
                };
                let mut lp = b.rise.clone();
                lp.push(head);
                lp.extend(&b.fall);
                lp.push(arcs[0][k]);
                let frame = Frame {
                    origin: DVec3::ZERO,
                    x: DVec3::X,
                    y: DVec3::Y,
                    z: DVec3::Z,
                };
                s.add_face(
                    Surface::Cylinder(Cylinder { frame, radius }),
                    false,
                    vec![lp],
                );
                self.faces.push(WheelFace::Blade {
                    row: b.row,
                    index: b.index,
                    face: BladeFace::Trailing,
                    band: Band::Blade,
                });
            }
            if let Some(surface) = &tip {
                let p = s.vertices[s.coedge_start(heads[0])];
                let q = DVec2::new(p.truncate().length(), p.z);
                let d = outer.line.at(outer.line.closest(q))[1].normalize_or_zero();
                // Out of the blade is away from the passage.
                let n = d.perp() * -outer.side;
                let out = turned(n, p.y.atan2(p.x));
                let reversed = surface.normal(surface.project(p)).dot(out) < 0.0;
                s.add_face(surface.clone(), reversed, vec![heads]);
                self.faces.push(WheelFace::Blade {
                    row: b.row,
                    index: b.index,
                    face: BladeFace::Tip,
                    band: Band::Blade,
                });
            }
        }
        Ok(())
    }

    /// One lump of all faces, checked.
    pub fn finish(self) -> Result<Built, WheelError> {
        let mut solid = self.solid;
        solid.shells.clear();
        solid.lumps.clear();
        solid.add_lump((0..solid.faces.len()).collect());
        check_solid(&solid).map_err(WheelError::Invalid)?;
        Ok(Built {
            solid,
            faces: self.faces,
        })
    }
}

/// The first and last vertex of a path of co-edges.
pub(super) fn path_ends(s: &Solid, path: &[CoEdge]) -> [VertexId; 2] {
    [s.coedge_start(path[0]), s.coedge_end(path[path.len() - 1])]
}

/// The shorter arc of the circle about the axis from `a` to `b`.
pub(super) fn short_arc(s: &mut Solid, radius: f64, a: VertexId, b: VertexId) -> CoEdge {
    let (p, q) = (s.vertices[a], s.vertices[b]);
    let turns = p.truncate().perp_dot(q.truncate()) > 0.0;
    let (from, to, u, w) = if turns { (a, b, p, q) } else { (b, a, q, p) };
    let x = DVec3::new(u.x, u.y, 0.0).normalize();
    let y = DVec3::Z.cross(x);
    let circle = Circle {
        center: DVec3::new(0.0, 0.0, p.z),
        x,
        y,
        radius,
    };
    let sweep = w.dot(y).atan2(w.dot(x));
    let edge = s.add_edge(Curve::Circle(circle), [0.0, sweep], from, to, false);
    CoEdge {
        edge,
        reversed: !turns,
    }
}
