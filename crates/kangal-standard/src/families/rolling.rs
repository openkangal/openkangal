// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the rolling bearings have in common.

use crate::family::About;
use crate::material::STEEL;
use crate::part::{Data, Dimension, Seat};

/// Designation, bore, outside and width of a bearing for a shaft of `d`.
pub fn bearing_data(about: &About, size: &str, [d, outside, width]: [f64; 3]) -> Data {
    let name = format!("{} {} - {size}", about.name, about.standard);
    let mut data = Data::new(name, STEEL, Seat::on(d));
    data.dimensions = vec![
        Dimension::new("d", "Bore", d),
        Dimension::new("D", "Outer diameter", outside),
        Dimension::new("B", "Width", width),
    ];
    data
}
