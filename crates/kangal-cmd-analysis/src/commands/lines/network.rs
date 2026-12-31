// SPDX-License-Identifier: AGPL-3.0-or-later
//! Network Tables: files of scattering parameters read, referred to another
//! resistance, put one behind the other, freed of what stands before and behind
//! a part, closed, joined and mended, and what they say of a part.

mod told;

use super::{chart, numbers, DIALOG, GIGA};
use crate::command::{Chart, Command, Cx, Field, FieldValue, FileRequest, Flow, ListRow, Request};
use crate::i18n::{tr, Lang};
use crate::table::{text_row, Table};
use crate::units::Quantity as Q;
use kangal_waves::networks::{chained, closed, held, joined, looped, referred, taken_out};
use kangal_waves::touchstone::{self, Table as Ports};
use kangal_waves::{c64, decibel, Matrix};

const FILES: [&str; 3] = [
    "f_ana_network_first",
    "f_ana_network_second",
    "f_ana_network_third",
];
const LOADED: &str = "f_ana_network_loaded";
const DO: &str = "f_ana_network_do";
const REFER: &str = "f_ana_network_refer";
const PORT: &str = "f_ana_network_port";
const OTHER: &str = "f_ana_network_other_port";
const END: &str = "f_ana_network_end";
const SHOWN: &str = "f_ana_network_shown";
const FROM_PORT: &str = "f_ana_network_from_port";
const SPEED: &str = "f_ana_network_permittivity";
const AT: &str = "f_ana_network_at";
const BAND: &str = "f_ana_network_band";
const RESULTS: &str = "f_ana_network_results";
const CHART: &str = "f_ana_network_chart";
const NOTE: &str = "f_ana_network_note";
const SAVE: &str = "f_ana_network_save";
const SAVE_TABLE: &str = "f_ana_network_save_values";

const WORKS: &[&str] = &[
    "ana_network_as_it_is",
    "ana_network_refer",
    "ana_network_chain",
    "ana_network_take_out",
    "ana_network_close",
    "ana_network_loop",
    "ana_network_join",
    "ana_network_mend",
];
const AS_IT_IS: usize = 0;
const CHANGE: usize = 1;
const CHAIN: usize = 2;
const TAKE_OUT: usize = 3;
const CLOSE: usize = 4;
const LOOP: usize = 5;
const JOIN: usize = 6;

const SHOW: &[&str] = &[
    "ana_network_levels",
    "ana_network_along",
    "ana_network_ends",
    "ana_network_trust",
];
const LEVELS: usize = 0;
const ALONG: usize = 1;
const ENDS: usize = 2;
/// Curves at most: of four ports.
const CURVES: usize = 16;
/// Of a fixture that hides more than this, no part can be read.
const HIDES: f64 = 1e3;

pub struct NetworkTables {
    files: [Option<(String, Ports)>; 3],
    /// Ports by the ending of the file chosen last, and its name.
    named: (Option<usize>, String),
    work: usize,
    refer: f64,
    port: i64,
    other: i64,
    /// ohm behind the closed port; 0: a short.
    end: f64,
    shown: usize,
    from: i64,
    permittivity: f64,
    /// GHz.
    at: f64,
    band: f64,
    made: Option<Ports>,
    table: Table,
    chart: Chart,
    note: &'static str,
}

impl Default for NetworkTables {
    fn default() -> Self {
        NetworkTables {
            files: [None, None, None],
            named: (None, String::new()),
            work: AS_IT_IS,
            refer: 75.0,
            port: 1,
            other: 2,
            end: 50.0,
            shown: LEVELS,
            from: 1,
            permittivity: 1.0,
            at: 1.0,
            band: 0.1,
            made: None,
            table: Table::default(),
            chart: Chart::default(),
            note: "",
        }
    }
}

/// The number of ports in the ending `.s2p`.
fn ports_of(location: &str) -> Option<usize> {
    let ending = location.rsplit('.').next()?.to_ascii_lowercase();
    let number = ending.strip_prefix('s')?.strip_suffix('p')?;
    number.parse().ok().filter(|n| (1..=99).contains(n))
}

