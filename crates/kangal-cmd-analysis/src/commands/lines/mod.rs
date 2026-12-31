// SPDX-License-Identifier: AGPL-3.0-or-later
//! Lines, filters and radio links by formula (docs/design/waves.md, "Lines and
//! filters", "Links"), tables of networks ("Tables of networks"), dishes and
//! edges (docs/design/waves-on-bodies.md). None needs a study or a part.

pub mod filter;
pub mod line;
pub mod link;
pub mod network;
pub mod pieces;
mod rounding;

use crate::command::{Axis, Chart, Field, FieldValue, Request, Series};
use crate::units::{NumberFormat, Quantity};

/// Hz in a GHz.
const GIGA: f64 = 1e9;

const DIALOG: Request = Request {
    pick: None,
    point: false,
    dialog: true,
};

/// The rows of `keys` with their numbers.
fn numbers<'a>(all: &'a [(&'static str, f64)]) -> impl Iterator<Item = Field> + 'a {
    all.iter().map(|(key, v)| Field {
        key: *key,
        value: FieldValue::Number(*v),
    })
}

/// A chart in the units of the user.
fn chart(
    f: &NumberFormat,
    [x, y]: [(&str, Quantity); 2],
    lines: Vec<(&str, Vec<[f64; 2]>)>,
) -> Chart {
    let axis = |(name, q): (&str, Quantity)| Axis {
        title: crate::table::head(name, f, q),
        logarithmic: false,
    };
    let shown = |p: [f64; 2]| [f.to_display(x.1, p[0]), f.to_display(y.1, p[1])];
    let series = lines.into_iter().map(|(name, points)| Series {
        name: name.to_owned(),
        points: points.into_iter().map(shown).collect(),
    });
    Chart {
        x: axis(x),
        y: axis(y),
        series: series.collect(),
    }
}
