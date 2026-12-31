// SPDX-License-Identifier: AGPL-3.0-or-later
//! Line Calculator: impedance, speed and loss of a coaxial line, of strips and
//! wires, of two strips beside each other, and the width for an impedance.

use super::{chart, numbers, DIALOG, GIGA};
use crate::command::{Chart, Command, Cx, Field, FieldValue, Flow, ListRow, Request};
use crate::i18n::{tr, Lang};
use crate::table::{Cell, Table};
use crate::units::{NumberFormat, Quantity as Q};
use kangal_waves::lines::{
    Coax, Coplanar, LineValues, Microstrip, Pair, PairValues, Stripline, Wires,
};
use kangal_waves::Z0;

const KIND: &str = "f_ana_line_kind";
const INNER: &str = "f_ana_line_inner";
const OUTER: &str = "f_ana_line_outer";
const WIDTH: &str = "f_ana_line_width";
const HEIGHT: &str = "f_ana_line_height";
const DISTANCE: &str = "f_ana_line_distance";
const WIRE: &str = "f_ana_line_wire";
const APART: &str = "f_ana_line_apart";
const ABOVE: &str = "f_ana_line_above";
const SLOT: &str = "f_ana_line_slot";
const GAP: &str = "f_ana_line_gap";
const THICKNESS: &str = "f_ana_line_thickness";
const PERMITTIVITY: &str = "f_ana_line_permittivity";
const LOSS: &str = "f_ana_line_loss_tangent";
const RESISTIVITY: &str = "f_ana_line_resistivity";
const FREQUENCY: &str = "f_ana_line_frequency";
const WANTED: &str = "f_ana_line_wanted";
const ALIKE: &str = "f_ana_line_wanted_alike";
const AGAINST: &str = "f_ana_line_wanted_against";
const FIND: &str = "f_ana_line_find";
const RESULTS: &str = "f_ana_line_results";
const CHART: &str = "f_ana_line_chart";
const NOTE: &str = "f_ana_line_note";
const SOURCE: &str = "f_ana_line_source";
const SAVE: &str = "f_ana_line_save";

const KINDS: &[&str] = &[
    "ana_line_coax",
    "ana_line_microstrip",
    "ana_line_stripline",
    "ana_line_two_wires",
    "ana_line_wire_over",
    "ana_line_coplanar",
    "ana_line_coplanar_metal",
    "ana_line_pair_board",
    "ana_line_pair_planes",
];
const COAX: usize = 0;
const MICROSTRIP: usize = 1;
const STRIPLINE: usize = 2;
const TWO_WIRES: usize = 3;
const WIRE_OVER: usize = 4;
const COPLANAR: usize = 5;
const COPLANAR_METAL: usize = 6;
const PAIR_BOARD: usize = 7;
const PAIR_PLANES: usize = 8;
const SOURCES: [&str; 9] = [
    "ana_line_coax_source",
    "ana_line_microstrip_source",
    "ana_line_stripline_source",
    "ana_line_wires_source",
    "ana_line_wires_source",
    "ana_line_coplanar_source",
    "ana_line_coplanar_metal_source",
    "ana_line_pair_board_source",
    "ana_line_pair_planes_source",
];
/// ohm mm in an ohm mm²/m.
const PER_METRE: f64 = 1e-3;
/// Points of the chart, over a third to three times the width.
const POINTS: usize = 61;
const SPREAD: f64 = 3.0;

#[derive(Clone, Copy)]
struct Asked {
    kind: usize,
    inner: f64,
    outer: f64,
    width: f64,
    height: f64,
    distance: f64,
    wire: f64,
    /// Between the middles of two wires, or of one from the plane.
    apart: f64,
    slot: f64,
    gap: f64,
    thickness: f64,
    permittivity: f64,
    loss_tangent: f64,
    /// ohm mm²/m.
    resistivity: f64,
    /// GHz.
    frequency: f64,
    wanted: f64,
    /// Of a pair: both strips alike, and against each other.
    wanted_pair: [f64; 2],
}

impl Asked {
    fn coax(&self) -> Coax {
        Coax {
            inner: self.inner,
            outer: self.outer,
            permittivity: self.permittivity,
            loss_tangent: self.loss_tangent,
            resistivity: PER_METRE * self.resistivity,
        }
    }

    fn microstrip(&self) -> Microstrip {
        Microstrip {
            width: self.width,
            height: self.height,
            thickness: self.thickness,
            permittivity: self.permittivity,
            loss_tangent: self.loss_tangent,
            resistivity: PER_METRE * self.resistivity,
        }
    }

    fn stripline(&self) -> Stripline {
        Stripline {
            width: self.width,
            distance: self.distance,
            thickness: self.thickness,
            permittivity: self.permittivity,
            loss_tangent: self.loss_tangent,
            resistivity: PER_METRE * self.resistivity,
        }
    }

