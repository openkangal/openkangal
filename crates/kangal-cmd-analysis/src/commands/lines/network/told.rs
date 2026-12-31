// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a table of ports says, as rows.

use crate::i18n::{tr, Lang};
use crate::table::{Cell, Table};
use crate::units::{NumberFormat, Quantity as Q};
use kangal_waves::filters::{Branch, Element};
use kangal_waves::networks::{
    best_over_band, fit, in_two_parts, largest_out, resampled, Transistor, TwoParts,
};
use kangal_waves::touchstone::Table as Ports;
use kangal_waves::{c64, decibel, Matrix, LIGHT};

/// Hz.
const GIGA: f64 = 1e9;
/// Noise of a file with six digits.
const SILENT: f64 = 1e-6;
/// Sum of poles: how near it comes, and how many are tried.
const NEAR: f64 = 1e-3;
const POLES: usize = 24;
/// Ports and samples that are fitted while a window waits.
const PORTS: usize = 4;
const SAMPLES: usize = 200;

pub(super) struct Asked {
    pub(super) port: usize,
    /// Hz.
    pub(super) hertz: f64,
    pub(super) band: f64,
}

/// `S21`.
pub(super) fn entry(i: usize, j: usize, ports: usize) -> String {
    match ports {
        0..=9 => format!("S{}{}", i + 1, j + 1),
        _ => format!("S{},{}", i + 1, j + 1),
    }
}

fn two(rows: Vec<(String, String)>, lang: Lang) -> Table {
    let heads = ["ana_col_line_what", "ana_col_line_value"];
    let row = |(name, value): (String, String)| vec![Cell::text(name), Cell::text(value)];
    Table {
        heads: heads.map(|k| tr(lang, k).to_owned()).into(),
        rows: rows.into_iter().map(row).collect(),
    }
}

fn at(t: &Ports, hertz: f64) -> Option<Matrix> {
    let mut read = resampled(t, &[hertz])?;
    Some(read.points.pop()?.1)
}

fn turned(v: c64, f: &NumberFormat) -> String {
    format!("{:.4}, {}", v.norm(), f.result(Q::Angle, v.arg()))
}

fn ohm(z: c64, f: &NumberFormat) -> String {
    let sign = if z.im < 0.0 { "-" } else { "+" };
    let (re, im) = (
        f.result_number(Q::Resistance, z.re),
        f.result_number(Q::Resistance, z.im.abs()),
    );
    format!("{re} {sign} {im}j{}", f.result_suffix(Q::Resistance))
}

/// All entries at one frequency, and what each port looks like.
pub(super) fn at_one(t: &Ports, asked: &Asked, lang: Lang, f: &NumberFormat) -> Table {
    let Some(s) = at(t, asked.hertz) else {
        let why = tr(lang, "ana_network_outside").to_owned();
        return two(vec![(why, String::new())], lang);
    };
    let n = s.size;
    let mut rows = Vec::new();
    for (i, j) in (0..n).flat_map(|i| (0..n).map(move |j| (i, j))) {
        let v = s.at(i, j);
        let level = f.result(Q::Level, decibel(v));
        rows.push((entry(i, j, n), format!("{}; {level}", turned(v, f))));
    }
    for i in 0..n {
        let name = tr(lang, "ana_network_looks_like").replace("{}", &(i + 1).to_string());
        rows.push((name, ohm(impedance(s.at(i, i), t.resistance), f)));
    }
    two(rows, lang)
}

fn impedance(echo: c64, refer: f64) -> c64 {
    let one = c64::new(1.0, 0.0);
    (one + echo) / (one - echo) * refer
}

/// The impedance over the place, mm, from port `port` on.
pub(super) fn along(
    t: &Ports,
    port: usize,
    permittivity: f64,
    lang: Lang,
    f: &NumberFormat,
) -> Option<(Table, Vec<[f64; 2]>)> {
    if !(permittivity >= 1.0) {
        return None;
    }
    let seen = kangal_waves::networks::along(t, port)?;
    // There and back.
    let speed = 0.5 * LIGHT / permittivity.sqrt();
    let line: Vec<[f64; 2]> = seen.points.iter().map(|p| [speed * p[0], p[1]]).collect();
    let most = |a: &&[f64; 2], b: &&[f64; 2]| a[1].total_cmp(&b[1]);
    let place = |p: &[f64; 2]| {
        let (z, x) = (f.result(Q::Resistance, p[1]), f.result(Q::Length, p[0]));
        tr(lang, "ana_network_at_place")
            .replacen("{}", &z, 1)
            .replacen("{}", &x, 1)
    };
    let name = |k: &str| tr(lang, k).to_owned();
    let rows = vec![
        (
            name("ana_network_highest"),
            place(line.iter().max_by(most)?),
        ),
        (name("ana_network_lowest"), place(line.iter().min_by(most)?)),
        (
            name("ana_network_melts"),
            f.result(Q::Length, speed * seen.melts),
        ),
        (name("ana_line_mind"), name("ana_network_behind_first")),
    ];
    Some((two(rows, lang), line))
}

fn part(b: &Branch, lang: Lang, f: &NumberFormat) -> String {
    let (what, value) = match b.element {
        Element::Coil(l) => ("ana_filter_coil", f.result(Q::Inductance, 1e3 * l)),
        Element::Capacitor(c) => ("ana_filter_capacitor", f.result(Q::Capacitance, 1e12 * c)),
        // Two parts are single ones.
        _ => ("ana_filter_in_series", String::new()),
    };
    let place = if b.across {
        "ana_filter_across"
    } else {
        "ana_filter_along"
    };
    format!("{} {value} {}", tr(lang, what), tr(lang, place))
}

