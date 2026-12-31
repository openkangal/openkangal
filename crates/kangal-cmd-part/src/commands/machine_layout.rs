// SPDX-License-Identifier: AGPL-3.0-or-later
//! Machine Layout (Part Design, docs/design/machines.md): a first drawing of a
//! motor or generator with magnets on its rotor, from torque, speed, voltage
//! and size. OK draws rotor, magnets, stator and windings as bodies of their
//! own, each a sketch and a pad, with their materials: from then on they are
//! changed like any other part.

use super::stages::body_for;
use crate::command::{more_heading, Command, Cx, Field, FieldValue, Flow, ListRow, Request};
use crate::doc::{Extrusion, FeatureId, FeatureKind};
use crate::i18n::Lang;
use crate::material::{self, Target};
use crate::sketch::{Sketch, SketchEntity, Support};
use crate::units::Quantity;
use glam::DVec2;
use kangal_kernel::geom::{Mesh, Plane};
use kangal_kernel::prism::prism;
use kangal_kernel::profile::{find_loops, regions};
use kangal_kernel::tess::preview_mesh;
use kangal_machine::layout::{layout, Drawn, Edge, Layout, Role, Wishes};
use kangal_machine::plane::polar;
use kangal_matdata::ROOM_TEMPERATURE;

const TORQUE: &str = "f_ml_torque";
const SPEED: &str = "f_ml_speed";
const VOLTAGE: &str = "f_ml_voltage";
const OUTSIDE: &str = "f_ml_outside";
const LONGEST: &str = "f_ml_longest";
const MAGNET: &str = "f_ml_magnet";
const GAP: &str = "f_ml_gap";
const DENSITY: &str = "f_ml_density";
const FILLED: &str = "f_ml_filled";
const PAIRS: &str = "f_ml_pairs";
const SLOTS: &str = "f_ml_slots";
const NOTE: &str = "f_ml_note";
const STATE: &str = "f_ml_state";
const TABLE: &str = "f_ml_table";

const MAGNETS: &[&str] = &[
    "Magnet NdFeB N35",
    "Magnet NdFeB N42",
    "Magnet NdFeB N42SH",
    "Magnet NdFeB N52",
    "Magnet Sm2Co17",
    "Magnet hard ferrite Y30BH",
];
const STEEL: &str = "Electrical steel M270-35A";
const COPPER: &str = "Copper Cu-ETP";
/// V·s/mm² in a tesla.
const TESLA: f64 = 1e-6;

/// The Machine Layout dialog.
pub struct MachineLayoutCommand {
    wishes: Wishes,
    /// 0 where it is to be found.
    outside: f64,
    longest: f64,
    pairs: i64,
    slots: i64,
    magnet: usize,
    lang: Lang,
    format: crate::units::NumberFormat,
    /// For which wishes, and what came out.
    made: Option<(Wishes, Result<Layout, String>)>,
    shown: Option<Mesh>,
}

impl Default for MachineLayoutCommand {
    fn default() -> Self {
        MachineLayoutCommand {
            wishes: Wishes {
                torque: 5.0,
                speed: 3000.0,
                voltage: 300.0,
                outside: None,
                longest: None,
                gap: 0.8,
                density: 5.0,
                filled: 0.42,
                remanence: 1.28 * TESLA,
                permeability: 1.05,
                pairs: None,
                slots: None,
            },
            outside: 0.0,
            longest: 0.0,
            pairs: 0,
            slots: 0,
            magnet: 1,
            lang: Lang::En,
            format: Default::default(),
            made: None,
            shown: None,
        }
    }
}

fn entity(e: &Edge) -> SketchEntity {
    let at = |r: f64, a: f64| DVec2::from(polar(r, a));
    match *e {
        Edge::Line([a, b]) => SketchEntity::Line {
            a: a.into(),
            b: b.into(),
        },
        // An arc of a sketch goes to the left.
        Edge::Arc { radius, from, to } => {
            let (from, to) = if to < from { (to, from) } else { (from, to) };
            SketchEntity::Arc {
                center: DVec2::ZERO,
                start: at(radius, from),
                end: at(radius, to),
            }
        }
        Edge::Circle(radius) => SketchEntity::Circle {
            center: DVec2::ZERO,
            radius,
        },
    }
}

fn entities(d: &Drawn) -> Vec<SketchEntity> {
    d.loops.iter().flatten().map(entity).collect()
}