    fn wires(&self) -> Wires {
        Wires {
            diameter: self.wire,
            distance: self.apart,
            over_plane: self.kind == WIRE_OVER,
            permittivity: self.permittivity,
            loss_tangent: self.loss_tangent,
            resistivity: PER_METRE * self.resistivity,
        }
    }

    fn coplanar(&self) -> Coplanar {
        Coplanar {
            width: self.width,
            slot: self.slot,
            height: self.height,
            metal_below: self.kind == COPLANAR_METAL,
            permittivity: self.permittivity,
            loss_tangent: self.loss_tangent,
        }
    }

    fn is_pair(&self) -> bool {
        matches!(self.kind, PAIR_BOARD | PAIR_PLANES)
    }

    fn pair(&self) -> Pair {
        let between = self.kind == PAIR_PLANES;
        Pair {
            width: self.width,
            gap: self.gap,
            height: if between { self.distance } else { self.height },
            between,
            permittivity: self.permittivity,
        }
    }

    /// Of a single line.
    fn values(&self) -> Option<LineValues> {
        let hertz = GIGA * self.frequency;
        match self.kind {
            COAX => self.coax().at(hertz),
            MICROSTRIP => self.microstrip().at(hertz),
            STRIPLINE => self.stripline().at(hertz),
            TWO_WIRES | WIRE_OVER => self.wires().at(hertz),
            COPLANAR | COPLANAR_METAL => self.coplanar().at(hertz),
            _ => None,
        }
    }

    /// The size that sets the impedance: the inner diameter, the distance of
    /// wires, or the width.
    fn size(&mut self) -> &mut f64 {
        match self.kind {
            COAX => &mut self.inner,
            TWO_WIRES | WIRE_OVER => &mut self.apart,
            _ => &mut self.width,
        }
    }

    fn size_key(&self) -> &'static str {
        match self.kind {
            COAX => INNER,
            TWO_WIRES => APART,
            WIRE_OVER => ABOVE,
            _ => WIDTH,
        }
    }

    /// Gives that size the value for the wanted impedance.
    fn find(&mut self) -> Result<(), &'static str> {
        if self.is_pair() {
            let [alike, against] = self.wanted_pair;
            let found = self.pair().with_impedances(alike, against);
            let found = found.ok_or("err_ana_line_wanted_pair")?;
            (self.width, self.gap) = (found.width, found.gap);
            return Ok(());
        }
        let wanted = self.wanted;
        let size = match self.kind {
            COAX => {
                let turns = std::f64::consts::TAU * wanted * self.permittivity.sqrt() / Z0;
                Some(self.outer * (-turns).exp())
            }
            MICROSTRIP => self.microstrip().with_impedance(wanted).map(|l| l.width),
            TWO_WIRES | WIRE_OVER => self.wires().with_impedance(wanted).map(|l| l.distance),
            COPLANAR | COPLANAR_METAL => self.coplanar().with_impedance(wanted).map(|l| l.width),
            _ => self.stripline().with_impedance(wanted).map(|l| l.width),
        };
        let good = size.filter(|v| wanted > 0.0 && v.is_finite() && *v > 0.0);
        *self.size() = good.ok_or("err_ana_line_wanted")?;
        Ok(())
    }

    /// What `of` says over the size, ohm over mm.
    fn curve(&self, of: impl Fn(&Asked) -> Option<f64>) -> Vec<[f64; 2]> {
        let mut at = *self;
        let own = *at.size();
        let steps = (0..POINTS).map(|i| 2.0 * i as f64 / (POINTS - 1) as f64 - 1.0);
        let point = |x: f64| {
            *at.size() = own * SPREAD.powf(x);
            Some([*at.size(), of(&at)?])
        };
        steps.filter_map(point).collect()
    }

    fn rows(&self) -> Vec<(&'static str, f64)> {
        let mut out = match self.kind {
            COAX => vec![(INNER, self.inner), (OUTER, self.outer)],
            MICROSTRIP => vec![(WIDTH, self.width), (HEIGHT, self.height)],
            STRIPLINE => vec![(WIDTH, self.width), (DISTANCE, self.distance)],
            TWO_WIRES => vec![(WIRE, self.wire), (APART, self.apart)],
            WIRE_OVER => vec![(WIRE, self.wire), (ABOVE, self.apart)],
            COPLANAR | COPLANAR_METAL => vec![
                (WIDTH, self.width),
                (SLOT, self.slot),
                (HEIGHT, self.height),
            ],
            PAIR_BOARD => vec![(WIDTH, self.width), (GAP, self.gap), (HEIGHT, self.height)],
            _ => vec![
                (WIDTH, self.width),
                (GAP, self.gap),
                (DISTANCE, self.distance),
            ],
        };
        if matches!(self.kind, MICROSTRIP | STRIPLINE) {
            out.push((THICKNESS, self.thickness));
        }
        out.push((PERMITTIVITY, self.permittivity));
        if self.is_pair() {
            let [alike, against] = self.wanted_pair;
            out.extend([(ALIKE, alike), (AGAINST, against)]);
            return out;
        }
        out.push((LOSS, self.loss_tangent));
        if !matches!(self.kind, COPLANAR | COPLANAR_METAL) {
            out.push((RESISTIVITY, self.resistivity));
        }
        out.extend([(FREQUENCY, self.frequency), (WANTED, self.wanted)]);
        out
    }

    fn at(&mut self, key: &str) -> Option<&mut f64> {
        Some(match key {
            INNER => &mut self.inner,
            OUTER => &mut self.outer,
            WIDTH => &mut self.width,
            HEIGHT => &mut self.height,
            DISTANCE => &mut self.distance,
            WIRE => &mut self.wire,
            APART | ABOVE => &mut self.apart,
            SLOT => &mut self.slot,
            GAP => &mut self.gap,
            ALIKE => &mut self.wanted_pair[0],
            AGAINST => &mut self.wanted_pair[1],
            THICKNESS => &mut self.thickness,
            PERMITTIVITY => &mut self.permittivity,
            LOSS => &mut self.loss_tangent,
            RESISTIVITY => &mut self.resistivity,
            FREQUENCY => &mut self.frequency,
            WANTED => &mut self.wanted,
            _ => return None,
        })
    }
}

