// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the calculator says besides the reserve of each layer: how the
//! laminate gives way in the end, how it warps, and its moduli in every
//! direction.

use crate::command::{Axis, Chart, Series};
use crate::i18n::{tr, Lang};
use crate::table::{Cell, Table};
use crate::units::{NumberFormat, Quantity as Q};
use kangal_composite::failure::{ByCriterion, Criterion};
use kangal_composite::progressive::Rests;
use kangal_composite::properties::polar;
use kangal_composite::{
    CompositeError, Laminate, Loads, PlyMaterial, Response, Stack, Surroundings,
};

/// Every 5 degrees around the circle.
const DIRECTIONS: usize = 73;
/// The length on which the height of a warp is told, mm.
const REACH: f64 = 100.0;
/// Curvatures below this (1/mm) are rounding.
const FLAT: f64 = 1e-12;

fn filled(text: &str, values: &[String]) -> String {
    values
        .iter()
        .fold(text.to_owned(), |t, v| t.replacen("{}", v, 1))
}

/// First and last failure under growing loads; empty when nothing fails.
pub fn course(
    laminate: &Laminate,
    loads: &Loads,
    around: &Surroundings,
    criterion: Criterion,
    lang: Lang,
) -> Result<String, CompositeError> {
    let course = laminate.failures(loads, around, criterion, Rests::default())?;
    let (Some(first), Some(last)) = (course.first(), course.last_factor()) else {
        return Ok(String::new());
    };
    let values = [
        format!("{:.3}", first.factor),
        (first.layer + 1).to_string(),
        format!("{last:.3}"),
    ];
    Ok(filled(tr(lang, "cmp_course"), &values))
}

/// How the laminate bends when it is left alone in `around`.
pub fn warp(
    laminate: &Laminate,
    around: &Surroundings,
    f: &NumberFormat,
    lang: Lang,
) -> Result<String, CompositeError> {
    if *around == Surroundings::default() {
        return Ok(tr(lang, "cmp_warp_no_heat").to_owned());
    }
    let Response { curvature, .. } = laminate.response(&Loads::default(), around)?;
    let [x, y, twist] = curvature;
    if curvature
        .iter()
        .all(|c| c.abs() * laminate.thickness() < FLAT)
    {
        return Ok(tr(lang, "cmp_warp_flat").to_owned());
    }
    // The height of a flat arc over its chord; of the twist, that of one corner
    // of a square over the plane of the three others.
    let arc = |c: f64| f.result(Q::Length, c * REACH * REACH / 8.0);
    let values = [
        f.result(Q::Length, REACH),
        arc(x),
        arc(y),
        f.result(Q::Length, twist * REACH * REACH),
    ];
    Ok(filled(tr(lang, "cmp_warp"), &values))
}

/// Stretched and bent, over the direction.
pub fn moduli_around(
    stack: &Stack,
    materials: &[PlyMaterial],
    f: &NumberFormat,
    lang: Lang,
) -> Chart {
    // The last of the directions is the first again.
    let mut points = polar(stack, materials, DIRECTIONS - 1).unwrap_or_default();
    if let Some(first) = points.first().copied() {
        points.push(kangal_composite::PolarPoint {
            angle: 360.0,
            ..first
        });
    }
    let line = |key, of: &dyn Fn(&kangal_composite::PolarPoint) -> f64| Series {
        name: tr(lang, key).to_owned(),
        points: (points.iter())
            .map(|p| [p.angle, f.to_display(Q::Pressure, of(p))])
            .collect(),
    };
    Chart {
        x: Axis {
            title: tr(lang, "cmp_axis_direction").to_owned(),
            logarithmic: false,
        },
        y: Axis {
            title: crate::table::head(tr(lang, "cmp_axis_moduli"), f, Q::Pressure),
            logarithmic: false,
        },
        series: vec![
            line("cmp_line_stretched", &|p| p.plane.ex),
            line("cmp_line_bent", &|p| p.bending.ex),
            line("cmp_line_shear", &|p| p.plane.gxy),
        ],
    }
}

/// What every criterion says of the layer that fails first. One that lacks a
/// strength says which.
pub fn every(all: &[ByCriterion], lang: Lang) -> Table {
    let heads = [
        "cmp_col_criterion",
        "cmp_col_reserve",
        "cmp_col_layer",
        "cmp_col_mode",
        "cmp_col_judged_by",
    ];
    let row = |own: &ByCriterion| {
        let name = own.criterion.name().to_owned();
        let rest = match &own.found {
            Ok(Some((l, by))) if l.reserve.factor.is_finite() => [
                format!("{:.3}", l.reserve.factor),
                (l.layer + 1).to_string(),
                l.reserve.mode.to_string(),
                by.name().to_owned(),
            ],
            Ok(_) => ["-", "", "", ""].map(str::to_owned),
            Err(why) => {
                let why = tr(lang, "cmp_not_judged_since").replacen("{}", &why.to_string(), 1);
                ["-".to_owned(), String::new(), why, String::new()]
            }
        };
        std::iter::once(name).chain(rest).map(Cell::text).collect()
    };
    Table {
        heads: heads.map(|k| tr(lang, k).to_owned()).to_vec(),
        rows: all.iter().map(row).collect(),
    }
}

/// A box of the laminate as a beam, its 0 degrees along it; why not when its
/// walls are too thick for that.
pub fn beam(laminate: &Laminate, [wide, high]: [f64; 2], lang: Lang) -> String {
    let own = match laminate.boxed(wide, high) {
        Ok(own) => own,
        Err(why) => return why.to_string(),
    };
    let k = &own.stiffness;
    let mut values = vec![
        k[0][0],
        k[1][1],
        k[2][2],
        k[3][3],
        own.shear[0],
        own.shear[1],
    ];
    let mut text = filled(tr(lang, "cmp_box"), &written(&values));
    // Fibres askew to the beam: pulled, it twists.
    let coupled = k[0][3].abs() > 1e-6 * (k[0][0] * k[3][3]).sqrt();
    if let Some(free) = own.free().filter(|_| coupled) {
        values = free.to_vec();
        text += &filled(tr(lang, "cmp_box_free"), &written(&values));
    }
    text
}

fn written(values: &[f64]) -> Vec<String> {
    values.iter().map(|v| format!("{v:.4e}")).collect()
}
