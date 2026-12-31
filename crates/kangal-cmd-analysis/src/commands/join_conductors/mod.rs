// SPDX-License-Identifier: AGPL-3.0-or-later
//! Join Conductors (docs/design/electro.md, "Conductors joined"): what the
//! conductors of a computed study are for a circuit once their ends are
//! joined, without another computation, and as a circuit file.

mod found;
mod known;

use super::analysis_cases::{Cases, KEY as CASES};
use crate::analysis::{Study, Values, ALTERNATING, CONDUCTORS};
use crate::analysis_state::current_solution;
use crate::command::{Command, Cx, Field, FieldValue, FileRequest, Flow, ListRow, Request};
use crate::i18n::{tr, Lang};
use crate::table::{head, text_row, Cell, Table};
use crate::units::{NumberFormat, Quantity as Q};
use found::Found;
use kangal_analysis::electro::circuit::{Carries, Holds};
use known::{Impedances, Known};
use std::f64::consts::TAU;

const FREQUENCY: &str = "f_ana_join_frequency";
const WIRES: &str = "f_ana_join_wires";
const CARRIES: &str = "f_ana_join_carries";
const CIRCUIT: &str = "f_ana_join_circuit";
const BACK: &str = "f_ana_join_back";
const BESIDE: &str = "f_ana_join_beside";
const BODIES: &str = "f_ana_join_bodies";
const HOLDS: &str = "f_ana_join_holds";
const GROUP: &str = "f_ana_join_group";
const IMPEDANCES: &str = "f_ana_join_impedances";
const CAPACITANCES: &str = "f_ana_join_capacitances";
const SAID: &str = "f_ana_join_said";
const SAVE: &str = "f_ana_join_save";
const NO_FILE: &str = "f_ana_join_no_file";

const CARRY: &[&str] = &["ana_join_in", "ana_join_open", "ana_join_shorted"];
const HOLD: &[&str] = &["ana_join_own", "ana_join_grounded", "ana_join_floating"];
const MOST: i64 = 99;
/// mH in a H and pF in a F.
const MILLI: f64 = 1e3;
const PICO: f64 = 1e12;

/// What a row of the lists says; kept when it is switched off and on again.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Wire {
    kind: usize,
    circuit: u32,
    back: bool,
    beside: u32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Body {
    kind: usize,
    group: u32,
}

impl Wire {
    fn carries(&self) -> Carries {
        match self.kind {
            1 => Carries::Open,
            2 => Carries::Shorted,
            _ => Carries::In {
                circuit: self.circuit,
                back: self.back,
                beside: self.beside,
            },
        }
    }
}

impl Body {
    fn holds(&self) -> Holds {
        match self.kind {
            1 => Holds::Grounded,
            2 => Holds::Floating,
            _ => Holds::Joined(self.group),
        }
    }
}

pub struct JoinConductors {
    cases: Cases,
    /// The name of the study.
    name: String,
    known: Known,
    /// Hz; asked for only of steady values.
    frequency: f64,
    wires: Vec<Wire>,
    bodies: Vec<Body>,
    wire: usize,
    body: usize,
    found: Found,
    /// The words of the last file that could not be written.
    no_file: Option<String>,
    lang: Lang,
    format: NumberFormat,
}

impl Default for JoinConductors {
    fn default() -> JoinConductors {
        JoinConductors {
            cases: Cases::default(),
            name: String::new(),
            known: Known::default(),
            frequency: 50.0,
            wires: Vec::new(),
            bodies: Vec::new(),
            wire: 0,
            body: 0,
            found: Found::default(),
            no_file: None,
            lang: Lang::default(),
            format: NumberFormat::default(),
        }
    }
}

fn has_matrices(s: &Study) -> bool {
    let known = [CONDUCTORS.id, ALTERNATING.id];
    s.kind.form().is_some_and(|f| known.contains(&f.of.id))
}

fn row(key: &'static str, value: FieldValue) -> Field {
    Field { key, value }
}

fn list(rows: usize, selected: Option<usize>) -> FieldValue {
    FieldValue::List { rows, selected }
}

