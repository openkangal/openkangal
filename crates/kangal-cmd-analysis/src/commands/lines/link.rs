// SPDX-License-Identifier: AGPL-3.0-or-later
//! Radio Link: how much of a radio wave arrives, by simple laws, and the field
//! at a distance.

use super::{chart, numbers, DIALOG, GIGA};
use crate::command::{Chart, Command, Cx, Field, FieldValue, Flow, ListRow, Request};
use crate::i18n::{tr, Lang};
use crate::table::{Cell, Table};
use crate::units::{NumberFormat, Quantity as Q};
use kangal_waves::links::{field, Around, Path};

const KIND: &str = "f_ana_link_kind";
const AROUND: &str = "f_ana_link_around";
const FREQUENCY: &str = "f_ana_link_frequency";
const WAY: &str = "f_ana_link_way";
const POWER: &str = "f_ana_link_power";
const GAIN_OUT: &str = "f_ana_link_gain_out";
const GAIN_IN: &str = "f_ana_link_gain_in";
const NEEDS: &str = "f_ana_link_needs";
const STATION: &str = "f_ana_link_station";
const OTHER: &str = "f_ana_link_other";
const GROWS: &str = "f_ana_link_grows";
const FLOORS: &str = "f_ana_link_floors";
const RESULTS: &str = "f_ana_link_results";
const CHART: &str = "f_ana_link_chart";
const NOTE: &str = "f_ana_link_note";
const SOURCE: &str = "f_ana_link_source";
const SAVE: &str = "f_ana_link_save";

const KINDS: &[&str] = &[
    "ana_link_free",
    "ana_link_ground",
    "ana_link_town",
    "ana_link_inside",
];
const FREE: usize = 0;
const GROUND: usize = 1;
const TOWN: usize = 2;
const SOURCES: [&str; 4] = [
    "ana_link_free_source",
    "ana_link_ground_source",
    "ana_link_town_source",
    "ana_link_inside_source",
];
const PLACES: &[&str] = &[
    "ana_link_small_town",
    "ana_link_large_town",
    "ana_link_suburb",
    "ana_link_open",
];
const OF_PLACE: [Around; 4] = [
    Around::SmallTown,
    Around::LargeTown,
    Around::Suburb,
    Around::Open,
];
/// Lengths are typed in mm.
const METRE: f64 = 1e3;
/// Points of the chart, over a tenth to ten times the way.
const POINTS: usize = 201;

#[derive(Clone, Copy)]
struct Asked {
    kind: usize,
    around: usize,
    /// GHz.
    frequency: f64,
    /// mm.
    way: f64,
    /// W.
    power: f64,
    /// dBi.
    gain_out: f64,
    gain_in: f64,
    /// dB over 1 mW, the least the other end can hear.
    needs: f64,
    /// Heights, mm.
    station: f64,
    other: f64,
    grows: f64,
    floors: f64,
}

impl Asked {
    fn path(&self) -> Path {
        let [station, other] = [self.station, self.other].map(|h| h / METRE);
        match self.kind {
            FREE => Path::Free,
            GROUND => Path::Ground {
                heights: [station, other],
            },
            TOWN => Path::Town {
                station,
                other,
                around: OF_PLACE[self.around],
            },
            _ => Path::Inside {
                grows: self.grows,
                floors: self.floors,
            },
        }
    }

    /// The loss, dB, over a way in mm.
    fn loss(&self, way: f64) -> Option<f64> {
        self.path().loss(GIGA * self.frequency, way / METRE)
    }

    /// dB over 1 mW, at the end of a way in mm.
    fn arrives(&self, way: f64) -> Option<f64> {
        let sent = 10.0 * (METRE * self.power).log10();
        let all = sent + self.gain_out + self.gain_in - self.loss(way)?;
        all.is_finite().then_some(all)
    }

    fn curve(&self) -> Vec<[f64; 2]> {
        let steps = (0..POINTS).map(|i| 2.0 * i as f64 / (POINTS - 1) as f64 - 1.0);
        let point = |x: f64| {
            let way = self.way * 10f64.powf(x);
            Some([way, self.arrives(way)?])
        };
        steps.filter_map(point).collect()
    }

    fn rows(&self) -> Vec<(&'static str, f64)> {
        let mut out = vec![(FREQUENCY, self.frequency), (WAY, self.way)];
        match self.kind {
            FREE => {}
            GROUND | TOWN => out.extend([(STATION, self.station), (OTHER, self.other)]),
            _ => out.extend([(GROWS, self.grows), (FLOORS, self.floors)]),
        }
        out.extend([
            (POWER, self.power),
            (GAIN_OUT, self.gain_out),
            (GAIN_IN, self.gain_in),
            (NEEDS, self.needs),
        ]);
        out
    }

    fn at(&mut self, key: &str) -> Option<&mut f64> {
        Some(match key {
            FREQUENCY => &mut self.frequency,
            WAY => &mut self.way,
            POWER => &mut self.power,
            GAIN_OUT => &mut self.gain_out,
            GAIN_IN => &mut self.gain_in,
            NEEDS => &mut self.needs,
            STATION => &mut self.station,
            OTHER => &mut self.other,
            GROWS => &mut self.grows,
            FLOORS => &mut self.floors,
            _ => return None,
        })
    }
}

pub struct RadioLink {
    asked: Asked,
    table: Table,
    chart: Chart,
    /// Why there is no result.
    note: &'static str,
}

impl Default for RadioLink {
    fn default() -> Self {
        RadioLink {
            asked: Asked {
                kind: FREE,
                around: 0,
                frequency: 2.4,
                way: 1e5,
                power: 0.1,
                gain_out: 2.15,
                gain_in: 2.15,
                needs: -80.0,
                station: 30e3,
                other: 1.5e3,
                grows: 30.0,
                floors: 0.0,
            },
            table: Table::default(),
            chart: Chart::default(),
            note: "",
        }
    }
}

