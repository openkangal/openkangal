// SPDX-License-Identifier: AGPL-3.0-or-later
//! The pieces of a tool that is several solids side by side: the circles of
//! one sketch, the points of one hole.

use glam::DVec3;
use kangal_kernel::brep::Solid;

/// One of them: its faces, and the box of its edges.
pub struct Piece {
    pub faces: Vec<usize>,
    pub room: (DVec3, DVec3),
}

/// The pieces of `solid`. The skin of a hollow lies in the box of another and
/// goes with that one. A face without an edge (a ball) makes it one piece: it
/// is not worth telling them apart then.
pub fn of(solid: &Solid) -> Vec<Piece> {
    let faces = solid.faces.len();
    if solid.faces.iter().any(|f| f.loops.is_empty()) {
        let everywhere = (DVec3::NEG_INFINITY, DVec3::INFINITY);
        return vec![Piece {
            faces: (0..faces).collect(),
            room: everywhere,
        }];
    }
    // Faces that share an edge are of one piece.
    let mut parent: Vec<usize> = (0..faces).collect();
    let mut first = vec![None; solid.edges.len()];
    for (f, face) in solid.faces.iter().enumerate() {
        for ce in face.loops.iter().flatten() {
            match first[ce.edge] {
                None => first[ce.edge] = Some(f),
                Some(g) => {
                    let (a, b) = (root(&mut parent, f), root(&mut parent, g));
                    parent[a] = b;
                }
            }
        }
    }
    let mut out: Vec<Piece> = Vec::new();
    let mut place = vec![None; faces];
    for (f, face) in solid.faces.iter().enumerate() {
        let r = root(&mut parent, f);
        let at = *place[r].get_or_insert_with(|| {
            out.push(Piece {
                faces: Vec::new(),
                room: (DVec3::INFINITY, DVec3::NEG_INFINITY),
            });
            out.len() - 1
        });
        let piece = &mut out[at];
        piece.faces.push(f);
        for ce in face.loops.iter().flatten() {
            let e = &solid.edges[ce.edge];
            for k in 0..=8 {
                let p = e.eval(e.t0 + (e.t1 - e.t0) * f64::from(k) / 8.0);
                piece.room = (piece.room.0.min(p), piece.room.1.max(p));
            }
        }
    }
    with_their_hollows(out)
}

fn root(parent: &mut [usize], mut f: usize) -> usize {
    while parent[f] != f {
        parent[f] = parent[parent[f]];
        f = parent[f];
    }
    f
}

fn with_their_hollows(mut pieces: Vec<Piece>) -> Vec<Piece> {
    let size = |p: &Piece| (p.room.1 - p.room.0).length();
    pieces.sort_by(|a, b| size(b).total_cmp(&size(a)));
    let mut out: Vec<Piece> = Vec::new();
    for piece in pieces {
        let (lo, hi) = piece.room;
        let around = |o: &&mut Piece| o.room.0.cmple(lo).all() && o.room.1.cmpge(hi).all();
        match out.iter_mut().find(around) {
            Some(outer) => outer.faces.extend(piece.faces),
            None => out.push(piece),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use kangal_kernel::boolean::{subtract, BooleanResult};
    use kangal_kernel::geom::Frame;
    use kangal_kernel::primitive::{make_box, make_cylinder};

    fn cube(at: f64, size: f64) -> Solid {
        let frame = Frame::new(DVec3::splat(at), DVec3::Z, DVec3::X).unwrap();
        make_box(&frame, size, size, size).unwrap()
    }

    #[test]
    fn solids_side_by_side_are_pieces_and_a_hollow_is_none() {
        let round = Frame::new(DVec3::X * 50.0, DVec3::Z, DVec3::X).unwrap();
        let rod = make_cylinder(&round, 3.0, 10.0).unwrap();
        let BooleanResult::Solid { solid: shell, .. } =
            subtract(&cube(0.0, 10.0), &cube(4.0, 2.0)).unwrap()
        else {
            panic!("a hollow cube");
        };
        let faces = |solid: &Solid| -> Vec<usize> {
            let mut n: Vec<usize> = of(solid).iter().map(|p| p.faces.len()).collect();
            n.sort_unstable();
            n
        };
        assert_eq!(faces(&shell), [12]);
        let both = Solid::side_by_side(&[&shell, &rod]);
        assert_eq!(faces(&both), [rod.faces.len(), 12]);
    }
}