fn whole(value: u32, min: i64) -> FieldValue {
    FieldValue::Integer {
        value: i64::from(value),
        min,
        max: MOST,
    }
}

/// Two conductors go out and back; of more each is a circuit of its own.
fn usual_wires(count: usize) -> Vec<Wire> {
    let one = |i: usize| Wire {
        kind: 0,
        circuit: if count == 2 { 1 } else { i as u32 + 1 },
        back: count == 2 && i == 1,
        beside: 0,
    };
    (0..count).map(one).collect()
}

impl JoinConductors {
    /// Reads the chosen study; what was set stays while its conductors do.
    fn read(&mut self, cx: &Cx) {
        self.lang = cx.options.language;
        self.format = cx.options.reading_format();
        let study = cx
            .doc
            .analysis()
            .and_then(|a| Some((a, a.study(self.cases.chosen()?)?)));
        let read = study.and_then(|(a, s)| {
            let solution = current_solution(a, s, &cx.analysis)?;
            let Values::Form(v) = &solution.values else {
                return None;
            };
            let own = s.kind.form().filter(|f| f.of.id == ALTERNATING.id);
            let frequency = own.map_or(0.0, |f| f.settings.get("frequency"));
            Some((s.name.clone(), Known::of(v, frequency)))
        });
        let (name, known) = read.unwrap_or_default();
        let names = |k: &Known| {
            let wires = k.wires.as_ref().map(|w| w.names.clone());
            (wires, k.bodies.as_ref().map(|b| b.names.clone()))
        };
        if name != self.name || names(&known) != names(&self.known) {
            let wires = known.wires.as_ref().map_or(0, |w| w.names.len());
            let bodies = known.bodies.as_ref().map_or(0, |b| b.names.len());
            self.wires = usual_wires(wires);
            self.bodies = (0..bodies)
                .map(|i| Body {
                    kind: 0,
                    group: i as u32 + 1,
                })
                .collect();
            (self.wire, self.body) = (0, 0);
        }
        (self.name, self.known) = (name, known);
        self.work_out();
    }

    fn work_out(&mut self) {
        let carries: Vec<Carries> = self.wires.iter().map(Wire::carries).collect();
        let holds: Vec<Holds> = self.bodies.iter().map(Body::holds).collect();
        let found = Found::of(&self.known, &carries, &holds, self.frequency);
        if found != self.found {
            self.no_file = None;
        }
        self.found = found;
    }

    fn is_steady(&self) -> bool {
        let of = self.known.wires.as_ref().map(|w| &w.of);
        matches!(of, Some(Impedances::Steady(..)))
    }

    fn wire_rows(&self) -> Vec<ListRow> {
        let names = self.known.wires.iter().flat_map(|w| &w.names);
        let one = |(name, w): (&String, &Wire)| {
            let how = match w.carries() {
                Carries::In {
                    circuit,
                    back,
                    beside,
                } => {
                    let way = if back { "back" } else { "out" };
                    let beside = match beside {
                        0 => String::new(),
                        n => format!(", side by side {n}"),
                    };
                    format!("circuit {circuit}, {way}{beside}")
                }
                Carries::Open => tr(self.lang, CARRY[1]).to_owned(),
                Carries::Shorted => tr(self.lang, CARRY[2]).to_owned(),
            };
            text_row(format!("{name}\t{how}"))
        };
        names.zip(&self.wires).map(one).collect()
    }

    fn body_rows(&self) -> Vec<ListRow> {
        let names = self.known.bodies.iter().flat_map(|b| &b.names);
        let one = |(name, b): (&String, &Body)| {
            let how = match b.holds() {
                Holds::Joined(n) => format!("voltage {n}"),
                Holds::Grounded => tr(self.lang, HOLD[1]).to_owned(),
                Holds::Floating => tr(self.lang, HOLD[2]).to_owned(),
            };
            text_row(format!("{name}\t{how}"))
        };
        names.zip(&self.bodies).map(one).collect()
    }

