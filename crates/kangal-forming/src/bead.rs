// SPDX-License-Identifier: AGPL-3.0-or-later
//! Beads that brake the sheet on its way into the die, as lines with a known
//! hold (docs/design/sheet-forming.md, "Beads"; after Chen and Liu 1997). The
//! bead itself is not meshed: small pieces of the line hold the triangle they
//! lie on, by a friction with a fixed limit square to the line.

use crate::sheet::Sheet;
use crate::{FormingError, Metal};
use glam::DVec3;

/// A line that brakes what is drawn across it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Bead {
    /// Over the plane of the blank.
    pub line: Vec<[f64; 2]>,
    /// The last point joins the first.
    pub closed: bool,
    /// N on a mm of the line, square to it.
    pub hold: f64,
    /// N on a mm of the line with which it pushes the blank holder away.
    pub lift: f64,
    /// Of its arcs, mm: the sheet comes out of it harder. `None`: that is left out.
    pub radius: Option<f64>,
}

/// The arcs of a round bead, degrees: in, over, out.
const ARCS: [f64; 3] = [90.0, 180.0, 90.0];
/// Heights and strains the work of bending is added up over.
const HEIGHTS: usize = 100;
const PARTS: usize = 10;
/// The spring of a piece over the stiffest its nodes take in a step.
const SPRING: f64 = 0.1;
/// A piece is no longer than this part of the side of a triangle.
const PIECE: f64 = 1.0 / 3.0;

/// The plastic strain of one bending, or of one straightening, to a radius `rm` in
/// the middle of the sheet, at the height `z`: plane strain.
fn bends(z: f64, rm: f64) -> f64 {
    2.0 / 3f64.sqrt() * z.abs() / rm
}

/// How a round bead holds a sheet, N/mm: it is bent onto each arc and straightened
/// after it, six times in all, and rubs like a rope in between. The radius is that
/// of the arcs. Pull while bending is left out: a detailed computation in the open
/// gives a seventh less.
pub fn bead_hold(metal: &Metal, thickness: f64, radius: f64, friction: f64) -> f64 {
    let rm = radius + 0.5 * thickness;
    let high = thickness / HEIGHTS as f64;
    let mut plastic = [0.0; HEIGHTS];
    let mut work = || {
        let mut sum = 0.0;
        for (k, p) in plastic.iter_mut().enumerate() {
            let more = bends((k as f64 + 0.5) * high - 0.5 * thickness, rm) / PARTS as f64;
            for _ in 0..PARTS {
                sum += metal.stress(*p + 0.5 * more).0 * more * high;
                *p += more;
            }
        }
        sum
    };
    ARCS.iter().fold(0.0, |pull, arc| {
        let bent = pull + work();
        bent * (friction * arc.to_radians()).exp() + work()
    })
}

struct Piece {
    at: [f64; 2],
    /// Square to the line, of length 1.
    normal: [f64; 2],
    long: f64,
    /// The triangle it lies on, by its number, and the shares of its corners.
    under: Option<(usize, [f64; 3])>,
    spring: f64,
}

/// A bead on its sheet.
pub(crate) struct Laid {
    pieces: Vec<Piece>,
    hold: f64,
    lift: f64,
    /// Plastic strain a point through the thickness gathers in it.
    gathers: Option<Vec<f64>>,
    /// Triangles that lie in it, and those that came out.
    inside: Vec<bool>,
    out: Vec<bool>,
}

impl Bead {
    pub(crate) fn check(&self, thickness: f64, metal: &Metal) -> Result<(), FormingError> {
        let finite = self.line.iter().flatten().all(|v| v.is_finite());
        if self.line.len() < 2 || !finite {
            return Err(FormingError::input("a bead needs a line of two points"));
        }
        let sound = |v: f64| v >= 0.0 && v.is_finite();
        if !sound(self.hold) || !sound(self.lift) || self.radius.is_some_and(|r| !(r > 0.0)) {
            return Err(FormingError::input(
                "a bead holds and lifts with forces not below zero, and its radius is above zero",
            ));
        }
        let most = thickness * metal.curve[metal.curve.len() - 1][1];
        if self.hold >= most {
            return Err(FormingError::input(format!(
                "the bead holds with {:.0} N/mm, more than the sheet carries before it tears \
                 ({most:.0} N/mm)",
                self.hold
            )));
        }
        Ok(())
    }