fn name(role: Role) -> &'static str {
    match role {
        Role::Rotor => "Rotor",
        Role::Magnets => "Magnets",
        Role::Stator => "Stator",
        Role::Windings => "Windings",
    }
}

fn row(key: &'static str, value: FieldValue) -> Field {
    Field { key, value }
}

fn count(value: i64, max: i64) -> FieldValue {
    FieldValue::Integer { value, min: 0, max }
}

impl MachineLayoutCommand {
    fn asked(&self) -> Wishes {
        let some = |v: f64| Some(v).filter(|v| *v != 0.0);
        let whole = |v: i64| usize::try_from(v).ok().filter(|v| *v > 0);
        Wishes {
            outside: some(self.outside),
            longest: some(self.longest),
            pairs: whole(self.pairs),
            slots: whole(self.slots),
            ..self.wishes
        }
    }

    fn found(&self) -> Option<&Layout> {
        self.made.as_ref()?.1.as_ref().ok()
    }

    fn update(&mut self) {
        // The magnet of the list, with its own values.
        if let Some(data) = kangal_matdata::builtin::find(MAGNETS[self.magnet]) {
            if let Ok(own) = data.remanence_at(ROOM_TEMPERATURE) {
                self.wishes.remanence = own;
            }
            if let Ok(own) = data.permeability_at(ROOM_TEMPERATURE) {
                self.wishes.permeability = own;
            }
        }
        let asked = self.asked();
        if self.made.as_ref().is_some_and(|m| m.0 == asked) {
            return;
        }
        let made = layout(&asked).map_err(|e| e.to_string());
        self.shown = made.as_ref().ok().map(shown);
        self.made = Some((asked, made));
    }

    /// What the study asks for, in its words.
    fn table(&self, l: &Layout) -> Vec<ListRow> {
        let q = |of, v| self.format.text(of, v);
        let [_, _, over] = l.turning;
        let rows = [
            (
                "Pairs of poles, slots".to_owned(),
                format!("{}, {}", l.pairs, l.slots),
            ),
            (
                "Outside, bore, rotor".to_owned(),
                [l.standing[3], l.standing[0], over]
                    .map(|r| q(Quantity::Length, 2.0 * r))
                    .join(", "),
            ),
            ("Length of the iron".to_owned(), q(Quantity::Length, l.long)),
            ("Conductors in a slot".to_owned(), l.in_slot.to_string()),
            (
                "Slots from side to side of a coil".to_owned(),
                l.span.to_string(),
            ),
            ("Branches side by side".to_owned(), l.paths.to_string()),
            ("Winding factor".to_owned(), q(Quantity::Real, l.factor)),
            (
                "Current, effective".to_owned(),
                q(Quantity::Current, l.current),
            ),
            (
                "Heat of windings and iron, estimated".to_owned(),
                format!(
                    "{}, {}",
                    q(Quantity::Power, l.copper),
                    q(Quantity::Power, l.iron)
                ),
            ),
            (
                "Efficiency, estimated".to_owned(),
                format!("{:.0} %", 100.0 * l.efficiency),
            ),
        ];
        let line = |(what, value): (String, String)| ListRow::plain(format!("{what}: {value}"));
        rows.into_iter().map(line).collect()
    }
}

/// All bodies as one picture.
fn shown(l: &Layout) -> Mesh {
    let mut out = Mesh::default();
    for d in l.drawn() {
        let all = regions(&find_loops(&entities(&d), 1e-6));
        out.join(preview_mesh(&prism(&Plane::XY, &all, 0.0, l.long).0));
    }
    out
}

fn draw(cx: &mut Cx, l: &Layout, magnet: &str) -> Option<FeatureId> {
    let doc = &mut cx.doc;
    let mut all = doc.state.features.iter();
    let base = all.find(|f| matches!(&f.kind, FeatureKind::Plane(p) if *p == Plane::XY))?;
    let support = Support::Plane(base.id);
    let mut last = None;
    for d in l.drawn() {
        let body = body_for(doc, name(d.role));
        let mut sketch = Sketch::new(support.clone());
        for e in entities(&d) {
            sketch.add(e);
        }
        let sketch = doc.add_to(Some(body), "Sketch", FeatureKind::Sketch(sketch));
        if let Some(f) = doc.feature_mut(sketch) {
            f.hidden = true;
        }
        let pad = FeatureKind::Pad(Extrusion::new(sketch, l.long));
        last = Some(doc.add_to(Some(body), "Pad", pad));
        let own = match d.role {
            Role::Rotor | Role::Stator => STEEL,
            Role::Magnets => magnet,
            Role::Windings => COPPER,
        };
        let own = material::builtin(own);
        doc.state.materials.set(Target::Body(body), own);
    }
    last
}