fn name_of(location: &str) -> String {
    let name = location.rsplit(['/', '\\']).next().unwrap_or("");
    name.to_owned()
}

fn index(port: i64) -> usize {
    usize::try_from(port - 1).unwrap_or(usize::MAX)
}

fn size_of(t: &Ports) -> usize {
    t.points.first().map_or(0, |p| p.1.size)
}

/// A table with each of its points changed.
fn each(t: &Ports, of: impl Fn(&Matrix) -> Option<Matrix>) -> Option<Ports> {
    let points = t.points.iter().map(|(f, s)| Some((*f, of(s)?)));
    Some(Ports {
        resistance: t.resistance,
        points: points.collect::<Option<_>>()?,
    })
}

impl NetworkTables {
    fn file(&self, n: usize) -> Option<&Ports> {
        self.files[n].as_ref().map(|f| &f.1)
    }

    /// Which files the work takes.
    fn takes(&self) -> usize {
        match self.work {
            CHAIN | TAKE_OUT => 3,
            JOIN => 2,
            _ => 1,
        }
    }

    /// The table that comes out, or why there is none; and what is to be
    /// minded.
    fn work(&self) -> Result<(Ports, &'static str), &'static str> {
        const NONE: &str = "ana_network_no_file";
        const NOT_TWO: &str = "ana_network_not_two";
        const PORTS: &str = "ana_network_no_port";
        const APART: &str = "ana_network_no_common";
        let first = self.file(0).ok_or(NONE)?;
        let n = size_of(first);
        let is_two = |t: &Ports| size_of(t) == 2;
        let (port, other) = (index(self.port), index(self.other));
        let made = match self.work {
            CHANGE => {
                let (from, to) = (vec![first.resistance; n], vec![self.refer; n]);
                let out = each(first, |s| referred(s, &from, &to));
                let mut out = out.ok_or("ana_network_no_refer")?;
                out.resistance = self.refer;
                out
            }
            CHAIN => {
                let more: Vec<&Ports> = (1..3).filter_map(|i| self.file(i)).collect();
                if more.is_empty() {
                    return Err("ana_network_second_missing");
                }
                if !is_two(first) || !more.iter().all(|t| is_two(t)) {
                    return Err(NOT_TWO);
                }
                let mut out = first.clone();
                for t in more {
                    out = chained(&out, t).ok_or(APART)?;
                }
                out
            }
            TAKE_OUT => {
                let before = self.file(1).ok_or("ana_network_second_missing")?;
                // The same one the other way round when no third is given.
                let mirrored = || {
                    each(before, |s| {
                        Some(Matrix::of(s.size, |i, j| {
                            s.at(s.size - 1 - i, s.size - 1 - j)
                        }))
                    })
                };
                let behind = match self.file(2) {
                    Some(t) => t.clone(),
                    None => mirrored().ok_or(NOT_TWO)?,
                };
                if ![first, before, &behind].iter().all(|t| is_two(t)) {
                    return Err(NOT_TWO);
                }
                let taken = taken_out(before, first, &behind).ok_or(APART)?;
                if taken.worst > HIDES {
                    return Ok((taken.table, "ana_network_hides"));
                }
                taken.table
            }
            CLOSE => {
                let r = first.resistance;
                let echo = c64::new((self.end - r) / (self.end + r), 0.0);
                if n < 2 || port >= n || self.end < 0.0 {
                    return Err(PORTS);
                }
                each(first, |s| closed(s, port, echo)).ok_or("ana_network_rings")?
            }
            LOOP => {
                if n < 3 || port >= n || other >= n || port == other {
                    return Err(PORTS);
                }
                each(first, |s| looped(s, port, other)).ok_or("ana_network_rings")?
            }
            JOIN => {
                let second = self.file(1).ok_or("ana_network_second_missing")?;
                let m = size_of(second);
                if port >= n || other >= m || n + m < 3 {
                    return Err(PORTS);
                }
                joined(first, port, second, other).ok_or(APART)?
            }
            AS_IT_IS => first.clone(),
            _ => each(first, |s| Some(held(s, 1.0))).ok_or(NONE)?,
        };
        Ok((made, ""))
    }

    fn update(&mut self, cx: &Cx) {
        let (lang, f) = (cx.options.language, cx.options.reading_format());
        self.table = Table::default();
        self.chart = Chart::default();
        self.made = None;
        let made = match self.work() {
            Ok((made, note)) => {
                self.note = note;
                made
            }
            Err(why) => {
                self.note = why;
                return;
            }
        };
        let port = index(self.from);
        let asked = told::Asked {
            port,
            hertz: GIGA * self.at,
            band: GIGA * self.band,
        };
        match self.shown {
            ALONG => match told::along(&made, port, self.permittivity, lang, &f) {
                Some((table, line)) => {
                    let heads = [
                        (tr(lang, "ana_network_place"), Q::Length),
                        (tr(lang, "ana_line_impedance"), Q::Resistance),
                    ];
                    self.table = table;
                    let line = (tr(lang, "ana_line_impedance"), line);
                    self.chart = chart(&f, heads, vec![line]);
                }
                None => self.note = "ana_network_no_along",
            },
            ENDS => match told::ends(&made, &asked, lang, &f) {
                Some(table) => self.table = table,
                None => self.note = "ana_network_no_ends",
            },
            LEVELS => self.table = told::at_one(&made, &asked, lang, &f),
            _ => self.table = told::trust(&made, lang, &f),
        }
        if self.shown != ALONG {
            let n = size_of(&made);
            let pairs = (0..n).flat_map(|j| (0..n).map(move |i| (i, j)));
            let lines: Vec<(String, Vec<[f64; 2]>)> = pairs
                .take(CURVES)
                .map(|(i, j)| {
                    let of = |p: &(f64, Matrix)| [p.0 / GIGA, decibel(p.1.at(i, j))];
                    let name = told::entry(i, j, n);
                    (name, made.points.iter().map(of).collect())
                })
                .collect();
            let heads = [
                (tr(lang, "ana_col_filter_frequency"), Q::WaveFrequency),
                (tr(lang, "ana_col_filter_level"), Q::Level),
            ];
            let lines = lines.iter().map(|(n, l)| (n.as_str(), l.clone()));
            self.chart = chart(&f, heads, lines.collect());
        }
        self.made = Some(made);
    }

    fn at(&mut self, key: &str) -> Option<&mut f64> {
        Some(match key {
            REFER => &mut self.refer,
            END => &mut self.end,
            SPEED => &mut self.permittivity,
            AT => &mut self.at,
            BAND => &mut self.band,
            _ => return None,
        })
    }
}

impl Command for NetworkTables {
    fn id(&self) -> &'static str {
        "ana_network"
    }

