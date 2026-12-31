// SPDX-License-Identifier: AGPL-3.0-or-later
//! What is drawn of two compared shapes (docs/design/shape-compare.md, "The
//! picture"): both over each other, each in its colour, or one of them with
//! the faces that changed marked.

use super::{Comparison, Row, Status};
use crate::build::Shape;
use crate::command::Scene;
use crate::graphics::{FaceLook, LineLook};

/// What only the older side has: vermilion. The four colours are told apart
/// by colour-blind eyes too.
pub const OLDER: [u8; 3] = [213, 94, 0];
/// What only the newer side has: blue.
pub const NEWER: [u8; 3] = [0, 114, 178];
/// What both have: grey.
pub const BOTH: [u8; 3] = [176, 180, 186];
/// A body that was moved, at its new place: purple.
pub const MOVED: [u8; 3] = [170, 110, 180];

/// How much is left of what is seen through.
const THROUGH: f64 = 0.25;
/// The old place of a moved body.
const LEFT_BEHIND: f64 = 0.35;
/// The other bodies while one is chosen.
const OTHERS: f64 = 0.15;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum View {
    /// Both over each other.
    #[default]
    Both,
    Older,
    Newer,
    /// Both without what they have in common.
    Differences,
}

impl View {
    pub const ALL: [View; 4] = [View::Both, View::Older, View::Newer, View::Differences];
}

/// The text keys of [`View::ALL`].
pub const VIEWS: [&str; 4] = [
    "shc_view_both",
    "shc_view_older",
    "shc_view_newer",
    "shc_view_differences",
];

/// How a comparison is looked at.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Picture {
    pub view: View,
    /// Between the two: 0 the older alone, 0.5 both in full, 1 the newer.
    pub blend: f64,
    /// What is in both is seen through.
    pub through: bool,
    /// The row looked at; the others are pale.
    pub only: Option<usize>,
}

impl Default for Picture {
    fn default() -> Self {
        Picture {
            view: View::Both,
            blend: 0.5,
            through: false,
            only: None,
        }
    }
}

/// A shape on its way into the scene: colour and opacity (0 to 1) of a face.
struct Painter<'a> {
    scene: &'a mut Scene,
    /// Of the row being drawn.
    strength: f64,
}

impl Painter<'_> {
    fn add(&mut self, shape: &Shape, face: impl Fn(usize) -> ([u8; 3], f64)) {
        let look = |k: usize| {
            let (color, opacity) = face(k);
            FaceLook {
                color: Some(color),
                opacity: (100.0 * opacity * self.strength).round().clamp(0.0, 100.0) as u8,
                material: None,
            }
        };
        // A mesh has triangles without faces.
        let looks: Vec<FaceLook> = (0..shape.solid.faces.len().max(1)).map(look).collect();
        if looks.iter().all(|l| l.opacity == 0) {
            return;
        }
        self.scene.lines.push(LineLook {
            color: looks[0].color,
            ..LineLook::DEFAULT
        });
        self.scene.shapes.push(shape.clone());
        self.scene.looks.push(looks);
    }

    fn whole(&mut self, shape: Option<&Shape>, color: [u8; 3], opacity: f64) {
        if let Some(s) = shape {
            self.add(s, |_| (color, opacity));
        }
    }

    /// The faces `marked` in `color`, the others in `rest`.
    fn marked(
        &mut self,
        shape: Option<&Shape>,
        marked: &[bool],
        color: ([u8; 3], f64),
        rest: ([u8; 3], f64),
    ) {
        if let Some(s) = shape {
            // Without faces all of it is what changed.
            let on = |k: usize| marked.get(k).copied().unwrap_or(true);
            self.add(s, |k| if on(k) { color } else { rest });
        }
    }

    /// Both over each other; `common`: how strong what they share is drawn.
    fn over_each_other(&mut self, row: &Row, blend: f64, common: f64) {
        let older = (2.0 * (1.0 - blend)).clamp(0.0, 1.0);
        let newer = (2.0 * blend).clamp(0.0, 1.0);
        let (old, new) = (row.old.as_ref(), row.new.as_ref());
        let shared = if row.status.is_moved() { MOVED } else { BOTH };
        match row.status {
            Status::Added => return self.whole(new, NEWER, newer),
            Status::Missing => return self.whole(old, OLDER, older),
            _ => {}
        }
        if row.status.is_moved() {
            self.whole(old, OLDER, LEFT_BEHIND * older);
        }
        if let Some(p) = &row.pieces {
            self.whole(p.both.as_ref(), shared, common);
            self.whole(p.only_old.as_ref(), OLDER, older);
            self.whole(p.only_new.as_ref(), NEWER, newer);
        } else if row.faces_only.is_some() {
            // The faces that did not change are drawn once, of the newer.
            if !row.status.is_moved() {
                self.marked(old, &row.changed_old, (OLDER, older), (BOTH, 0.0));
            }
            self.marked(new, &row.changed_new, (NEWER, newer), (shared, common));
        } else {
            self.whole(new, shared, common);
        }
    }
}

/// What the view shows of `c`.
pub fn picture(c: &Comparison, how: &Picture) -> Scene {
    let mut scene = Scene::default();
    for (k, row) in c.rows.iter().enumerate() {
        let pale = how.only.is_some_and(|only| only != k);
        let mut paint = Painter {
            scene: &mut scene,
            strength: if pale { OTHERS } else { 1.0 },
        };
        let rest = if row.status.is_moved() { MOVED } else { BOTH };
        match how.view {
            View::Both => {
                let common = if how.through { THROUGH } else { 1.0 };
                paint.over_each_other(row, how.blend, common);
            }
            View::Differences if row.status == Status::Same => {}
            View::Differences => {
                // A body that only moved is all there is to see of it.
                let common = if row.status == Status::Moved {
                    1.0
                } else {
                    0.0
                };
                paint.over_each_other(row, 0.5, common);
            }
            View::Older => {
                let old = row.old.as_ref();
                paint.marked(old, marks(row, &row.changed_old), (OLDER, 1.0), (rest, 1.0));
            }
            View::Newer => {
                let new = row.new.as_ref();
                paint.marked(new, marks(row, &row.changed_new), (NEWER, 1.0), (rest, 1.0));
            }
        }
    }
    scene
}

/// The marks of the faces of a row; a mesh or a curve has one for all of it.
fn marks<'a>(row: &Row, faces: &'a [bool]) -> &'a [bool] {
    match (faces.is_empty(), row.status) {
        (true, Status::Same | Status::Moved) => &[false],
        _ => faces,
    }
}