impl Command for MachineLayoutCommand {
    fn id(&self) -> &'static str {
        "machine_layout"
    }

    fn prompt(&self) -> &'static str {
        "prompt_machine_layout"
    }

    fn request(&self) -> Request {
        Request {
            pick: None,
            point: false,
            dialog: true,
        }
    }

    fn fields(&self) -> Vec<Field> {
        let w = &self.wishes;
        let mut out = vec![
            row(TORQUE, FieldValue::Number(w.torque)),
            row(SPEED, FieldValue::Number(w.speed)),
            row(VOLTAGE, FieldValue::Number(w.voltage)),
            row(OUTSIDE, FieldValue::Length(self.outside)),
            row(LONGEST, FieldValue::Length(self.longest)),
        ];
        match self.made.as_ref().map(|m| &m.1) {
            Some(Err(_)) => out.push(row(STATE, FieldValue::Text)),
            Some(Ok(l)) => {
                let rows = self.table(l).len();
                out.push(row(
                    TABLE,
                    FieldValue::List {
                        rows,
                        selected: None,
                    },
                ));
                out.push(row(NOTE, FieldValue::Text));
            }
            None => {}
        }
        out.extend([
            more_heading(),
            row(
                MAGNET,
                FieldValue::Choice {
                    options: MAGNET_NAMES,
                    selected: self.magnet,
                },
            ),
            row(GAP, FieldValue::Length(w.gap)),
            row(DENSITY, FieldValue::Number(w.density)),
            row(FILLED, FieldValue::Number(w.filled)),
            row(PAIRS, count(self.pairs, 100)),
            row(SLOTS, count(self.slots, 144)),
        ]);
        out
    }

    fn rows(&self, key: &str) -> Vec<ListRow> {
        match self.found() {
            Some(l) if key == TABLE => self.table(l),
            _ => Vec::new(),
        }
    }

    fn text(&self, key: &str, lang: Lang) -> String {
        match (key, &self.made) {
            (STATE, Some((_, Err(why)))) => why.clone(),
            (NOTE, _) => crate::i18n::tr(lang, "ml_note").to_owned(),
            _ => String::new(),
        }
    }

    fn sync(&mut self, cx: &mut Cx) {
        self.lang = cx.options.language;
        self.format = cx.options.reading_format();
        self.update();
    }

    fn ok_ready(&self) -> Option<Result<(), &'static str>> {
        let made = self.made.as_ref()?;
        Some(made.1.as_ref().map(|_| ()).map_err(|_| "err_ml_none"))
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        let w = &mut self.wishes;
        match (key, value) {
            (TORQUE, FieldValue::Number(v)) => w.torque = v,
            (SPEED, FieldValue::Number(v)) => w.speed = v,
            (VOLTAGE, FieldValue::Number(v)) => w.voltage = v,
            (OUTSIDE, FieldValue::Length(v)) => self.outside = v,
            (LONGEST, FieldValue::Length(v)) => self.longest = v,
            (GAP, FieldValue::Length(v)) => w.gap = v,
            (DENSITY, FieldValue::Number(v)) => w.density = v,
            (FILLED, FieldValue::Number(v)) => w.filled = v.min(1.0),
            (PAIRS, FieldValue::Integer { value, .. }) => self.pairs = value.clamp(0, 100),
            (SLOTS, FieldValue::Integer { value, .. }) => self.slots = value.clamp(0, 144),
            (MAGNET, FieldValue::Choice { selected, .. }) if selected < MAGNETS.len() => {
                self.magnet = selected;
            }
            _ => {}
        }
    }

    fn preview(&self, _cx: &Cx) -> Option<Mesh> {
        self.shown.clone()
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        self.update();
        let Some(l) = self.found().cloned() else {
            return Err("err_ml_none");
        };
        cx.doc.checkpoint();
        let last = draw(cx, &l, MAGNETS[self.magnet]).ok_or("err_ml_none")?;
        cx.select_only(last);
        cx.committed = Some(last);
        Ok(Flow::Finish)
    }
}

/// In the order of [`MAGNETS`].
const MAGNET_NAMES: &[&str] = &[
    "ml_n35",
    "ml_n42",
    "ml_n42sh",
    "ml_n52",
    "ml_smco",
    "ml_ferrite",
];
