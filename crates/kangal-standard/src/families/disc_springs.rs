// SPDX-License-Identifier: AGPL-3.0-or-later
//! Disc springs of series A (DIN 2093): flat cones that carry a large force
//! over a short way.

use super::shank::row;
use crate::family::{About, Choice, Family, Group, Refusal, Source};
use crate::material::STEEL;
use crate::part::{Data, Dimension, Rating, Seat};
use crate::shape::{Body, Outline, Shape};
use std::f64::consts::PI;

/// A size; mm.
struct Row {
    size: &'static str,
    /// Outer and inner diameter.
    de: f64,
    di: f64,
    /// Thickness, and the height of the free spring.
    t: f64,
    l0: f64,
}

const fn disc(size: &'static str, [de, di, t, l0]: [f64; 4]) -> Row {
    Row {
        size,
        de,
        di,
        t,
        l0,
    }
}

const ROWS: &[Row] = &[
    disc("8x4.2", [8.0, 4.2, 0.4, 0.6]),
    disc("10x5.2", [10.0, 5.2, 0.5, 0.75]),
    disc("12.5x6.2", [12.5, 6.2, 0.7, 1.0]),
    disc("14x7.2", [14.0, 7.2, 0.8, 1.1]),
    disc("16x8.2", [16.0, 8.2, 0.9, 1.25]),
    disc("18x9.2", [18.0, 9.2, 1.0, 1.4]),
    disc("20x10.2", [20.0, 10.2, 1.1, 1.55]),
    disc("22.5x11.2", [22.5, 11.2, 1.25, 1.75]),
    disc("25x12.2", [25.0, 12.2, 1.5, 2.05]),
    disc("28x14.2", [28.0, 14.2, 1.5, 2.15]),
    disc("31.5x16.3", [31.5, 16.3, 1.75, 2.45]),
    disc("35.5x18.3", [35.5, 18.3, 2.0, 2.8]),
    disc("40x20.4", [40.0, 20.4, 2.25, 3.15]),
    disc("45x22.4", [45.0, 22.4, 2.5, 3.5]),
    disc("50x25.4", [50.0, 25.4, 3.0, 4.1]),
    disc("56x28.5", [56.0, 28.5, 3.0, 4.3]),
    disc("63x31", [63.0, 31.0, 3.5, 4.9]),
    disc("71x36", [71.0, 36.0, 4.0, 5.6]),
    disc("80x41", [80.0, 41.0, 5.0, 6.7]),
    disc("90x46", [90.0, 46.0, 5.0, 7.0]),
    disc("100x51", [100.0, 51.0, 6.0, 8.2]),
];

pub static DISC: DiscSpring = DiscSpring {
    about: About {
        id: "disc_spring",
        name: "Disc spring",
        standard: "DIN 2093 A",
        group: Group::Springs,
        words: &["belleville", "cup", "conical", "washer"],
        source: Source {
            compared: &["fasten.it, data of DIN 2093"],
            to_check: &["de", "di", "t", "l0"],
        },
    },
};

pub struct DiscSpring {
    about: About,
}

/// The force at the way `s` (J. Almen, A. Laszlo, *The uniform-section disk
/// spring*, Trans. ASME 58, 1936), N: Young's modulus of spring steel
/// 206 GPa, Poisson's ratio 0.3.
fn force(r: &Row, s: f64) -> f64 {
    let (ratio, h0) = (r.de / r.di, r.l0 - r.t);
    let k1 =
        ((ratio - 1.0) / ratio).powi(2) / ((ratio + 1.0) / (ratio - 1.0) - 2.0 / ratio.ln()) / PI;
    let (way, cone) = (s / r.t, h0 / r.t);
    let stiff = 4.0 * 206_000.0 / (1.0 - 0.09) * r.t.powi(4) / (k1 * r.de * r.de);
    stiff * way * ((cone - way) * (cone - way / 2.0) + 1.0)
}

impl Family for DiscSpring {
    fn about(&self) -> &About {
        &self.about
    }

    fn sizes(&self) -> Vec<&'static str> {
        ROWS.iter().map(|r| r.size).collect()
    }

    fn data(&self, choice: &Choice) -> Result<Data, Refusal> {
        let r = row(ROWS, |r| r.size, &choice.size)?;
        let name = format!("{} {} - {}", self.about.name, self.about.standard, r.size);
        // The rod inside is a little thinner than the bore.
        let mut data = Data::new(name, STEEL, Seat::on(0.975 * r.di));
        let h0 = r.l0 - r.t;
        data.dimensions = vec![
            Dimension::new("de", "Outer diameter", r.de),
            Dimension::new("di", "Inner diameter", r.di),
            Dimension::new("t", "Thickness", r.t),
            Dimension::new("l0", "Height when free", r.l0),
            Dimension::new("s", "Way at three quarters", 0.75 * h0),
        ];
        data.ratings = vec![Rating {
            name: "Force at three quarters of its way",
            force: force(r, 0.75 * h0),
            estimated: true,
        }];
        Ok(data)
    }

    /// Free, its outer edge on z = 0.
    fn shape(&self, choice: &Choice) -> Result<Shape, Refusal> {
        let r = row(ROWS, |r| r.size, &choice.size)?;
        let (inner, outer, h0) = (0.5 * r.di, 0.5 * r.de, r.l0 - r.t);
        let section = [[inner, h0], [outer, 0.0], [outer, r.t], [inner, r.l0]];
        let ring = Body::turned(0, Outline::polygon(&section))?;
        Ok(Shape::new(ring, Vec::new()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// By hand for 50 x 25.4 x 3: K1 = 0.6878, 11.98 kN at 0.825 mm.
    #[test]
    fn the_force_of_a_disc_spring() {
        let r = row(ROWS, |r| r.size, "50x25.4").unwrap();
        let f = force(r, 0.825);
        println!("{f:.0} N");
        assert!((f - 11_976.5).abs() < 0.5, "{f}");
        assert_eq!(force(r, 0.0), 0.0);
    }
}