    fn impedances(&self) -> Table {
        let (f, lang) = (&self.format, self.lang);
        let mut out = Table {
            heads: vec![
                tr(lang, "ana_col_join_circuit").to_owned(),
                tr(lang, "ana_col_join_with").to_owned(),
                head(tr(lang, "ana_col_resistance"), f, Q::Resistance),
                head(tr(lang, "ana_col_inductance"), f, Q::Inductance),
            ],
            rows: Vec::new(),
        };
        let Some(Ok(c)) = &self.found.currents else {
            return out;
        };
        let name = |i: usize| Cell::text(format!("{}: {}", c.joined.numbers[i], c.names[i]));
        for (i, row) in c.joined.matrix.iter().enumerate() {
            for (j, z) in row.iter().enumerate().skip(i) {
                let l = z.im / (TAU * c.frequency);
                out.rows.push(vec![
                    name(i),
                    name(j),
                    Cell::of(f, Q::Resistance, z.re),
                    Cell::of(f, Q::Inductance, MILLI * l),
                ]);
            }
        }
        out
    }

    fn capacitances(&self) -> Table {
        let (f, lang) = (&self.format, self.lang);
        let mut out = Table {
            heads: vec![
                tr(lang, "ana_col_join_voltage").to_owned(),
                tr(lang, "ana_col_join_with").to_owned(),
                head(tr(lang, "ana_col_conductor_between"), f, Q::Capacitance),
                head(tr(lang, "ana_col_conductor_maxwell"), f, Q::Capacitance),
            ],
            rows: Vec::new(),
        };
        let Some(Ok(v)) = &self.found.voltages else {
            return out;
        };
        let name = |i: usize| Cell::text(format!("{}: {}", v.joined.numbers[i], v.names[i]));
        for (i, row) in v.joined.matrix.iter().enumerate() {
            for (j, c) in row.iter().enumerate().skip(i) {
                let (to, between) = match i == j {
                    true => (
                        Cell::text(tr(lang, "ana_join_ground")),
                        row.iter().map(|c| c.re).sum::<f64>(),
                    ),
                    false => (name(j), -c.re),
                };
                out.rows.push(vec![
                    name(i),
                    to,
                    Cell::of(f, Q::Capacitance, PICO * between),
                    Cell::of(f, Q::Capacitance, PICO * c.re),
                ]);
            }
        }
        out
    }
}