fn ways(all: &[TwoParts], lang: Lang, f: &NumberFormat) -> Vec<(String, String)> {
    let row = |(i, t): (usize, &TwoParts)| {
        let name = tr(lang, "ana_network_way").replace("{}", &(i + 1).to_string());
        let parts = [&t.first, &t.second].map(|b| part(b, lang, f));
        (name, parts.join(", "))
    };
    all.iter().enumerate().map(row).collect()
}

/// Of a part with two ports whether it is steady and its best ends; of any
/// port the two parts that match it.
pub(super) fn ends(t: &Ports, asked: &Asked, lang: Lang, f: &NumberFormat) -> Option<Table> {
    let s = at(t, asked.hertz)?;
    if asked.port >= s.size {
        return None;
    }
    let name = |k: &str| tr(lang, k).to_owned();
    let mut rows = Vec::new();
    let mut echo = s.at(asked.port, asked.port);
    if let Some(own) = Transistor::of(&s) {
        rows.push((name("ana_network_mu"), format!("{:.4}", own.mu())));
        let k = own.k();
        if k.is_finite() {
            rows.push((name("ana_network_k"), format!("{k:.4}")));
        }
        for (key, circle) in [
            ("ana_network_load_circle", own.at_load()),
            ("ana_network_source_circle", own.at_source()),
        ] {
            if let Some(c) = circle.filter(|_| own.mu() <= 1.0) {
                let text = tr(lang, "ana_network_circle")
                    .replacen("{}", &turned(c.middle, f), 1)
                    .replacen("{}", &format!("{:.4}", c.radius), 1);
                rows.push((name(key), text));
            }
        }
        match own.best() {
            Some(m) => {
                let gain = f.result(Q::Level, 10.0 * m.gain.log10());
                rows.push((name("ana_network_gain"), gain));
                rows.push((name("ana_network_best_source"), turned(m.source, f)));
                rows.push((name("ana_network_best_load"), turned(m.load, f)));
                // What the port shows with the best end at the other side.
                echo = [m.source, m.load][asked.port].conj();
            }
            None => rows.push((name("ana_network_gain"), name("ana_network_no_end"))),
        }
    }
    let z = impedance(echo, t.resistance);
    rows.push((name("ana_network_seen"), ohm(z, f)));
    let all = in_two_parts(z, t.resistance, asked.hertz);
    if all.is_empty() {
        rows.push((name("ana_network_match"), name("ana_network_no_match")));
    }
    rows.extend(ways(&all, lang, f));
    // Its store of energy beside its resistance, as at this frequency.
    let y = c64::new(1.0, 0.0) / z;
    let time = y.im.abs() / (std::f64::consts::TAU * asked.hertz * y.re);
    if asked.band > 0.0 && time > 0.0 && time.is_finite() && z.re > 0.0 {
        let least = 20.0 * best_over_band(time, asked.band).max(1e-10).log10();
        rows.push((name("ana_network_limit"), f.result(Q::Level, least)));
    }
    Some(two(rows, lang))
}

/// Whether a table can be that of a real part.
pub(super) fn trust(t: &Ports, lang: Lang, f: &NumberFormat) -> Table {
    let name = |k: &str| tr(lang, k).to_owned();
    let hertz = |v: f64| f.result(Q::WaveFrequency, v / GIGA);
    let mut rows = Vec::new();
    let each = t.points.iter().map(|(at, s)| (*at, largest_out(s)));
    if let Some((at, most)) = each.max_by(|a, b| a.1.total_cmp(&b.1)) {
        let text = match most > 1.0 + SILENT {
            true => tr(lang, "ana_network_sends_more")
                .replacen("{}", &format!("{:.3}", 100.0 * most * most), 1)
                .replacen("{}", &hertz(at), 1),
            false => name("ana_network_sends_less"),
        };
        rows.push((name("ana_network_energy"), text));
    }
    let two_way = t.points.iter().map(|(_, s)| {
        let back = Matrix::of(s.size, |i, j| s.at(j, i));
        s.off(&back)
    });
    let off = two_way.fold(0.0, kangal_field::larger);
    rows.push((
        name("ana_network_two_way"),
        match off < 1e-3 {
            true => name("ana_network_both_ways"),
            false => tr(lang, "ana_network_one_way").replace("{}", &format!("{off:.3}")),
        },
    ));
    let is_small = t.points.first().is_some_and(|p| p.1.size <= PORTS);
    let every = t.points.len().div_ceil(SAMPLES).max(1);
    let some: Vec<(f64, Matrix)> = t.points.iter().step_by(every).cloned().collect();
    let made = is_small.then(|| fit(&some, NEAR, POLES)).flatten();
    let Some(made) = made else {
        let text = name("ana_network_not_tried");
        rows.push((name("ana_network_in_time"), text));
        return two(rows, lang);
    };
    let text = match made.rest <= 10.0 * NEAR {
        true => "ana_network_after_cause",
        false => "ana_network_before_cause",
    };
    let text = tr(lang, text)
        .replacen("{}", &made.order.to_string(), 1)
        .replacen("{}", &format!("{:.2}", 100.0 * made.rest), 1);
    rows.push((name("ana_network_in_time"), text));
    if made.rest <= 10.0 * NEAR {
        let text = match made.loudest {
            Some((at, _)) if at.is_infinite() => name("ana_network_model_far"),
            Some((at, most)) => tr(lang, "ana_network_model_more")
                .replacen("{}", &format!("{:.3}", 100.0 * most * most), 1)
                .replacen("{}", &hertz(at), 1),
            None => name("ana_network_model_less"),
        };
        rows.push((name("ana_network_between"), text));
    }
    two(rows, lang)
}
