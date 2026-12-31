// SPDX-License-Identifier: AGPL-3.0-or-later
//! A lens as a designer writes it down: a row for each surface with its
//! radius, the way to the next one, what fills that way, and its diameter.

use super::{Surface, System};
use crate::error::OpticsError;
use crate::glass::{glass, Medium};
use crate::surface::Profile;
use serde::{Deserialize, Serialize};

/// One surface.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Row {
    /// Positive when the centre lies behind the surface; 0: a plane.
    pub radius: f64,
    /// Along the axis to the next surface, mm. Of the last row: to the
    /// picture; 0 when that is looked for.
    pub distance: f64,
    /// What lies behind the surface: a glass by its name, `1.52/64` for an
    /// index and an Abbe number, `1.52` for an index alone; empty: air.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub glass: String,
    /// Of the clear face, mm.
    pub diameter: f64,
    /// 0 for a sphere, -1 for a parabola.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub conic: f64,
    /// The factors of r^4, r^6, ...
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub terms: Vec<f64>,
}

fn is_zero(v: &f64) -> bool {
    *v == 0.0
}

impl Row {
    pub fn new(radius: f64, distance: f64, glass: &str, diameter: f64) -> Row {
        Row {
            radius,
            distance,
            glass: glass.to_owned(),
            diameter,
            ..Row::default()
        }
    }

    pub fn shape(&self) -> Profile {
        Profile {
            conic: self.conic,
            terms: self.terms.clone(),
            ..Profile::sphere(self.radius)
        }
    }

    /// Is there something else than air behind it?
    pub fn has_glass(&self) -> bool {
        !is_air(&self.glass)
    }
}

/// A row of lenses.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct LensRow {
    pub rows: Vec<Row>,
    /// The surface that is the stop, from 0 on.
    #[serde(default)]
    pub stop: usize,
}

/// A piece of glass of a lens row.
#[derive(Clone, Debug, PartialEq)]
pub struct Element {
    /// The row of its front.
    pub row: usize,
    /// Where the vertex of its front stands on the axis; the first surface of
    /// the row stands at 0.
    pub place: f64,
    pub thick: f64,
    pub glass: String,
    pub front: Profile,
    pub back: Profile,
    /// Half the diameters of the two faces.
    pub clear: [f64; 2],
}

fn is_air(name: &str) -> bool {
    let name = name.trim();
    name.is_empty() || name.eq_ignore_ascii_case("air")
}

/// What `name` stands for: a glass of the list, `index/Abbe`, or an index.
pub fn medium(name: &str) -> Result<Medium, OpticsError> {
    let name = name.trim();
    if is_air(name) {
        return Ok(Medium::air());
    }
    if let Some(g) = glass(name) {
        return Ok(g.into());
    }
    let unknown = || OpticsError::Glass(name.to_owned());
    let mut numbers = name.split('/').map(|t| t.trim().parse::<f64>());
    let index = numbers.next().and_then(Result::ok).ok_or_else(unknown)?;
    let abbe = numbers.next().transpose().map_err(|_| unknown())?;
    let sound = (1.0..=5.0).contains(&index) && abbe.is_none_or(|v| v > 1.0 && v < 1000.0);
    if !sound || numbers.next().is_some() {
        return Err(unknown());
    }
    Ok(match abbe {
        Some(v) => Medium::of_numbers(name, index, v),
        None => Medium::constant(name, index),
    })
}

impl LensRow {
    /// A single lens of 100 mm focal length, bent for the least spherical
    /// aberration of light from far away.
    pub fn single() -> LensRow {
        LensRow {
            rows: vec![
                Row::new(59.5, 4.0, "N-BK7", 25.0),
                Row::new(-384.21, 0.0, "", 25.0),
            ],
            stop: 0,
        }
    }

