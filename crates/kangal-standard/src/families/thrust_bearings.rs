// SPDX-License-Identifier: AGPL-3.0-or-later
//! Thrust ball bearings for one direction (ISO 104, series 511 and 512).

use super::bearing_shape::{balls, count_around};
use super::bearing_tables::{Thrust, THRUST};
use super::rolling::bearing_data;
use super::shank::row;
use crate::family::{About, Choice, Family, Group, Refusal, Source};
use crate::part::{Data, Dimension};
use crate::shape::{Body, Outline, Shape};

pub static THRUST_BALL: ThrustBall = ThrustBall {
    about: About {
        id: "thrust_ball_bearing",
        name: "Thrust ball bearing",
        standard: "DIN 711",
        group: Group::Bearings,
        words: &["axial", "iso 104", "rolling"],
        source: Source {
            compared: &[
                "kinex.sk, dimensions of thrust ball bearings",
                "auburnbearing.com and nsk.com, series 511 and 512",
            ],
            to_check: &["D1"],
        },
    },
};

pub struct ThrustBall {
    about: About,
}

fn find(size: &str) -> Result<&'static Thrust, Refusal> {
    row(THRUST, |r| r.size, size)
}

impl Family for ThrustBall {
    fn about(&self) -> &About {
        &self.about
    }

    fn sizes(&self) -> Vec<&'static str> {
        THRUST.iter().map(|r| r.size).collect()
    }

    fn data(&self, choice: &Choice) -> Result<Data, Refusal> {
        let r = find(&choice.size)?;
        let mut data = bearing_data(&self.about, r.size, [r.d, r.outside, r.height]);
        let free = Dimension::new("D1", "Bore of the housing washer", r.free);
        data.dimensions.push(free);
        Ok(data)
    }

    /// The housing washer rests on z = 0, the shaft washer is on top.
    fn shape(&self, choice: &Choice) -> Result<Shape, Refusal> {
        let r = find(&choice.size)?;
        let circle = 0.5 * (r.d + r.outside);
        let ball = (0.55 * r.height).min(0.36 * (r.outside - r.d));
        let middle = 0.5 * r.height;
        let washer = |piece: u32, bore: f64, up: f64| {
            // The groove, a little wider than the balls, and the face.
            let radius = 0.54 * ball;
            let floor = 0.505 * ball;
            let face = 0.3 * ball;
            let center = [0.5 * circle, middle + up * (floor - radius)];
            let off = face - (floor - radius);
            let half = (radius * radius - off * off).sqrt();
            let (skin, z) = (middle + up * middle, middle + up * face);
            let (inside, out) = (0.5 * bore, 0.5 * r.outside);
            let outline = Outline::start(inside, skin)
                .line(inside, z)
                .line(0.5 * circle - half, z)
                .arc(center, up < 0.0, 0.5 * circle + half, z)
                .line(out, z)
                .line(out, skin);
            Body::turned(piece, outline)
        };
        let mut parts = vec![washer(0, r.free, -1.0)?, washer(1, r.d, 1.0)?];
        let count = count_around(circle, ball, 1.17);
        parts.extend(balls(2, count, circle, middle, ball)?);
        Ok(Shape::new(Body::beside(&parts), Vec::new()))
    }
}