impl Command for JoinConductors {
    fn id(&self) -> &'static str {
        "ana_join_conductors"
    }

    fn prompt(&self) -> &'static str {
        "prompt_ana_join_conductors"
    }

    fn request(&self) -> Request {
        Request {
            pick: None,
            point: false,
            dialog: true,
        }
    }

    fn begin(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        let a = cx.doc.analysis().ok_or("err_ana_only")?;
        self.cases = Cases::of(cx, |s| {
            has_matrices(s) && current_solution(a, s, &cx.analysis).is_some()
        });
        self.cases.chosen().ok_or("err_ana_join_none")?;
        self.read(cx);
        Ok(Flow::Continue)
    }

    fn sync(&mut self, cx: &mut Cx) {
        self.read(cx);
    }

    fn fields(&self) -> Vec<Field> {
        let mut out = Vec::new();
        self.cases.push_field(&mut out);
        if self.known == Known::default() {
            out.push(row("f_ana_status", FieldValue::Info("err_ana_join_none")));
            return out;
        }
        if self.is_steady() {
            out.push(row(FREQUENCY, FieldValue::Number(self.frequency)));
        }
        if let Some(w) = self.wires.get(self.wire) {
            out.push(row(WIRES, list(self.wires.len(), Some(self.wire))));
            let selected = w.kind;
            let options = CARRY;
            out.push(row(CARRIES, FieldValue::Choice { options, selected }));
            if w.kind == 0 {
                out.push(row(CIRCUIT, whole(w.circuit, 1)));
                out.push(row(BACK, FieldValue::Bool(w.back)));
                out.push(row(BESIDE, whole(w.beside, 0)));
            }
        }
        if let Some(b) = self.bodies.get(self.body) {
            out.push(row(BODIES, list(self.bodies.len(), Some(self.body))));
            let selected = b.kind;
            let options = HOLD;
            out.push(row(HOLDS, FieldValue::Choice { options, selected }));
            if b.kind == 0 {
                out.push(row(GROUP, whole(b.group, 1)));
            }
        }
        for (key, table) in [
            (IMPEDANCES, self.impedances()),
            (CAPACITANCES, self.capacitances()),
        ] {
            if !table.rows.is_empty() {
                out.push(row(key, list(table.rows.len(), None)));
            }
        }
        if !self.found.said().is_empty() {
            out.push(row(SAID, FieldValue::Text));
        }
        let enabled = self.found.has_file();
        out.push(row(SAVE, FieldValue::Button { enabled }));
        if self.no_file.is_some() {
            out.push(row(NO_FILE, FieldValue::Text));
        }
        out
    }

    fn rows(&self, key: &str) -> Vec<ListRow> {
        match key {
            CASES => self.cases.rows(),
            WIRES => self.wire_rows(),
            BODIES => self.body_rows(),
            IMPEDANCES => self.impedances().list(),
            CAPACITANCES => self.capacitances().list(),
            _ => Vec::new(),
        }
    }

    fn list_columns(&self, key: &str, _lang: Lang) -> Vec<String> {
        match key {
            IMPEDANCES => self.impedances().heads,
            CAPACITANCES => self.capacitances().heads,
            _ => Vec::new(),
        }
    }

    fn select_row(&mut self, cx: &mut Cx, key: &str, row: Option<usize>) {
        match (key, row) {
            (CASES, _) => {
                self.cases.select(row);
                self.read(cx);
            }
            (WIRES, Some(i)) if i < self.wires.len() => self.wire = i,
            (BODIES, Some(i)) if i < self.bodies.len() => self.body = i,
            _ => {}
        }
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        let whole = |v: i64, min: i64| v.clamp(min, MOST) as u32;
        if let (FREQUENCY, FieldValue::Number(f)) = (key, &value) {
            if *f > 0.0 && f.is_finite() {
                self.frequency = *f;
            }
        }
        if let Some(w) = self.wires.get_mut(self.wire) {
            match (key, &value) {
                (CARRIES, FieldValue::Choice { selected, .. }) => {
                    w.kind = (*selected).min(CARRY.len() - 1);
                }
                (CIRCUIT, FieldValue::Integer { value, .. }) => w.circuit = whole(*value, 1),
                (BACK, FieldValue::Bool(on)) => w.back = *on,
                (BESIDE, FieldValue::Integer { value, .. }) => w.beside = whole(*value, 0),
                _ => {}
            }
        }
        if let Some(b) = self.bodies.get_mut(self.body) {
            match (key, &value) {
                (HOLDS, FieldValue::Choice { selected, .. }) => {
                    b.kind = (*selected).min(HOLD.len() - 1);
                }
                (GROUP, FieldValue::Integer { value, .. }) => b.group = whole(*value, 1),
                _ => {}
            }
        }
        self.work_out();
    }

    fn text(&self, key: &str, _lang: Lang) -> String {
        match key {
            SAID => self.found.said().join("\n"),
            NO_FILE => self.no_file.clone().unwrap_or_default(),
            _ => String::new(),
        }
    }

    fn press(&mut self, cx: &mut Cx, key: &str) -> Result<Flow, &'static str> {
        if key == SAVE && self.found.has_file() {
            match self.found.file(&self.name) {
                Ok(text) => {
                    cx.file_request = Some(FileRequest::Export {
                        name: self.name.clone(),
                        extension: "cir",
                        bytes: text.into_bytes(),
                    });
                    self.no_file = None;
                }
                Err(why) => self.no_file = Some(why),
            }
        }
        Ok(Flow::Continue)
    }

    fn ok(&mut self, _cx: &mut Cx) -> Result<Flow, &'static str> {
        Ok(Flow::Finish)
    }
}

#[cfg(test)]
mod tests {
    use super::known::{Bodies, Wires};
    use super::*;
    use kangal_analysis::electro::circuit::c64;