pub struct LineCalculator {
    asked: Asked,
    table: Table,
    chart: Chart,
    /// Why there is no result.
    note: &'static str,
}

impl Default for LineCalculator {
    fn default() -> Self {
        LineCalculator {
            asked: Asked {
                kind: MICROSTRIP,
                inner: 0.91,
                outer: 2.98,
                width: 3.0,
                height: 1.5,
                distance: 3.0,
                wire: 1.0,
                apart: 3.0,
                slot: 0.3,
                gap: 0.5,
                thickness: 0.035,
                permittivity: 4.4,
                loss_tangent: 0.008,
                resistivity: 0.0172,
                frequency: 1.0,
                wanted: 50.0,
                wanted_pair: [55.0, 45.0],
            },
            table: Table::default(),
            chart: Chart::default(),
            note: "",
        }
    }
}

impl LineCalculator {
    fn update(&mut self, cx: &Cx) {
        let (lang, f) = (cx.options.language, cx.options.reading_format());
        self.table = Table::default();
        self.chart = Chart::default();
        self.note = "";
        let heads = [
            (tr(lang, self.asked.size_key()), Q::Length),
            (tr(lang, "ana_line_impedance"), Q::Resistance),
        ];
        if self.asked.is_pair() {
            let Some(v) = self.asked.pair().values() else {
                self.note = "ana_line_no_pair";
                return;
            };
            self.table = of_pair(&v, lang, &f);
            let curve = |of: fn(&PairValues) -> f64| {
                self.asked.curve(|a| a.pair().values().map(|v| of(&v)))
            };
            let lines = vec![
                (tr(lang, "ana_line_alike"), curve(|v| v.alike)),
                (tr(lang, "ana_line_against"), curve(|v| v.against)),
            ];
            self.chart = chart(&f, heads, lines);
            return;
        }
        let Some(v) = self.asked.values() else {
            self.note = "ana_line_none";
            return;
        };
        self.table = self.tabled(&v, lang, &f);
        let curve = self.asked.curve(|a| Some(a.values()?.impedance));
        let line = (tr(lang, "ana_line_impedance"), curve);
        self.chart = chart(&f, heads, vec![line]);
    }

