// SPDX-License-Identifier: AGPL-3.0-or-later
//! The first sizes as bodies: outlines and how thick they are, half of it on
//! each side of their plane. Rods are square and flat ones as thin as can
//! still be meshed. A horn is no such body: its opening is told by its sizes.

use super::First;

type P = [f64; 2];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    Metal,
    /// The plane below a patch.
    Ground,
    Board,
    /// Of air, or in a board of its material: where the antenna is fed.
    Gap,
}

/// The plane of an outline.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lies {
    /// The first number along Z, the second along X.
    Upright,
    /// Along X and Y.
    Flat,
}

/// A piece of a closed outline.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Piece {
    Line([P; 2]),
    /// To the left from its first end to its second.
    Arc {
        centre: P,
        ends: [P; 2],
    },
}

#[derive(Clone, Debug, PartialEq)]
pub struct Drawn {
    pub role: Role,
    pub lies: Lies,
    /// The outside, then the holes.
    pub loops: Vec<Vec<Piece>>,
    /// mm.
    pub thick: f64,
}

/// Of a patch and its plane, over the thickness of the board.
const SHEET: f64 = 0.1;
/// The board beyond the patch, in thicknesses of it.
const BEYOND: f64 = 6.0;
/// The rods of a dipole and the ring of a loop, over their length.
const THIN: f64 = 0.01;

fn closed(corners: &[P]) -> Vec<Piece> {
    let next = corners.iter().cycle().skip(1);
    let sides = corners.iter().zip(next);
    sides.map(|(a, b)| Piece::Line([*a, *b])).collect()
}

fn rectangle([x0, x1]: P, [y0, y1]: P) -> Vec<Piece> {
    closed(&[[x0, y0], [x1, y0], [x1, y1], [x0, y1]])
}

fn one(role: Role, lies: Lies, outline: Vec<Piece>, thick: f64) -> Drawn {
    Drawn {
        role,
        lies,
        loops: vec![outline],
        thick,
    }
}

/// Two rods along Z at `x` with the place they are fed at between them.
fn fed_rod(x: f64, length: f64, thick: f64) -> [Drawn; 3] {
    let (half, gap) = (0.5 * length, 0.5 * thick);
    let across = [x - 0.5 * thick, x + 0.5 * thick];
    let of = |role, along| one(role, Lies::Upright, rectangle(along, across), thick);
    [
        of(Role::Metal, [gap, half]),
        of(Role::Metal, [-half, -gap]),
        of(Role::Gap, [-gap, gap]),
    ]
}

/// A ring in the plane X-Y, open at the side of +X, and what fills the gap.
fn ring(diameter: f64, thick: f64) -> [Drawn; 2] {
    let r = [0.5 * (diameter - thick), 0.5 * (diameter + thick)];
    let half = 0.5 * thick;
    let at = |r: f64, y: f64| [(r * r - y * y).sqrt(), y];
    let [inner_up, outer_up] = r.map(|r| at(r, half));
    let [inner_down, outer_down] = r.map(|r| at(r, -half));
    let centre = [0.0; 2];
    let metal = vec![
        Piece::Arc {
            centre,
            ends: [outer_up, outer_down],
        },
        Piece::Line([outer_down, inner_down]),
        // Back the other way round: as an arc to the left it is told from its
        // end to its start.
        Piece::Arc {
            centre,
            ends: [inner_up, inner_down],
        },
        Piece::Line([inner_up, outer_up]),
    ];
    let gap = vec![
        Piece::Line([inner_down, outer_down]),
        Piece::Arc {
            centre,
            ends: [outer_down, outer_up],
        },
        Piece::Line([outer_up, inner_up]),
        Piece::Arc {
            centre,
            ends: [inner_down, inner_up],
        },
    ];
    [
        one(Role::Metal, Lies::Flat, metal, thick),
        one(Role::Gap, Lies::Flat, gap, thick),
    ]
}

impl First {
    /// The bodies of the antenna: a dipole and the rods of a row along Z, the
    /// row along X, a patch and a loop flat in X-Y. None of a horn.
    pub fn drawn(&self) -> Vec<Drawn> {
        match self {
            First::Dipole { length } => fed_rod(0.0, *length, THIN * length).to_vec(),
            First::Row { rods, thick, .. } => {
                let mut out = Vec::new();
                for (i, [x, length]) in rods.iter().enumerate() {
                    if i == 1 {
                        out.extend(fed_rod(*x, *length, *thick));
                        continue;
                    }
                    let half = 0.5 * length;
                    let across = [x - 0.5 * thick, x + 0.5 * thick];
                    let outline = rectangle([-half, half], across);
                    out.push(one(Role::Metal, Lies::Upright, outline, *thick));
                }
                out
            }
            First::Loop { diameter, .. } => ring(*diameter, 3.0 * THIN * diameter).to_vec(),
            First::Patch {
                width,
                length,
                feed,
                height,
                ..
            } => {
                let (h, sheet) = (*height, SHEET * height);
                let far = BEYOND * h;
                let half = [0.5 * length + far, 0.5 * width + far];
                let x = feed - 0.5 * length;
                let post = 0.5 * h.min(0.1 * length);
                let hole = rectangle([x - post, x + post], [-post, post]);
                let mut board = one(
                    Role::Board,
                    Lies::Flat,
                    rectangle([-half[0], half[0]], [-half[1], half[1]]),
                    h,
                );
                board.loops.push(hole.clone());
                let up = [0.5 * h, 0.5 * h + sheet];
                let half_length = 0.5 * length;
                vec![
                    board,
                    one(Role::Gap, Lies::Flat, hole, h),
                    one(
                        Role::Metal,
                        Lies::Upright,
                        rectangle(up, [-half_length, half_length]),
                        *width,
                    ),
                    one(
                        Role::Ground,
                        Lies::Upright,
                        rectangle([-up[1], -up[0]], [-half[0], half[0]]),
                        2.0 * half[1],
                    ),
                ]
            }
            First::Horn { .. } => Vec::new(),
        }
    }
}
