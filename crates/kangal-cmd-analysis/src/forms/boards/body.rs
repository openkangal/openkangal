// SPDX-License-Identifier: AGPL-3.0-or-later
//! The board among the bodies of a study (docs/design/boards.md, "The
//! board"): a flat plate with its outline, its thickness and axes in its
//! plane. Those are the axes of the part, so a place on the board is typed as
//! the part is drawn.

use crate::analysis::{Filled, Item, Load as Kept, LoadForm, Settings, BOARD_BODY, BOARD_PART};
use crate::analysis_bodies::{face_among, is_structure, mesh_of_body, taking};
use crate::analysis_case::size_of;
use crate::engines::{BodyOf, Job};
use glam::DVec3;
use kangal_analysis::AnalysisError;
use kangal_boards::{BoardError, Grid, Outline, Rect};

/// A face is flat with the board when its normal is this close to that of the
/// board.
const LEVEL: f64 = 1.0 - 1e-6;
/// The two sides of a plate are alike to this part of their area, and are so
/// much of the skin of the body.
const ALIKE: f64 = 0.25;
const MOST_OF_SKIN: f64 = 0.6;
/// Cells along the longer side of the board.
const CELLS: [f64; 2] = [40.0, 240.0];

pub(super) fn why(text: impl Into<String>) -> AnalysisError {
    AnalysisError::Condition(text.into())
}

pub(super) fn refused(e: BoardError) -> AnalysisError {
    match e {
        BoardError::Stopped => AnalysisError::Stopped,
        e => why(e.to_string()),
    }
}

/// The plane of the board: places are lengths along the axes from the origin
/// of the part.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Axes {
    pub x: DVec3,
    pub y: DVec3,
    /// Out of its top.
    pub up: DVec3,
}

impl Axes {
    /// Of a board with a side whose normal is `normal`: the two axes of the
    /// part that lie most in it. The top is the side from which the first
    /// turns anticlockwise into the second.
    pub fn of(normal: DVec3) -> Axes {
        let own = normal.abs();
        let [a, b] = if own.z >= own.x && own.z >= own.y {
            [DVec3::X, DVec3::Y]
        } else if own.y >= own.x {
            [DVec3::X, DVec3::Z]
        } else {
            [DVec3::Y, DVec3::Z]
        };
        let up = normal * a.cross(b).dot(normal).signum();
        let x = (a - up * a.dot(up)).normalize();
        Axes {
            x,
            y: up.cross(x),
            up,
        }
    }

    pub fn flat(&self, p: DVec3) -> [f64; 2] {
        [p.dot(self.x), p.dot(self.y)]
    }

    /// The point at `place` and so far along the normal.
    pub fn point(&self, place: [f64; 2], height: f64) -> DVec3 {
        self.x * place[0] + self.y * place[1] + self.up * height
    }
}

/// A flat piece of a side: the number of its face and its corners in the plane.
type Piece = (usize, [[f64; 2]; 3]);

pub(super) struct BoardBody {
    /// Its number among the bodies of the study.
    pub number: usize,
    pub axes: Axes,
    /// How far the top is from the origin along the normal, mm.
    pub top: f64,
    pub thickness: f64,
    pub outline: Outline,
    /// Of the top and of the bottom.
    pieces: [Vec<Piece>; 2],
}

/// The body that is the board: the only one, or the one pointed at.
fn number(job: &Job, bodies: &[BodyOf]) -> Result<usize, AnalysisError> {
    if bodies.len() == 1 {
        return Ok(0);
    }
    let pointed = job
        .study
        .loads
        .iter()
        .filter(|l| l.what.is_form(BOARD_BODY.id));
    let on = match is_structure(job.a) {
        true => taking(job.a, job.source),
        false => Vec::new(),
    };
    let mut found: Vec<usize> = pointed
        .flat_map(|l| job.a.with_groups(&l.supports, &l.groups))
        .filter_map(|s| Some(face_among(&on, &s)?.0))
        .collect();
    found.sort_unstable();
    found.dedup();
    match found[..] {
        [one] => Ok(one),
        [] => Err(why(
            "several bodies take part: say with Board which of them is the board",
        )),
        _ => Err(why(
            "Board points at several bodies: a case is about one board",
        )),
    }
}

