// SPDX-License-Identifier: AGPL-3.0-or-later
//! What is read of the air of a room (docs/design/air-of-rooms.md): Results and the report
//! show the same rows.

use crate::analysis::{AirFelt, AirValues};
use crate::analysis_sensors::ZERO_CELSIUS;
use crate::i18n::tr;
use crate::picture::Words;
use crate::table::{head, Cell, Table};
use crate::units::{NumberFormat, Quantity as Q};

/// The text key of each row and its value.
pub(crate) fn read(f: &NumberFormat, a: &AirValues) -> Vec<(&'static str, String)> {
    let number = |v| f.result_number(Q::Real, v);
    let percent = |part: f64| format!("{} %", number(100.0 * part));
    let mut out = Vec::new();
    if let Some(g) = a.age {
        let all = [g.mean, g.leaves, g.oldest].map(|t| f.result(Q::Time, t));
        out.push(("f_ana_air_age", all.join(" / ")));
        out.push((
            "f_ana_air_changes_in",
            format!("{} / {}", f.result(Q::Time, g.changes_in), percent(g.worth)),
        ));
    }
    out.extend(a.wettest.map(|w| ("f_ana_air_wettest", percent(w))));
    // g/h.
    out.extend((a.dew).map(|d| ("f_ana_air_dew", format!("{} g/h", number(3.6e6 * d)))));
    out.extend(a.poor.map(|p| ("f_ana_air_poor", percent(p))));
    out
}

/// How people feel at each height.
pub(crate) fn felt(words: &Words, a: &AirValues) -> Table {
    let (lang, f) = (words.lang, words.format);
    let named = |key| tr(lang, key).to_owned();
    let row = |v: &AirFelt| {
        let real = |x: f64| Cell::of(f, Q::Real, x);
        vec![
            real(v.height),
            Cell::of(f, Q::Temperature, v.air + ZERO_CELSIUS),
            real(v.speed),
            real(100.0 * v.humidity),
            real(v.vote),
            real(v.dissatisfied),
            v.draught.map_or_else(|| Cell::text(""), real),
        ]
    };
    Table {
        heads: vec![
            named("ana_col_air_height"),
            head(tr(lang, "ana_show_temperature"), f, Q::Temperature),
            named("ana_col_air_speed"),
            named("ana_col_air_humidity"),
            named("ana_col_air_vote"),
            named("ana_col_air_dissatisfied"),
            named("ana_col_air_draught"),
        ],
        rows: a.felt.iter().map(row).collect(),
    }
}