    fn prompt(&self) -> &'static str {
        "prompt_ana_network"
    }

    fn request(&self) -> Request {
        DIALOG
    }

    fn begin(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        self.update(cx);
        Ok(Flow::Continue)
    }

    fn sync(&mut self, cx: &mut Cx) {
        self.update(cx);
    }

    fn fields(&self) -> Vec<Field> {
        let row = |key, value| Field { key, value };
        let choice = |options, selected| FieldValue::Choice { options, selected };
        let button = |enabled| FieldValue::Button { enabled };
        let port = |value| FieldValue::Integer {
            value,
            min: 1,
            max: 99,
        };
        let list = |rows| FieldValue::List {
            rows,
            selected: None,
        };
        let mut out = vec![row(DO, choice(WORKS, self.work))];
        out.extend(FILES[..self.takes()].iter().map(|k| row(*k, button(true))));
        let loaded = self.files.iter().flatten().count();
        if loaded > 0 {
            out.push(row(LOADED, list(self.files.len())));
        }
        match self.work {
            CHANGE => out.extend(numbers(&[(REFER, self.refer)])),
            CLOSE => {
                out.push(row(PORT, port(self.port)));
                out.extend(numbers(&[(END, self.end)]));
            }
            LOOP | JOIN => {
                out.push(row(PORT, port(self.port)));
                out.push(row(OTHER, port(self.other)));
            }
            _ => {}
        }
        if self.made.is_some() || self.note.is_empty() {
            out.push(row(SHOWN, choice(SHOW, self.shown)));
        }
        if self.made.is_some() {
            if self.shown == ALONG || self.shown == ENDS {
                out.push(row(FROM_PORT, port(self.from)));
            }
            match self.shown {
                ALONG => out.extend(numbers(&[(SPEED, self.permittivity)])),
                LEVELS => out.extend(numbers(&[(AT, self.at)])),
                ENDS => out.extend(numbers(&[(AT, self.at), (BAND, self.band)])),
                _ => {}
            }
        }
        if !self.note.is_empty() {
            out.push(row(NOTE, FieldValue::Info(self.note)));
        }
        if self.made.is_some() {
            out.push(row(RESULTS, list(self.table.rows.len())));
            out.push(row(CHART, FieldValue::Chart));
            out.push(row(SAVE, button(true)));
            out.push(row(SAVE_TABLE, button(!self.table.rows.is_empty())));
        }
        out
    }

    fn field_quantity(&self, key: &str) -> Option<Q> {
        match key {
            AT | BAND => Some(Q::WaveFrequency),
            REFER | END => Some(Q::Resistance),
            _ => None,
        }
    }

    fn rows(&self, key: &str) -> Vec<ListRow> {
        if key != LOADED {
            return self.table.list();
        }
        let of = |file: &Option<(String, Ports)>| match file {
            Some((name, t)) => {
                let ends = |p: Option<&(f64, Matrix)>| p.map_or(0.0, |p| p.0 / GIGA);
                format!(
                    "{name}\t{}\t{:.4} - {:.4}\t{}",
                    size_of(t),
                    ends(t.points.first()),
                    ends(t.points.last()),
                    t.points.len()
                )
            }
            None => "-\t-\t-\t-".to_owned(),
        };
        self.files.iter().map(|f| text_row(of(f))).collect()
    }

    fn list_columns(&self, key: &str, lang: Lang) -> Vec<String> {
        if key != LOADED {
            return self.table.heads.clone();
        }
        let heads = [
            "ana_col_network_file",
            "ana_col_network_ports",
            "ana_col_network_range",
            "ana_col_network_points",
        ];
        heads.map(|k| tr(lang, k).to_owned()).into()
    }

    fn chart(&self, _key: &str) -> Chart {
        self.chart.clone()
    }

    fn file_chosen(&mut self, _key: &str, location: &str) {
        self.named = (ports_of(location), name_of(location));
    }

    /// The text of a file, chosen or pasted.
    fn set_text(&mut self, cx: &mut Cx, key: &str, text: &str) -> Result<(), &'static str> {
        let Some(n) = FILES.iter().position(|k| *k == key) else {
            return Ok(());
        };
        let (ports, name) = std::mem::take(&mut self.named);
        let read = match ports {
            Some(n) => touchstone::read(text, n),
            None => touchstone::read_unnamed(text),
        };
        let table = read.map_err(|why| {
            log::warn!(target: "kangal_core::analysis", "a table of ports is not read: {why}");
            "err_ana_network_file"
        })?;
        let rises = table.points.windows(2).all(|w| w[0].0 < w[1].0);
        if !rises {
            return Err("err_ana_network_file");
        }
        let name = if name.is_empty() {
            format!("{}", n + 1)
        } else {
            name
        };
        if n == 0 {
            let middle = table.points[table.points.len() / 2].0;
            self.at = middle / GIGA;
        }
        self.files[n] = Some((name, table));
        self.update(cx);
        Ok(())
    }

    fn set_field_in(&mut self, cx: &mut Cx, key: &str, value: FieldValue) {
        match (key, value) {
            (DO, FieldValue::Choice { selected, .. }) => {
                self.work = selected.min(WORKS.len() - 1);
            }
            (SHOWN, FieldValue::Choice { selected, .. }) => {
                self.shown = selected.min(SHOW.len() - 1);
            }
            (PORT, FieldValue::Integer { value, .. }) => self.port = value.clamp(1, 99),
            (OTHER, FieldValue::Integer { value, .. }) => self.other = value.clamp(1, 99),
            (FROM_PORT, FieldValue::Integer { value, .. }) => self.from = value.clamp(1, 99),
            (_, FieldValue::Number(v)) if v.is_finite() => {
                if let Some(own) = self.at(key) {
                    *own = v;
                }
            }
            _ => {}
        }
        self.update(cx);
    }

    fn press(&mut self, cx: &mut Cx, key: &str) -> Result<Flow, &'static str> {
        if let Some(field) = FILES.iter().find(|k| **k == key) {
            cx.file_request = Some(FileRequest::Text {
                field: *field,
                extensions: &[
                    "s1p", "s2p", "s3p", "s4p", "s5p", "s6p", "s8p", "snp", "txt",
                ],
            });
        }
        match (key, &self.made) {
            (SAVE, Some(made)) => {
                let extension = match size_of(made) {
                    1 => "s1p",
                    2 => "s2p",
                    3 => "s3p",
                    4 => "s4p",
                    _ => "snp",
                };
                cx.file_request = Some(FileRequest::Export {
                    name: "network".into(),
                    extension,
                    bytes: touchstone::write_table(made).into_bytes(),
                });
            }
            (SAVE_TABLE, _) => cx.file_request = Some(self.table.save("network")),
            _ => {}
        }
        Ok(Flow::Continue)
    }

    fn ok(&mut self, _cx: &mut Cx) -> Result<Flow, &'static str> {
        Ok(Flow::Finish)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kangal_waves::networks::line;

    #[test]
    fn the_ending_of_a_file_says_its_ports() {
        assert_eq!(ports_of("C:/a.b/filter.S2P"), Some(2));
        assert_eq!(ports_of("x.s12p"), Some(12));
        assert_eq!(ports_of("table.txt"), None);
        assert_eq!(name_of("C:\\a\\filter.s2p"), "filter.s2p");
    }

    fn table(own: f64, delay: f64) -> (String, Ports) {
        let points = (1..=20).map(|i| {
            let f = 1e8 * f64::from(i);
            (f, line(own, std::f64::consts::TAU * f * delay, 50.0))
        });
        let points = points.collect();
        let table = Ports {
            resistance: 50.0,
            points,
        };
        ("a".into(), table)
    }

    /// What was put one behind the other comes apart again.
    #[test]
    fn a_part_is_freed_of_its_fixtures() {
        let (fixture, part) = (table(60.0, 1e-10), table(80.0, 2e-10));
        let mut own = NetworkTables {
            files: [
                Some(fixture.clone()),
                Some(part.clone()),
                Some(fixture.clone()),
            ],
            work: CHAIN,
            ..NetworkTables::default()
        };
        let (whole, note) = own.work().unwrap();
        assert_eq!(note, "");
        own.files = [Some(("w".into(), whole)), Some(fixture), None];
        own.work = TAKE_OUT;
        let (found, note) = own.work().unwrap();
        assert_eq!(note, "");
        for (a, b) in found.points.iter().zip(&part.1.points) {
            assert!(a.1.off(&b.1) < 1e-9);
        }
        own.files[1] = None;
        assert_eq!(own.work().unwrap_err(), "ana_network_second_missing");
    }

    #[test]
    fn every_work_gives_a_table_or_a_reason() {
        let mut own = NetworkTables::default();
        assert_eq!(own.work().unwrap_err(), "ana_network_no_file");
        own.files = [Some(table(60.0, 1e-10)), Some(table(80.0, 1e-10)), None];
        for work in 0..WORKS.len() {
            own.work = work;
            match own.work() {
                Ok((t, _)) => assert!(size_of(&t) >= 1),
                Err(why) => assert!(work == LOOP && why == "ana_network_no_port"),
            }
        }
    }
}
