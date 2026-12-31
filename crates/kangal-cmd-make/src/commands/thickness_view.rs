// SPDX-License-Identifier: AGPL-3.0-or-later
//! The thickness of a part in colours, a view of the check of a moulded part
//! (docs/design/manufacturability.md, "Thickness in colours").

use super::judge::{CANNOT, COSTLY};
use super::words::filled;
use crate::build::Shape;
use crate::command::{Field, FieldValue, Legend, Overlay, Shaded};
use crate::i18n::{tr, Lang};
use crate::units::{NumberFormat, Quantity as Q};
use kangal_kernel::measure::Walls;
use kangal_make::thickness::{picture, Band, Picture, Reading};
use std::sync::Arc;

const SHOW: &str = "f_make_thick_show";
const BY: &str = "f_make_thick_by";
const LEAST: &str = "f_make_thick_least";
const MOST: &str = "f_make_thick_most";
pub const TOLD: &str = "f_make_thick_told";
const BYS: &[&str] = &["make_thick_ball", "make_thick_ray"];
/// Within the limits.
const WITHIN: [u8; 3] = [150, 156, 164];

#[derive(Default)]
pub struct ThicknessView {
    on: bool,
    by: Reading,
    /// Typed over those of the shop.
    own: [Option<f64>; 2],
    shop: [f64; 2],
    /// Prepared once for a shape.
    walls: Option<(Shape, Option<Walls>)>,
    made: Option<Made>,
}

struct Made {
    by: Reading,
    limits: [f64; 2],
    picture: Picture,
    shaded: Arc<Vec<Shaded>>,
}

impl ThicknessView {
    fn limits(&self) -> [f64; 2] {
        [0, 1].map(|i| self.own[i].unwrap_or(self.shop[i]))
    }

    /// Is it shown in place of the findings?
    pub fn is_on(&self) -> bool {
        self.on
    }

    /// Reads the thickness again when the shape or what is asked changed.
    pub fn read(&mut self, shape: Option<&Shape>, shop: [f64; 2]) {
        self.shop = shop;
        let Some(shape) = shape.filter(|_| self.on) else {
            self.made = None;
            return;
        };
        let known = self.walls.as_ref();
        if known.is_none_or(|(s, _)| !Shape::ptr_eq(s, shape)) {
            self.walls = Some((shape.clone(), Walls::new(&shape.solid)));
            self.made = None;
        }
        let limits = self.limits();
        let same = |m: &Made| m.by == self.by && m.limits == limits;
        if self.made.as_ref().is_some_and(same) || limits[0] > limits[1] {
            return;
        }
        let Some((_, Some(walls))) = &self.walls else {
            return;
        };
        // Stopped: the last picture stays until the next one is whole.
        let Some(picture) = picture(walls, &shape.mesh, self.by, limits) else {
            return;
        };
        let colour = |b: Band| match b {
            Band::Below => Some(CANNOT),
            Band::Inside => Some(WITHIN),
            Band::Above => Some(COSTLY),
            Band::NoWall => None,
        };
        let pieces = picture.pieces.iter();
        let shaded = pieces.filter_map(|(p, b)| Some((*p, [colour(*b)?; 3])));
        self.made = Some(Made {
            by: self.by,
            limits,
            shaded: Arc::new(shaded.collect()),
            picture,
        });
    }

    pub fn rows(&self) -> Vec<Field> {
        let row = |key, value| Field { key, value };
        let mut out = vec![row(SHOW, FieldValue::Bool(self.on))];
        if self.on {
            let [least, most] = self.limits();
            let selected = usize::from(self.by == Reading::Ray);
            out.extend([
                row(
                    BY,
                    FieldValue::Choice {
                        options: BYS,
                        selected,
                    },
                ),
                row(LEAST, FieldValue::Length(least)),
                row(MOST, FieldValue::Length(most)),
                row(TOLD, FieldValue::Text),
            ]);
        }
        out
    }

    /// Was the row one of these?
    pub fn set(&mut self, key: &str, value: &FieldValue) -> bool {
        match (key, value) {
            (SHOW, FieldValue::Bool(on)) => self.on = *on,
            (BY, FieldValue::Choice { selected, .. }) => {
                self.by = match selected {
                    1 => Reading::Ray,
                    _ => Reading::Ball,
                };
            }
            (LEAST, FieldValue::Length(v)) if *v >= 0.0 => self.own[0] = Some(*v),
            (MOST, FieldValue::Length(v)) if *v >= 0.0 => self.own[1] = Some(*v),
            (LEAST | MOST, _) => {}
            _ => return false,
        }
        true
    }

    pub fn told(&self, f: &NumberFormat, lang: Lang) -> String {
        let [a, b] = self.limits();
        if a > b {
            return tr(lang, "make_thick_crossed").to_owned();
        }
        let Some(p) = self.made.as_ref().map(|m| &m.picture) else {
            return String::new();
        };
        let (Some(least), Some(most)) = (p.least, p.most) else {
            return tr(lang, "make_thick_none").to_owned();
        };
        let share = |i: usize| format!("{:.1}", 100.0 * p.shares[i]);
        let values = [
            f.text(Q::Length, least.0),
            f.text(Q::Length, most.0),
            share(0),
            share(1),
            share(2),
            share(3),
        ];
        filled(tr(lang, "make_thick_told"), &values)
    }

    pub fn overlay(&self, f: &NumberFormat, lang: Lang) -> Overlay {
        let mut out = Overlay::default();
        let Some(made) = &self.made else {
            return out;
        };
        out.shaded = made.shaded.clone();
        for (v, at) in made.picture.least.iter().chain(&made.picture.most) {
            out.points.push(*at);
            out.labels.push((*at, f.text(Q::Length, *v)));
        }
        let ends = [made.picture.least, made.picture.most].map(|e| e.map_or(0.0, |e| e.0));
        let [a, b] = made.limits;
        let marks = [ends[0].min(a), a, b, ends[1].max(b)];
        out.legend = Some(Legend {
            title: tr(lang, "make_thick_legend").to_owned(),
            bands: vec![CANNOT, WITHIN, COSTLY],
            labels: marks.map(|v| f.text(Q::Length, v)).to_vec(),
        });
        out
    }
}
