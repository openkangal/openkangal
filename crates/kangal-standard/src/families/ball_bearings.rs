// SPDX-License-Identifier: AGPL-3.0-or-later
//! Radial ball bearings: deep groove (series 60, 62, 63) and angular
//! contact at 40 degrees (72 B, 73 B). Both share the sizes of ISO 15.

use super::bearing_load::Balls;
use super::bearing_shape::{balls, count_around, Race};
use super::bearing_tables::{Radial, BALL_BEARINGS};
use super::rolling::bearing_data;
use super::shank::row;
use crate::family::{About, Choice, Family, Group, Refusal, Source};
use crate::part::{Data, Dimension, Rating, RollingRow};
use crate::shape::{Body, Shape};

const SOURCE: Source = Source {
    compared: &[
        "igus.co.uk and mrosupply.com, bearing dimension tables",
        "kinex.sk, dimensions of ball bearings",
    ],
    to_check: &[],
};

pub static DEEP_GROOVE: BallBearing = BallBearing {
    about: About {
        id: "deep_groove_bearing",
        name: "Deep groove ball bearing",
        standard: "DIN 625",
        group: Group::Bearings,
        words: &["radial", "iso 15", "rolling"],
        source: SOURCE,
    },
    form: 0,
    angle: 0.0,
};

pub static ANGULAR: BallBearing = BallBearing {
    about: About {
        id: "angular_contact_bearing",
        name: "Angular contact ball bearing",
        standard: "DIN 628",
        group: Group::Bearings,
        words: &["axial", "iso 15", "rolling", "40 degrees"],
        source: SOURCE,
    },
    form: 1,
    angle: 40.0,
};

pub struct BallBearing {
    about: About,
    /// Which of a row's names is meant.
    form: usize,
    /// Contact angle, degrees.
    angle: f64,
}

/// The inside, by proportions common to this kind.
fn inside(r: &Radial, angle: f64) -> Balls {
    let circle = 0.5 * (r.d + r.outside);
    let ball = 0.3 * (r.outside - r.d);
    let count = if angle == 0.0 {
        // As many as go in with the inner ring pushed aside: a little more
        // than half the circle.
        let each = 2.0 * (ball / circle).asin().to_degrees();
        (1.0 + 188.0 / each).round() as usize
    } else {
        count_around(circle, ball, 1.17)
    };
    Balls {
        ball,
        circle,
        count,
        angle: angle.to_radians(),
    }
}

impl BallBearing {
    fn find(&self, size: &str) -> Result<&'static Radial, Refusal> {
        row(BALL_BEARINGS, |r| r.names[self.form], size)
    }
}

impl Family for BallBearing {
    fn about(&self) -> &About {
        &self.about
    }

    fn sizes(&self) -> Vec<&'static str> {
        let names = BALL_BEARINGS.iter().map(|r| r.names[self.form]);
        names.filter(|n| !n.is_empty()).collect()
    }

    fn rolling_row(&self, size: &str) -> Option<RollingRow> {
        let own = inside(self.find(size).ok()?, self.angle);
        Some(RollingRow {
            element: own.ball,
            circle: own.circle,
            count: own.count,
            angle: own.angle,
            length: None,
        })
    }

    fn data(&self, choice: &Choice) -> Result<Data, Refusal> {
        let r = self.find(&choice.size)?;
        let mut data = bearing_data(&self.about, &choice.size, [r.d, r.outside, r.width]);
        let inner = inside(r, self.angle);
        if self.angle > 0.0 {
            // Where the lines of pressure meet the axis, from the back face.
            let a = 0.5 * r.width + 0.5 * inner.circle * inner.angle.tan();
            let a = Dimension::new("a", "Distance of the pressure centre", a);
            data.dimensions.push(a);
        }
        let rating = |name, force| Rating {
            name,
            force,
            estimated: true,
        };
        data.ratings = vec![
            rating("Dynamic load rating", inner.dynamic()),
            rating("Static load rating", inner.at_rest()),
        ];
        Ok(data)
    }

    fn shape(&self, choice: &Choice) -> Result<Shape, Refusal> {
        let r = self.find(&choice.size)?;
        let inner = inside(r, self.angle);
        let (middle, step) = (0.5 * inner.circle, 0.3 * inner.ball);
        let race = |skin: f64, side: f64, low: f64| {
            let shoulder = middle - side * step;
            Race {
                skin,
                width: r.width,
                chamfer: r.chamfer,
                shoulders: [middle - side * low * inner.ball, shoulder],
                circle: inner.circle,
                ball: inner.ball,
            }
        };
        // The outer ring of an angular one is open to the front.
        let front = if self.angle > 0.0 { 0.47 } else { 0.3 };
        let mut parts = vec![
            race(0.5 * r.d, 1.0, 0.3).body(0)?,
            race(0.5 * r.outside, -1.0, front).body(1)?,
        ];
        parts.extend(balls(
            2,
            inner.count,
            inner.circle,
            0.5 * r.width,
            inner.ball,
        )?);
        Ok(Shape::new(Body::beside(&parts), Vec::new()))
    }
}