impl RadioLink {
    fn update(&mut self, cx: &Cx) {
        let (lang, f) = (cx.options.language, cx.options.reading_format());
        self.table = Table::default();
        self.chart = Chart::default();
        self.note = "";
        let own = self.asked.loss(self.asked.way);
        let Some((loss, arrives)) = own.zip(self.asked.arrives(self.asked.way)) else {
            self.note = match self.asked.kind {
                TOWN => "ana_link_none_town",
                _ => "ana_link_none",
            };
            return;
        };
        self.table = self.tabled(loss, arrives, lang, &f);
        let heads = [
            (tr(lang, WAY), Q::Length),
            (tr(lang, "ana_link_arrives"), Q::Real),
        ];
        let curve = self.asked.curve();
        let ends = [curve.first(), curve.last()].into_iter().flatten();
        let least = ends.map(|p| [p[0], self.asked.needs]).collect();
        let lines = vec![
            (tr(lang, "ana_link_arrives"), curve),
            (tr(lang, NEEDS), least),
        ];
        self.chart = chart(&f, heads, lines);
        self.chart.x.logarithmic = true;
    }

    fn tabled(&self, loss: f64, arrives: f64, lang: Lang, f: &NumberFormat) -> Table {
        let a = &self.asked;
        let level = |v: f64| f.result(Q::Level, v);
        let gain = 10f64.powf(0.1 * a.gain_out);
        let mut rows = vec![
            ("ana_link_loss", level(loss)),
            ("ana_link_arrives", f.result(Q::Real, arrives)),
            ("ana_link_spare", level(arrives - a.needs)),
        ];
        // The field is only known where nothing is in the way.
        if a.kind == FREE {
            let own = field(a.power, gain, a.way / METRE);
            rows.push(("ana_link_field", f.result(Q::Real, own)));
        }
        if let Some(bend) = a.path().bend(GIGA * a.frequency) {
            rows.push(("ana_link_bend", f.result(Q::Length, METRE * bend)));
        }
        let heads = ["ana_col_line_what", "ana_col_line_value"];
        let row =
            |(name, value): (&str, String)| vec![Cell::text(tr(lang, name)), Cell::text(value)];
        Table {
            heads: heads.map(|k| tr(lang, k).to_owned()).into(),
            rows: rows.into_iter().map(row).collect(),
        }
    }
}

impl Command for RadioLink {
    fn id(&self) -> &'static str {
        "ana_radio_link"
    }

    fn prompt(&self) -> &'static str {
        "prompt_ana_radio_link"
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
        let mut out = vec![row(KIND, choice(KINDS, self.asked.kind))];
        if self.asked.kind == TOWN {
            out.push(row(AROUND, choice(PLACES, self.asked.around)));
        }
        out.extend(numbers(&self.asked.rows()));
        if !self.note.is_empty() {
            out.push(row(NOTE, FieldValue::Info(self.note)));
            return out;
        }
        let list = FieldValue::List {
            rows: self.table.rows.len(),
            selected: None,
        };
        out.push(row(RESULTS, list));
        out.push(row(CHART, FieldValue::Chart));
        out.push(row(SOURCE, FieldValue::Info(SOURCES[self.asked.kind])));
        out.push(row(SAVE, FieldValue::Button { enabled: true }));
        out
    }

    fn field_quantity(&self, key: &str) -> Option<Q> {
        match key {
            WAY | STATION | OTHER => Some(Q::Length),
            FREQUENCY => Some(Q::WaveFrequency),
            POWER => Some(Q::Power),
            GROWS | FLOORS => Some(Q::Level),
            _ => None,
        }
    }

    fn rows(&self, _key: &str) -> Vec<ListRow> {
        self.table.list()
    }

    fn list_columns(&self, _key: &str, _lang: Lang) -> Vec<String> {
        self.table.heads.clone()
    }

    fn chart(&self, _key: &str) -> Chart {
        self.chart.clone()
    }

    fn set_field_in(&mut self, cx: &mut Cx, key: &str, value: FieldValue) {
        match value {
            FieldValue::Choice { selected, .. } if key == KIND => {
                self.asked.kind = selected.min(KINDS.len() - 1);
            }
            FieldValue::Choice { selected, .. } if key == AROUND => {
                self.asked.around = selected.min(PLACES.len() - 1);
            }
            FieldValue::Number(v) if v.is_finite() => {
                if let Some(own) = self.asked.at(key) {
                    *own = v;
                }
            }
            _ => {}
        }
        self.update(cx);
    }

    fn press(&mut self, cx: &mut Cx, key: &str) -> Result<Flow, &'static str> {
        if key == SAVE {
            cx.file_request = Some(self.table.save("link"));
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

    #[test]
    fn what_arrives_is_what_is_sent_less_the_loss() {
        let mut asked = RadioLink::default().asked;
        // 20 dBm, twice 2.15 dBi, 80.052 dB over 100 m at 2.4 GHz.
        assert!((asked.arrives(asked.way).unwrap() + 55.752).abs() < 1e-3);
        assert_eq!(asked.curve().len(), POINTS);
        for kind in 0..KINDS.len() {
            asked.kind = kind;
            let mut own = asked;
            assert!(asked.rows().iter().all(|r| own.at(r.0).is_some()));
        }
        // The law for towns knows neither this frequency nor this way.
        asked.kind = TOWN;
        assert_eq!(asked.arrives(asked.way), None);
        (asked.frequency, asked.way) = (0.9, 5e6);
        assert!((asked.loss(asked.way).unwrap() - 151.0244).abs() < 1e-3);
    }
}