    fn tabled(&self, v: &LineValues, lang: Lang, f: &NumberFormat) -> Table {
        let hertz = GIGA * self.asked.frequency;
        let metal = kangal_waves::lines::NEPER * v.in_metal;
        let insulator = kangal_waves::lines::NEPER * v.in_insulator;
        // Per metre, as data sheets have it.
        let per_metre = |q: Q, v: f64| format!("{}/m", f.result(q, 1e3 * v));
        let mut rows = vec![
            ("ana_line_impedance", f.result(Q::Resistance, v.impedance)),
            ("ana_line_effective", f.result(Q::Real, v.permittivity)),
            ("ana_line_wave", f.result(Q::Length, v.wave_length(hertz))),
            (
                "ana_line_quarter",
                f.result(Q::Length, 0.25 * v.wave_length(hertz)),
            ),
            (
                "ana_line_in_metal",
                match self.asked.kind {
                    COPLANAR | COPLANAR_METAL => "-".to_owned(),
                    _ => per_metre(Q::Level, metal),
                },
            ),
            ("ana_line_in_insulator", per_metre(Q::Level, insulator)),
            (
                "ana_line_capacitance",
                per_metre(Q::Capacitance, 1e12 * v.capacitance()),
            ),
            (
                "ana_line_inductance",
                per_metre(Q::Inductance, 1e3 * v.inductance()),
            ),
        ];
        if self.asked.kind == COAX {
            let second = self.asked.coax().second_wave() / GIGA;
            rows.push(("ana_line_second", f.result(Q::WaveFrequency, second)));
        }
        if self.asked.kind == COPLANAR_METAL && self.asked.coplanar().is_microstrip() {
            let note = tr(lang, "ana_line_is_microstrip").to_owned();
            rows.push(("ana_line_mind", note));
        }
        in_two_columns(rows, lang)
    }
}

/// A name and its value in each row.
fn in_two_columns(rows: Vec<(&str, String)>, lang: Lang) -> Table {
    let heads = ["ana_col_line_what", "ana_col_line_value"];
    let row = |(name, value): (&str, String)| vec![Cell::text(tr(lang, name)), Cell::text(value)];
    Table {
        heads: heads.map(|k| tr(lang, k).to_owned()).into(),
        rows: rows.into_iter().map(row).collect(),
    }
}

fn of_pair(v: &PairValues, lang: Lang, f: &NumberFormat) -> Table {
    let ohm = |v: f64| f.result(Q::Resistance, v);
    let real = |v: f64| f.result(Q::Real, v);
    let handed = 20.0 * v.coupling().max(1e-9).log10();
    let rows = vec![
        ("ana_line_differential", ohm(v.differential())),
        ("ana_line_common", ohm(v.common())),
        ("ana_line_alike", ohm(v.alike)),
        ("ana_line_against", ohm(v.against)),
        ("ana_line_alike_effective", real(v.alike_permittivity)),
        ("ana_line_against_effective", real(v.against_permittivity)),
        ("ana_line_handed", f.result(Q::Level, handed)),
    ];
    in_two_columns(rows, lang)
}

impl Command for LineCalculator {
    fn id(&self) -> &'static str {
        "ana_line"
    }

    fn prompt(&self) -> &'static str {
        "prompt_ana_line"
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
        let kind = FieldValue::Choice {
            options: KINDS,
            selected: self.asked.kind,
        };
        let mut out = vec![row(KIND, kind)];
        out.extend(numbers(&self.asked.rows()));
        out.push(row(FIND, FieldValue::Button { enabled: true }));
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
            INNER | OUTER | WIDTH | HEIGHT | DISTANCE | THICKNESS | WIRE | APART | ABOVE | SLOT
            | GAP => Some(Q::Length),
            FREQUENCY => Some(Q::WaveFrequency),
            WANTED | ALIKE | AGAINST => Some(Q::Resistance),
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
        match key {
            FIND => {
                self.asked.find()?;
                self.update(cx);
            }
            SAVE => cx.file_request = Some(self.table.save("line")),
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

    #[test]
    fn the_size_for_an_impedance_has_it() {
        for kind in 0..PAIR_BOARD {
            let mut asked = LineCalculator::default().asked;
            asked.kind = kind;
            asked.wanted = 60.0;
            asked.find().unwrap();
            let found = asked.values().unwrap().impedance;
            assert!((found - 60.0).abs() < 1e-3, "{kind}: {found}");
            let curve = asked.curve(|a| Some(a.values()?.impedance));
            assert!(curve.len() > POINTS / 2, "{kind}");
            assert!(asked.rows().iter().all(|r| asked.at(r.0).is_some()));
            // No strip is that narrow, and no wire has a size left.
            asked.wanted = 1e5;
            assert!(asked.find().is_err(), "{kind}");
            assert!((asked.values().unwrap().impedance - 60.0).abs() < 1e-3);
        }
    }

    /// 100 ohm between two strips.
    #[test]
    fn a_pair_gets_its_width_and_gap() {
        for kind in [PAIR_BOARD, PAIR_PLANES] {
            let mut asked = LineCalculator::default().asked;
            asked.kind = kind;
            asked.wanted_pair = [60.0, 50.0];
            asked.find().unwrap();
            let v = asked.pair().values().unwrap();
            assert!((v.differential() - 100.0).abs() < 1e-2, "{v:?}");
            assert!((v.alike - 60.0).abs() < 1e-2, "{v:?}");
            assert!(asked.rows().iter().all(|r| asked.at(r.0).is_some()));
            asked.wanted_pair = [40.0, 50.0];
            assert!(asked.find().is_err());
        }
    }
}