    /// Two cemented lenses whose colours meet, 100 mm at f/5.
    pub fn cemented_pair() -> LensRow {
        LensRow {
            rows: PAIR.map(|(r, d, g)| Row::new(r, d, g, 21.0)).to_vec(),
            stop: 0,
        }
    }

    /// Three lenses in air, 50 mm at f/4 for 16 degrees to each side (after
    /// the form H. D. Taylor found in 1893).
    pub fn three_lenses() -> LensRow {
        let rows = TRIPLET.map(|(r, d, g, wide)| Row::new(r, d, g, wide));
        LensRow {
            rows: rows.to_vec(),
            stop: 2,
        }
    }

    /// The places of the surfaces along the axis, the first at 0.
    pub fn places(&self) -> Vec<f64> {
        let mut at = 0.0;
        self.rows
            .iter()
            .map(|r| {
                let own = at;
                at += r.distance;
                own
            })
            .collect()
    }

    /// The same lens `by` times as large.
    pub fn scaled(&self, by: f64) -> LensRow {
        let mut out = self.clone();
        for r in &mut out.rows {
            r.radius *= by;
            r.distance *= by;
            r.diameter *= by;
            // z = a r^p: both sides grow, so a falls by the power p - 1.
            for (k, a) in r.terms.iter_mut().enumerate() {
                *a *= by.powi(-(2 * k as i32 + 3));
            }
        }
        out
    }

    pub fn system(&self) -> Result<System, OpticsError> {
        if self.rows.is_empty() {
            return Err(OpticsError::Empty);
        }
        let sound = |r: &Row| {
            let numbers = [r.radius, r.distance, r.conic];
            numbers.iter().chain(&r.terms).all(|v| v.is_finite())
        };
        if !self.rows.iter().all(sound) {
            return Err(OpticsError::Value("a number of a row"));
        }
        if self.rows.iter().any(|r| r.distance < 0.0) {
            return Err(OpticsError::Value("a distance"));
        }
        let surface = |(r, place): (&Row, f64)| {
            let clear = if r.diameter > 0.0 {
                0.5 * r.diameter
            } else {
                f64::INFINITY
            };
            Surface::new(place, r.shape(), clear)
        };
        let surfaces = self.rows.iter().zip(self.places()).map(surface).collect();
        let mut media = vec![Medium::air()];
        for r in &self.rows {
            media.push(medium(&r.glass)?);
        }
        System::new(surfaces, media, self.stop.min(self.rows.len() - 1))
    }

    /// Its pieces of glass, from front to back. Glass behind the last surface
    /// has no back and is no piece.
    pub fn elements(&self) -> Vec<Element> {
        let places = self.places();
        let of = |(i, both): (usize, &[Row])| {
            let [front, back] = both else { return None };
            front.has_glass().then(|| Element {
                row: i,
                place: places[i],
                thick: front.distance,
                glass: front.glass.trim().to_owned(),
                front: front.shape(),
                back: back.shape(),
                clear: [0.5 * front.diameter, 0.5 * back.diameter],
            })
        };
        self.rows.windows(2).enumerate().filter_map(of).collect()
    }
}

// Both found by our own search for the smallest spots.
const PAIR: [(f64, f64, &str); 3] = [
    (52.49, 5.0, "N-BK7"),
    (-41.45, 2.5, "F2"),
    (-231.26, 0.0, ""),
];

const TRIPLET: [(f64, f64, &str, f64); 6] = [
    (21.11, 3.0, "N-LAK22", 18.0),
    (70.83, 6.28, "", 17.0),
    (-21.06, 1.2, "N-F2", 10.4),
    (19.38, 2.35, "", 11.2),
    (36.42, 3.0, "N-LAK22", 14.2),
    (-18.28, 0.0, "", 14.8),
];

impl Element {
    /// The thickness at the rim, by the diameters of its faces.
    pub fn at_rim(&self) -> Option<f64> {
        let front = self.front.height(self.clear[0])?;
        let back = self.back.height(self.clear[1])?;
        Some(self.thick + back - front)
    }
}
