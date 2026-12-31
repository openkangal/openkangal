// SPDX-License-Identifier: AGPL-3.0-or-later
//! A flat drawing (DXF or SVG) as the curves of a sketch
//! (docs/design/drawn-files.md): lines, arcs, circles, ellipses and splines
//! as what they are, not as chains of short lines. The numbers stay those of
//! the file; [`Drawn::unit`] says what one of them is worth.

mod curves;
mod join;
mod svg;
mod svg_path;
mod xml;

pub use curves::{conic_piece, sketch_spline};
pub use join::{join, scaled, tidy, Joint};

use crate::export::dxf_import::{self, DxfError};
use kangal_kernel::profile::Curve2;

/// The file name endings of drawings a sketch takes.
pub const EXTENSIONS: &[&str] = &["dxf", "svg"];

/// The most curves a sketch takes from a file.
pub const MOST_CURVES: usize = 10_000;

/// Millimetres of a CSS pixel: 96 are an inch.
pub const PIXEL: f64 = 25.4 / 96.0;

/// One curve of a drawing.
#[derive(Clone, Debug, PartialEq)]
pub struct Line2 {
    pub curve: Curve2,
    /// Drawn dashed or as a centre line: a help line, not an outline.
    pub help: bool,
}

/// What one unit of the file is, in millimetres.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Unit {
    /// The file says so.
    Stated(f64),
    /// The file is silent; what such a file usually means.
    Guessed(f64),
}

impl Unit {
    pub fn mm(self) -> f64 {
        match self {
            Unit::Stated(mm) | Unit::Guessed(mm) => mm,
        }
    }
}

/// The curves of a drawing, in the units of the file, y up.
#[derive(Clone, Debug, PartialEq)]
pub struct Drawn {
    pub lines: Vec<Line2>,
    pub unit: Unit,
    /// Kinds of thing not read, with how many there were.
    pub skipped: Vec<(String, usize)>,
}

/// Why a drawing could not be read: an i18n key and what it is about.
pub type DrawnError = super::ImportError;

/// Does the file name say a drawing a sketch takes?
pub fn is_drawn(name: &str) -> bool {
    name.rsplit_once('.')
        .is_some_and(|(_, e)| EXTENSIONS.contains(&e.to_ascii_lowercase().as_str()))
}

/// Is it an SVG file, by its name?
pub fn is_svg(name: &str) -> bool {
    name.to_ascii_lowercase().ends_with(".svg")
}

/// Reads the drawing `name` from its bytes.
pub fn read(name: &str, bytes: &[u8]) -> Result<Drawn, DrawnError> {
    let file = name.rsplit(['/', '\\']).next().unwrap_or(name);
    let mut drawn = if is_svg(name) {
        svg::read(&super::legacy::text(bytes)).map_err(|key| DrawnError::new(key, file.into()))?
    } else {
        dxf_import::read_curves(bytes).map_err(|e| match e {
            DxfError::TooMuch => DrawnError::new("err_di_many", file.into()),
            e => DrawnError::new("err_drw_dxf_read", format!("{file}: {e}")),
        })?
    };
    tidy(&mut drawn.lines);
    if drawn.lines.is_empty() {
        return Err(DrawnError::new("err_di_empty", file.into()));
    }
    if drawn.lines.len() > MOST_CURVES {
        let n = drawn.lines.len();
        return Err(DrawnError::new("err_di_many", format!("{file}: {n}")));
    }
    Ok(drawn)
}

#[cfg(test)]
mod tests;