impl BoardBody {
    pub fn of(job: &Job, bodies: &[BodyOf]) -> Result<BoardBody, AnalysisError> {
        let number = number(job, bodies)?;
        let body = &bodies[number];
        let triangles: Vec<(usize, [DVec3; 3], DVec3)> = (body.solid.mesh.tris.iter())
            .map(|t| (t.face as usize, t.p, t.normal))
            .collect();
        BoardBody::read(number, &triangles)
            .ok_or_else(|| why(format!("{} is no flat plate, so it is no board", body.name)))
    }

    /// `triangles`: the face, the corners and the normal of each.
    fn read(number: usize, triangles: &[(usize, [DVec3; 3], DVec3)]) -> Option<BoardBody> {
        let area = |p: &[DVec3; 3]| (p[1] - p[0]).cross(p[2] - p[0]).length() / 2.0;
        let faces = triangles.iter().map(|t| t.0 + 1).max()?;
        let mut sums = vec![(0.0, DVec3::ZERO); faces];
        for (face, p, normal) in triangles {
            sums[*face].0 += area(p);
            sums[*face].1 += *normal * area(p);
        }
        // A curved face has a shorter sum of normals than it has area.
        let flat = |s: &&(f64, DVec3)| s.1.length() > LEVEL * s.0;
        let largest = (sums.iter().filter(flat)).max_by(|a, b| a.0.total_cmp(&b.0))?;
        let axes = Axes::of(largest.1.normalize());
        let level = |t: &&(usize, [DVec3; 3], DVec3), up: f64| t.2.dot(axes.up) * up > LEVEL;
        // The outermost flat faces of each side.
        let side = |up: f64| -> (f64, Vec<Piece>) {
            let own: Vec<_> = triangles.iter().filter(|t| level(t, up)).collect();
            let height = |t: &(usize, [DVec3; 3], DVec3)| up * t.1[0].dot(axes.up);
            let far = own
                .iter()
                .map(|t| height(t))
                .fold(f64::NEG_INFINITY, f64::max);
            let out = own.iter().filter(|t| height(t) > far - 1e-3);
            let pieces = out.map(|t| (t.0, t.1.map(|p| axes.flat(p))));
            (up * far, pieces.collect())
        };
        let ((top, above), (bottom, below)) = (side(1.0), side(-1.0));
        let outline = |p: &[Piece]| Outline {
            triangles: p.iter().map(|t| t.1).collect(),
        };
        let [a, b] = [&above, &below].map(|p| outline(p).area());
        let skin: f64 = sums.iter().map(|s| s.0).sum();
        let thickness = top - bottom;
        let is_plate = thickness > 0.0
            && (a - b).abs() <= ALIKE * a.max(b)
            && a + b >= MOST_OF_SKIN * skin
            && thickness.is_finite();
        is_plate.then(|| BoardBody {
            number,
            axes,
            top,
            thickness,
            outline: outline(&above),
            pieces: [above, below],
        })
    }

    /// The cells for the mesh size of the study.
    pub fn grid(&self, job: &Job, bodies: &[BodyOf]) -> Result<Grid, AnalysisError> {
        let body = &bodies[self.number];
        let size = match is_structure(job.a) {
            true => {
                let own = taking(job.a, job.source);
                let entry = own.get(self.number).map(|t| t.entry);
                entry.map(|e| size_of(&mesh_of_body(job.a, job.study, e), body.solid))
            }
            false => Some(size_of(job.a.mesh_of(job.study), body.solid)),
        };
        let [low, high] = self.outline.bounds();
        let longest = (high[0] - low[0]).max(high[1] - low[1]);
        let wanted = longest / size.unwrap_or(longest / CELLS[0]);
        let cells = wanted.clamp(CELLS[0], CELLS[1]) as usize;
        Grid::over(&self.outline, cells).map_err(refused)
    }

    /// The face of side `side` (0: the top) at `place`: the one it is on, or
    /// any of the side.
    pub fn face_at(&self, side: usize, place: [f64; 2]) -> Option<usize> {
        let all = &self.pieces[side];
        let own = all.iter().find(|(_, t)| holds(t, place));
        own.or(all.first()).map(|(face, _)| *face)
    }

    /// Width and height along its axes.
    pub fn size(&self) -> [f64; 2] {
        let [low, high] = self.outline.bounds();
        [high[0] - low[0], high[1] - low[1]]
    }
}