    fn bars() -> JoinConductors {
        let names = || vec!["Go".to_owned(), "Return".to_owned(), "Shield".to_owned()];
        let l = [[10.0, 6.0, 3.0], [6.0, 12.0, 4.0], [3.0, 4.0, 9.0]];
        let c = [[5.0, -2.0, -1.0], [-2.0, 6.0, -1.5], [-1.0, -1.5, 4.0]];
        let l = l.map(|r| r.map(|v| 1e-9 * v).to_vec()).to_vec();
        let c = c.map(|r| r.map(|v| c64::new(1e-12 * v, 0.0)).to_vec());
        let mut out = JoinConductors {
            known: Known {
                wires: Some(Wires {
                    names: names(),
                    of: Impedances::Steady(vec![1e-3, 2e-3, 1e-3], l),
                }),
                bodies: Some(Bodies {
                    names: names(),
                    capacitance: c.to_vec(),
                }),
            },
            wires: usual_wires(3),
            bodies: vec![Body { kind: 0, group: 1 }; 3],
            ..JoinConductors::default()
        };
        for (i, b) in out.bodies.iter_mut().enumerate() {
            b.group = i as u32 + 1;
        }
        out.work_out();
        out
    }

    fn number(value: i64) -> FieldValue {
        FieldValue::Integer {
            value,
            min: 0,
            max: MOST,
        }
    }

    #[test]
    fn out_and_back_beside_a_part_that_carries_nothing() {
        let mut own = bars();
        assert_eq!(own.impedances().rows.len(), 6);
        assert_eq!(own.found.said().len(), 3);
        own.wire = 1;
        own.set_field(CIRCUIT, number(1));
        own.set_field(BACK, FieldValue::Bool(true));
        own.wire = 2;
        let options = CARRY;
        own.set_field(
            CARRIES,
            FieldValue::Choice {
                options,
                selected: 1,
            },
        );
        let Some(Ok(c)) = &own.found.currents else {
            panic!("{:?}", own.found);
        };
        let z = c.joined.matrix[0][0];
        assert!((z.re - 3e-3).abs() < 1e-15);
        assert!((z.im / (TAU * 50.0) - 10e-9).abs() < 1e-18);
        assert!(own.found.said().is_empty());
        assert_eq!(c.names, ["Go, back through Return"]);
        own.body = 2;
        let options = HOLD;
        own.set_field(
            HOLDS,
            FieldValue::Choice {
                options,
                selected: 2,
            },
        );
        let Some(Ok(v)) = &own.found.voltages else {
            panic!("{:?}", own.found);
        };
        assert!((v.joined.matrix[0][0].re - 4.75e-12).abs() < 1e-24);
        let file = own.found.file("Bars").unwrap();
        assert!(file.contains("\nL1 in1 n1_1 1.0"), "{file}");
        assert!(file.contains("\nC1_2 p1 p2 2.375"), "{file}");
    }

    #[test]
    fn a_shorted_shield_makes_a_ladder() {
        let mut own = bars();
        own.wire = 2;
        let options = CARRY;
        own.set_field(
            CARRIES,
            FieldValue::Choice {
                options,
                selected: 2,
            },
        );
        own.set_field(FREQUENCY, FieldValue::Number(1e5));
        let Some(Ok(c)) = &own.found.currents else {
            panic!("{:?}", own.found);
        };
        // From 10 nH at rest to 10 - 3 * 3 / 9 = 9 nH.
        let l = &c.ladders[0];
        assert!(l.off < 0.01 && !l.steps.is_empty(), "{l:?}");
        assert!((l.inductance / 9e-9 - 1.0).abs() < 0.02, "{l:?}");
    }

    #[test]
    fn an_unknown_resistance_is_told() {
        let mut own = bars();
        if let Some(Impedances::Steady(r, _)) = own.known.wires.as_mut().map(|w| &mut w.of) {
            r[1] = f64::NAN;
        }
        own.work_out();
        assert!(own.found.said()[0].contains("Return"));
    }
}
