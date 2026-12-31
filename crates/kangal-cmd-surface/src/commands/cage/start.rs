// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a cage begins with and the rows that say how large it is.

use super::rows::{row, whole};
use crate::cage_round::Wish;
use crate::cage_skin::{ball, block, failure, outline, tube, Cage};
use crate::command::{Field, FieldValue};
use glam::DVec3;

pub(super) const FROM: &str = "f_cage_from";
const LABELS: &[&str] = &[
    "opt_cage_box",
    "opt_cage_ball",
    "opt_cage_tube",
    "opt_cage_outline",
    "opt_cage_shape",
];
const SIZE: [&str; 3] = ["f_cage_size_x", "f_cage_size_y", "f_cage_size_z"];
const PARTS: [&str; 3] = ["f_cage_parts_x", "f_cage_parts_y", "f_cage_parts_z"];
const RADIUS: &str = "f_cage_radius";
const HEIGHT: &str = "f_cage_height";
const AROUND: &str = "f_cage_around";
const ALONG: &str = "f_cage_along";
const FACE: &str = "f_cage_face";
const WITHIN: &str = "f_cage_within";
/// Faces along a side at the most.
const MOST: usize = 50;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Box,
    Ball,
    Tube,
    Outline,
    Shape,
}

const ALL: [Kind; 5] = [
    Kind::Box,
    Kind::Ball,
    Kind::Tube,
    Kind::Outline,
    Kind::Shape,
];

#[derive(Clone, Debug)]
pub(super) struct Start {
    from: Kind,
    size: [f64; 3],
    parts: [usize; 3],
    radius: f64,
    height: f64,
    around: usize,
    along: usize,
    /// Round a scan or a body.
    pub wish: Wish,
}

impl Default for Start {
    fn default() -> Start {
        Start {
            from: Kind::Box,
            size: [100.0; 3],
            parts: [2; 3],
            radius: 50.0,
            height: 100.0,
            around: 6,
            along: 3,
            wish: Wish::default(),
        }
    }
}

impl Start {
    pub fn is_outline(&self) -> bool {
        self.from == Kind::Outline
    }

    pub fn is_shape(&self) -> bool {
        self.from == Kind::Shape
    }

    pub fn rows(&self) -> Vec<Field> {
        let selected = ALL.iter().position(|f| *f == self.from).unwrap_or(0);
        let options = LABELS;
        let mut rows = vec![row(FROM, FieldValue::Choice { options, selected })];
        match self.from {
            Kind::Box => {
                let sizes = SIZE.into_iter().zip(self.size);
                rows.extend(sizes.map(|(key, v)| row(key, FieldValue::Length(v))));
                let parts = PARTS.into_iter().zip(self.parts);
                rows.extend(parts.map(|(key, n)| whole(key, n, 1, MOST)));
            }
            Kind::Ball => rows.push(row(RADIUS, FieldValue::Length(self.radius))),
            Kind::Tube => {
                rows.push(row(RADIUS, FieldValue::Length(self.radius)));
                rows.push(row(HEIGHT, FieldValue::Length(self.height)));
                rows.push(whole(AROUND, self.around, 3, MOST));
                rows.push(whole(ALONG, self.along, 1, MOST));
            }
            Kind::Outline => {}
            Kind::Shape => {
                rows.push(row(FACE, FieldValue::Length(self.wish.size)));
                rows.push(row(WITHIN, FieldValue::Length(self.wish.within)));
            }
        }
        rows
    }

    /// Takes the value of a row; whether it was one of these.
    pub fn set(&mut self, key: &str, value: &FieldValue) -> bool {
        let place = |keys: &[&str]| keys.iter().position(|k| *k == key);
        match value {
            FieldValue::Choice { selected, .. } if key == FROM => {
                self.from = ALL.get(*selected).copied().unwrap_or(Kind::Box);
            }
            FieldValue::Length(v) if key == RADIUS => self.radius = *v,
            FieldValue::Length(v) if key == HEIGHT => self.height = *v,
            FieldValue::Length(v) if key == FACE => self.wish.size = *v,
            FieldValue::Length(v) if key == WITHIN => self.wish.within = *v,
            FieldValue::Length(v) => match place(&SIZE) {
                Some(k) => self.size[k] = *v,
                None => return false,
            },
            FieldValue::Integer { value, .. } => {
                let n = (*value).clamp(1, MOST as i64) as usize;
                match place(&PARTS) {
                    Some(k) => self.parts[k] = n,
                    None if key == AROUND => self.around = n.max(3),
                    None if key == ALONG => self.along = n,
                    None => return false,
                }
            }
            _ => return false,
        }
        true
    }

    /// The cage; `corners`: those of the outline picked.
    pub fn cage(
        &self,
        corners: Option<Result<Vec<DVec3>, &'static str>>,
    ) -> Result<Cage, &'static str> {
        let made = match self.from {
            Kind::Box => block(DVec3::ZERO, DVec3::from_array(self.size), self.parts),
            Kind::Ball => ball(DVec3::ZERO, self.radius),
            Kind::Tube => tube(
                DVec3::ZERO,
                DVec3::Z * self.height,
                self.radius,
                [self.around, self.along],
            ),
            Kind::Outline => outline(&corners.unwrap_or(Err("err_cage_outline"))?),
            // It takes a while: made by its button.
            Kind::Shape => return Err("err_cage_round_press"),
        };
        made.map_err(|e| failure(e).key)
    }
}