fn holds(t: &[[f64; 2]; 3], p: [f64; 2]) -> bool {
    let side =
        |a: [f64; 2], b: [f64; 2]| (b[0] - a[0]) * (p[1] - a[1]) - (b[1] - a[1]) * (p[0] - a[0]);
    let all = [side(t[0], t[1]), side(t[1], t[2]), side(t[2], t[0])];
    all.iter().all(|s| *s >= 0.0) || all.iter().all(|s| *s <= 0.0)
}

/// The loads of `form` in the study, with their names and settings.
pub(super) fn all_of<'a>(
    job: &'a Job,
    form: &'static LoadForm,
) -> impl Iterator<Item = (&'a str, Settings)> {
    let own = move |l: &'a Item<Kept>| match &l.what {
        Kept::Form(Filled { of, settings }) if of.id == form.id => {
            Some((l.name.as_str(), *settings))
        }
        _ => None,
    };
    job.study.loads.iter().filter_map(own)
}

pub(super) fn place(s: &Settings) -> Rect {
    Rect {
        middle: [s.get("x"), s.get("y")],
        size: [s.get("length"), s.get("width")],
        turned: s.get("turned"),
    }
}

/// What looks wrong with the places of the parts: they hang over the edge, or
/// two stand on one place.
pub(super) fn doubts(job: &Job, grid: &Grid) -> Vec<String> {
    let all: Vec<(&str, usize, Rect, Vec<usize>)> = all_of(job, &BOARD_PART)
        .map(|(name, s)| (name, s.count("side"), place(&s), grid.under(&place(&s))))
        .collect();
    let mut out = Vec::new();
    for (i, (name, side, r, own)) in all.iter().enumerate() {
        let [stands, needs] = [own.len() as f64 * grid.area(), r.area()];
        if needs > 9.0 * grid.area() && stands < 0.8 * needs {
            out.push(format!(
                "{name} hangs over the edge of the board: only the part of it on the board gives \
                 heat to it."
            ));
        }
        for (other, there, _, cells) in &all[i + 1..] {
            // One cell is shared by neighbours that touch.
            let shared = own.iter().filter(|c| cells.contains(c)).count();
            if side == there && 4 * shared > own.len().min(cells.len()) {
                out.push(format!("{name} and {other} stand on the same place."));
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A box as triangles of six faces.
    fn block(size: DVec3) -> Vec<(usize, [DVec3; 3], DVec3)> {
        let mut out = Vec::new();
        for axis in 0..3 {
            let turned = |v: DVec3| match axis {
                0 => DVec3::new(v.z, v.x, v.y),
                1 => DVec3::new(v.y, v.z, v.x),
                _ => v,
            };
            for (n, z) in [0.0, 1.0].into_iter().enumerate() {
                let p = [(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)]
                    .map(|(x, y)| turned(DVec3::new(x, y, z)) * size);
                let normal = turned(DVec3::Z) * if n == 1 { 1.0 } else { -1.0 };
                out.push((2 * axis + n, [p[0], p[1], p[2]], normal));
                out.push((2 * axis + n, [p[0], p[2], p[3]], normal));
            }
        }
        out
    }

    #[test]
    fn a_plate_is_a_board_in_the_axes_of_the_part() {
        let b = BoardBody::read(0, &block(DVec3::new(100.0, 60.0, 1.6))).unwrap();
        assert_eq!(b.size(), [100.0, 60.0]);
        assert!((b.thickness - 1.6).abs() < 1e-12 && (b.top - 1.6).abs() < 1e-12);
        assert_eq!(
            (b.axes.x, b.axes.y, b.axes.up),
            (DVec3::X, DVec3::Y, DVec3::Z)
        );
        // Drawn upright in the plane of X and Z: its top looks to -Y.
        let b = BoardBody::read(0, &block(DVec3::new(100.0, 1.6, 60.0))).unwrap();
        assert_eq!((b.axes.x, b.axes.y), (DVec3::X, DVec3::Z));
        assert_eq!(b.axes.up, -DVec3::Y);
        assert_eq!(b.size(), [100.0, 60.0]);
        assert!((b.outline.area() - 6000.0).abs() < 1e-9);
        assert_eq!(b.axes.point([3.0, 4.0], b.top), DVec3::new(3.0, 0.0, 4.0));
        assert!(b.face_at(0, [50.0, 30.0]) != b.face_at(1, [50.0, 30.0]));
        // A cube is none.
        assert!(BoardBody::read(0, &block(DVec3::splat(10.0))).is_none());
    }
}