    pub(crate) fn laid(&self, sheet: &Sheet) -> Laid {
        let sides = sheet.cells.iter().map(|c| (2.0 * c.patch.area).sqrt());
        let side = sides.fold(f64::INFINITY, f64::min);
        let next = self.line.iter().skip(1);
        let next = next.chain(self.line.first().filter(|_| self.closed));
        let mut pieces = Vec::new();
        for (a, b) in self.line.iter().zip(next) {
            let way = [b[0] - a[0], b[1] - a[1]];
            let whole = way[0].hypot(way[1]);
            let count = (whole / (PIECE * side)).ceil().max(1.0);
            if whole <= 0.0 {
                continue;
            }
            for k in 0..count as usize {
                let t = (k as f64 + 0.5) / count;
                pieces.push(Piece {
                    at: [a[0] + t * way[0], a[1] + t * way[1]],
                    normal: [-way[1] / whole, way[0] / whole],
                    long: whole / count,
                    under: None,
                    spring: 0.0,
                });
            }
        }
        let gathered = |rm: f64| {
            let own = sheet.points.iter();
            own.map(|p| 2.0 * ARCS.len() as f64 * bends(p[0], rm))
                .collect()
        };
        Laid {
            pieces,
            hold: self.hold,
            lift: self.lift,
            gathers: self.radius.map(|r| gathered(r + 0.5 * sheet.thickness)),
            inside: vec![false; sheet.cells.len()],
            out: vec![false; sheet.cells.len()],
        }
    }
}

/// The shares of the corners `c` at `p`, over the plane of the blank.
pub(crate) fn shares(c: [[f64; 2]; 3], p: [f64; 2]) -> Option<[f64; 3]> {
    let part =
        |a: [f64; 2], b: [f64; 2]| (a[0] - p[0]) * (b[1] - p[1]) - (a[1] - p[1]) * (b[0] - p[0]);
    let own = [part(c[1], c[2]), part(c[2], c[0]), part(c[0], c[1])];
    let whole: f64 = own.iter().sum();
    (whole.abs() > 1e-30).then(|| own.map(|v| v / whole))
}

impl Laid {
    /// Finds the triangles its pieces lie on, and hardens what has come out of it.
    pub fn look(&mut self, sheet: &mut Sheet) {
        let mut now = vec![false; sheet.cells.len()];
        let corners: Vec<[[f64; 2]; 3]> = (sheet.cells.iter())
            .map(|c| [0, 1, 2].map(|k| sheet.at[c.patch.nodes[k] as usize]))
            .map(|c| c.map(|p| [p.x, p.y]))
            .collect();
        for piece in &mut self.pieces {
            let on = |n: usize| {
                let c = corners[n];
                let past = |k: usize| {
                    let all = c.map(|p| p[k] - piece.at[k]);
                    all.iter().all(|v| *v > 0.0) || all.iter().all(|v| *v < 0.0)
                };
                if past(0) || past(1) {
                    return None;
                }
                let own = shares(c, piece.at)?;
                own.iter().all(|s| *s >= -1e-9).then_some((n, own))
            };
            // Mostly it is where it was.
            let before = piece.under.and_then(|(n, _)| on(n));
            piece.under = before.or_else(|| (0..corners.len()).find_map(on));
            match piece.under {
                Some((n, _)) => now[n] = true,
                None => piece.spring = 0.0,
            }
        }
        if let Some(gathers) = &self.gathers {
            for (n, cell) in sheet.cells.iter_mut().enumerate() {
                if self.inside[n] && !now[n] && !std::mem::replace(&mut self.out[n], true) {
                    for (m, more) in cell.memory.iter_mut().zip(gathers) {
                        m.plastic += more;
                    }
                }
            }
        }
        self.inside = now;
    }

    /// With how much it pushes the holder away, N.
    pub fn lifts(&self) -> f64 {
        let on = self.pieces.iter().filter(|p| p.under.is_some());
        self.lift * on.map(|p| p.long).sum::<f64>()
    }

    /// Adds what it holds the nodes with.
    pub fn drag(
        &mut self,
        sheet: &Sheet,
        speeds: &[DVec3],
        masses: &[f64],
        dt: f64,
        out: &mut [DVec3],
    ) {
        for piece in &mut self.pieces {
            let Some((n, shares)) = piece.under else {
                continue;
            };
            let nodes = sheet.cells[n].patch.nodes;
            let nodes = [nodes[0], nodes[1], nodes[2]].map(|n| n as usize);
            let [a, b, c] = nodes.map(|n| sheet.at[n]);
            let across = DVec3::new(piece.normal[0], piece.normal[1], 0.0);
            let facing = (b - a).cross(c - a).normalize_or_zero();
            let across = (across - across.dot(facing) * facing).normalize_or_zero();
            let both = || nodes.iter().zip(shares);
            let passing: f64 = both().map(|(n, s)| s * speeds[*n].dot(across)).sum();
            let mass: f64 = both().map(|(n, s)| s * masses[*n]).sum();
            let limit = self.hold * piece.long;
            let spring = piece.spring - SPRING * mass / dt * passing;
            piece.spring = spring.clamp(-limit, limit);
            for (n, s) in both() {
                out[*n] += s * piece.spring * across;
            }
        }
    }
}
