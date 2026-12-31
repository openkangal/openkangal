// SPDX-License-Identifier: AGPL-3.0-or-later
//! Retaining rings: for shafts (DIN 471) and for bores (DIN 472), drawn as
//! they sit in their groove.

use super::ring_tables::{Row, BORES, SHAFTS};
use super::shank::row;
use crate::family::{About, Choice, Family, Group, Refusal, Source};
use crate::part::{Data, Dimension, Groove, Seat};
use crate::shape::{circle, Body, Outline, Shape};
use crate::strength;
use glam::DVec2;

const COMPARED: &str = "fasteners.eu, data of DIN 471 and DIN 472";
const AND: &str = "fasten.it, data of DIN 471 and DIN 472";

pub static SHAFT_RING: Ring = Ring {
    about: About {
        id: "shaft_ring",
        name: "Retaining ring for shafts",
        standard: "DIN 471",
        group: Group::Rings,
        words: &["circlip", "snap", "external", "seeger"],
        source: Source {
            compared: &[COMPARED, AND],
            to_check: &[],
        },
    },
    rows: SHAFTS,
    bore: false,
};

pub static BORE_RING: Ring = Ring {
    about: About {
        id: "bore_ring",
        name: "Retaining ring for bores",
        standard: "DIN 472",
        group: Group::Rings,
        words: &["circlip", "snap", "internal", "seeger"],
        source: Source {
            compared: &[COMPARED, AND],
            to_check: &[],
        },
    },
    rows: BORES,
    bore: true,
};

pub struct Ring {
    about: About,
    rows: &'static [Row],
    /// It springs outwards into a bore.
    bore: bool,
}

impl Ring {
    fn find(&self, size: &str) -> Result<&'static Row, Refusal> {
        row(self.rows, |r| r.size, size)
    }

    /// The outline: the arc on the floor of the groove, two ears beside the
    /// opening on X, and the other arc, off centre, so that the ring is
    /// widest opposite the opening.
    fn outline(&self, r: &Row) -> Outline {
        let floor = 0.5 * r.d2;
        // Away from the groove: outwards on a shaft, inwards in a bore.
        let away = if self.bore { -1.0 } else { 1.0 };
        let ear = floor + away * r.a;
        // The opening and the end of an ear, as angles seen from the middle.
        let open = 0.35 * r.a / ear;
        let end = open + 1.1 * r.a / (floor + away * 0.5 * r.a);
        let at = |radius: f64, angle: f64| [radius * angle.cos(), radius * angle.sin()];
        // The other arc: `b` wide opposite the opening, 0.6 b beside it.
        let (wide, thin) = (r.b, 0.6 * r.b);
        let radius = floor + away * 0.5 * (wide + thin);
        let shift = -away * 0.5 * (wide - thin);
        // Where the ray at `end` meets that arc.
        let (sin, cos) = end.sin_cos();
        let reach = shift * cos + (radius * radius - (shift * sin).powi(2)).sqrt();
        let [a, b, c, d] = [at(floor, open), at(ear, open), at(ear, end), at(reach, end)];
        let middle = [0.0, 0.0];
        Outline::start(a[0], a[1])
            .line(b[0], b[1])
            .arc(middle, true, c[0], c[1])
            .line(d[0], d[1])
            .arc([shift, 0.0], true, d[0], -d[1])
            .line(c[0], -c[1])
            .arc(middle, true, b[0], -b[1])
            .line(a[0], -a[1])
            .arc(middle, false, a[0], a[1])
    }

    /// The middles of the holes for the pliers.
    fn holes(&self, r: &Row) -> [DVec2; 2] {
        let away = if self.bore { -1.0 } else { 1.0 };
        let radius = 0.5 * r.d2 + away * 0.55 * r.a;
        let ear = 0.5 * r.d2 + away * r.a;
        let angle = 0.35 * r.a / ear + 0.55 * r.a / radius;
        let up = DVec2::from_angle(angle) * radius;
        [up, DVec2::new(up.x, -up.y)]
    }
}

impl Family for Ring {
    fn about(&self) -> &About {
        &self.about
    }

    fn sizes(&self) -> Vec<&'static str> {
        self.rows.iter().map(|r| r.size).collect()
    }

    fn data(&self, choice: &Choice) -> Result<Data, Refusal> {
        let r = self.find(&choice.size)?;
        let name = format!(
            "{} {} - {} x {}",
            self.about.name, self.about.standard, r.size, r.s
        );
        let seat = if self.bore {
            Seat::into(r.d1)
        } else {
            Seat::on(r.d1)
        };
        let mut data = Data::new(name, strength::material(None), seat);
        let groove = Dimension::new("d2", "Diameter of the groove", r.d2);
        data.dimensions = vec![
            Dimension::new("d1", "Diameter of the shaft or bore", r.d1),
            Dimension::new("s", "Thickness", r.s).toleranced("h11"),
            Dimension::new("d3", "Diameter before mounting", r.d3),
            Dimension::new("a", "Height of the ears", r.a),
            Dimension::new("b", "Greatest width", r.b),
            Dimension::new("d5", "Holes for the pliers", r.d5),
            groove.toleranced(if self.bore { "H12" } else { "h12" }),
            Dimension::new("m", "Width of the groove", r.m).toleranced("H13"),
            Dimension::new("n", "Least distance to the end", r.n),
        ];
        data.grooves = vec![Groove::Round {
            floor: r.d2,
            width: r.m,
            to_end: r.n,
        }];
        Ok(data)
    }

    fn shape(&self, choice: &Choice) -> Result<Shape, Refusal> {
        let r = self.find(&choice.size)?;
        let mut region = self.outline(r).region();
        for (k, middle) in self.holes(r).into_iter().enumerate() {
            let mut hole = circle(middle, 0.5 * r.d5).outer.reversed();
            hole.src = vec![50 + k];
            region.holes.push(hole);
        }
        let body = Body::plate(0, region, 0.0, r.s);
        Ok(Shape::new(body, Vec::new()))
    }
}
