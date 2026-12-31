// SPDX-License-Identifier: AGPL-3.0-or-later
//! Stages (Part Design, docs/design/bladed-wheel.md, "Stages on one shaft"):
//! the wheels of a pump, a fan with its vanes, a turbocharger or a small gas
//! turbine sized for each other in one window. OK makes a Bladed Wheel of
//! each, in a body of its own on a plane of its own along the axis; from then
//! on they are wheels like any other.

use super::bladed_wheel::report;
use super::bladed_wheel::rows::{choice, flag, row, As, Row};
use crate::bladed_wheel::turbo::engine::EngineDuty;
use crate::bladed_wheel::turbo::spec;
use crate::bladed_wheel::turbo::stages::{
    ChargerDuty, FanDuty, Part, Placed, Plan, PumpDuty, Train, Whole, MOST,
};
use crate::bladed_wheel::BladedWheel;
use crate::command::{more_heading, Command, Cx, Field, FieldValue, Flow, Request, Unit};
use crate::doc::{Document, FeatureId, FeatureKind, Reference};
use crate::i18n::{tr, Lang};
use crate::reference::{FramePart, FrameRef, PlaneDef};
use crate::units::Quantity;
use glam::DVec3;
use kangal_kernel::geom::Mesh;

const KIND: &str = "f_es_kind";
const COUNT: &str = "f_es_count";
const CHECK: &str = "f_es_check";
const NOTE: &str = "f_es_note";

/// The rows of stages that can be chosen, in the order of the list.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Pump,
    Fan,
    Charger,
    Engine,
}

const KINDS: [Kind; 4] = [Kind::Pump, Kind::Fan, Kind::Charger, Kind::Engine];
const KIND_NAMES: &[&str] = &["es_pump", "es_fan", "es_charger", "es_engine"];

/// The numbers of every kind; those of the others stay while one is shown.
#[derive(Clone, Copy, Debug, Default)]
struct Duties {
    pump: PumpDuty,
    fan: FanDuty,
    charger: ChargerDuty,
    engine: EngineDuty,
}

use As::{Length, Number};

/// The numbers of a kind: those shown at once, and those under More.
fn numbers(kind: Kind) -> [Vec<Row<Duties>>; 2] {
    match kind {
        Kind::Pump => [
            vec![
                row("f_es_volume", Number, |d: &mut Duties| &mut d.pump.flow),
                row("f_es_head", Number, |d| &mut d.pump.head),
                row("f_es_rpm", Number, |d| &mut d.pump.speed),
            ],
            vec![
                row("f_es_gap", Length, |d: &mut Duties| &mut d.pump.room),
                row("f_es_density", Number, |d| &mut d.pump.density),
                row("f_es_suction", Number, |d| &mut d.pump.suction),
            ],
        ],
        Kind::Fan => [
            vec![
                row("f_es_volume", Number, |d: &mut Duties| &mut d.fan.flow),
                row("f_es_rise", Number, |d| &mut d.fan.pressure),
                row("f_es_rpm", Number, |d| &mut d.fan.speed),
                row("f_es_diameter", Length, |d| &mut d.fan.diameter),
            ],
            vec![row("f_es_density", Number, |d: &mut Duties| {
                &mut d.fan.density
            })],
        ],
        Kind::Charger => [
            vec![
                row("f_es_flow", Number, |d: &mut Duties| &mut d.charger.flow),
                row("f_es_ratio", Number, |d| &mut d.charger.pressure_ratio),
                row("f_es_compressor", Length, |d| &mut d.charger.compressor),
                row("f_es_hot", Number, |d| &mut d.charger.hot),
                row("f_es_gas_pressure", Number, |d| &mut d.charger.gas_pressure),
            ],
            vec![
                row("f_es_backs", Length, |d: &mut Duties| &mut d.charger.room),
                row("f_es_gas", Number, |d| &mut d.charger.gas),
                row("f_es_mechanical", Number, |d| &mut d.charger.mechanical),
                row("f_es_temperature", Number, |d| &mut d.charger.temperature),
                row("f_es_pressure", Number, |d| &mut d.charger.pressure),
            ],
        ],
        Kind::Engine => [
            vec![
                row("f_es_flow", Number, |d: &mut Duties| &mut d.engine.flow),
                row("f_es_ratio", Number, |d| &mut d.engine.pressure_ratio),
                row("f_es_hot", Number, |d| &mut d.engine.hot),
                row("f_es_compressor", Length, |d| &mut d.engine.compressor),
                row("f_es_turbine", Length, |d| &mut d.engine.turbine),
            ],
            vec![
                row("f_es_room", Length, |d: &mut Duties| &mut d.engine.room),
                row("f_es_temperature", Number, |d| &mut d.engine.temperature),
                row("f_es_pressure", Number, |d| &mut d.engine.pressure),
            ],
        ],
    }
}

/// The switch of a wheel and the name of its body; the wheels of a pump go
/// together.
fn names(part: Part) -> (&'static str, String) {
    let (key, body) = match part {
        Part::PumpWheel(k) => return ("f_es_make_wheels", format!("Wheel {}", k + 1)),
        Part::Fan => ("f_es_make_fan", "Fan"),
        Part::OutletVanes => ("f_es_make_outlet", "Outlet Vanes"),
        Part::Compressor => ("f_es_make_compressor", "Compressor"),
        Part::Diffuser => ("f_es_make_diffuser", "Diffuser"),
        Part::GuideVanes => ("f_es_make_guide", "Guide Vanes"),
        Part::Turbine => ("f_es_make_turbine", "Turbine"),
    };
    (key, body.to_owned())
}

/// The Stages dialog.
pub struct Stages {
    kind: Kind,
    duties: Duties,
    /// The switches that are off.
    left_out: Vec<&'static str>,
    train: Result<Train, &'static str>,
    preview: Mesh,
}

impl Default for Stages {
    fn default() -> Self {
        let mut made = Stages {
            kind: Kind::Pump,
            duties: Duties::default(),
            left_out: Vec::new(),
            train: Err("err_bw_duty"),
            preview: Mesh::default(),
        };
        made.design();
        made
    }
}

impl Stages {
    fn plan(&self) -> Plan {
        match self.kind {
            Kind::Pump => Plan::Pump(self.duties.pump),
            Kind::Fan => Plan::Fan(self.duties.fan),
            Kind::Charger => Plan::Charger(self.duties.charger),
            Kind::Engine => Plan::Engine(self.duties.engine),
        }
    }

    fn design(&mut self) {
        self.train = self.plan().design().map_err(report::sizing_error);
        let mut preview = Mesh::default();
        // The wheels of a pump are equal: drawn once.
        let mut drawn: Option<(&Placed, Mesh)> = None;
        for wheel in self.wanted() {
            let spec = &wheel.stage.sized.spec;
            if drawn.as_ref().is_none_or(|d| d.0.stage.sized.spec != *spec) {
                // A wheel that cannot be drawn is refused by its own update.
                drawn = spec::draft(spec).ok().map(|mesh| (wheel, mesh));
            }
            if let Some((_, mesh)) = &drawn {
                add(&mut preview, mesh, wheel.stage.at, wheel.reversed);
            }
        }
        self.preview = preview;
    }

    fn wheels(&self) -> &[Placed] {
        match &self.train {
            Ok(train) => &train.wheels,
            Err(_) => &[],
        }
    }

    /// The wheels to be made.
    fn wanted(&self) -> impl Iterator<Item = &Placed> {
        let wheels = self.wheels().iter();
        wheels.filter(|w| !self.left_out.contains(&names(w.part).0))
    }

    /// One switch for every kind of wheel in the row.
    fn switches(&self) -> Vec<&'static str> {
        let mut keys: Vec<_> = self.wheels().iter().map(|w| names(w.part).0).collect();
        keys.dedup();
        keys
    }

    fn figures(&self) -> Vec<Field> {
        let figures = self.train.iter().flat_map(|t| &t.figures);
        figures.map(|&(f, v)| figure_row(f, v)).collect()
    }

    fn warnings(&self, lang: Lang) -> String {
        let of = |wheel: &Placed| {
            let text = report::warnings(&wheel.stage.sized, lang);
            (!text.is_empty()).then(|| format!("{}: {text}", tr(lang, names(wheel.part).0)))
        };
        let mut all: Vec<String> = self.wanted().filter_map(of).collect();
        all.dedup();
        all.join("; ")
    }
}

fn figure_row(figure: Whole, value: f64) -> Field {
    let plain = Unit::Of(Quantity::Real);
    let (key, unit, digits) = match figure {
        Whole::Thrust => ("f_es_thrust", plain, 3),
        Whole::Speed => ("f_bw_rpm", plain, 5),
        Whole::Fuel => ("f_es_fuel", plain, 3),
        Whole::Exhaust => ("f_es_exhaust", plain, 4),
        Whole::CompressorEfficiency => ("f_es_compressor_efficiency", plain, 3),
        Whole::TurbineEfficiency => ("f_es_turbine_efficiency", plain, 3),
        Whole::JetSpeed => ("f_es_jet", plain, 3),
        Whole::Nozzle => ("f_es_nozzle", Unit::Length, 3),
        Whole::Power => ("f_bw_shaft_power", plain, 4),
        Whole::StageHead => ("f_es_stage_head", plain, 4),
        Whole::Efficiency => ("f_bw_efficiency", plain, 3),
        Whole::SpecificSpeed => ("f_bw_specific_speed", plain, 4),
        Whole::Delivery => ("f_es_delivery", plain, 4),
    };
    Field {
        key,
        value: FieldValue::Reading {
            value: report::rounded(value, digits),
            unit,
            approx: true,
        },
    }
}

/// Adds `more` at its place on the axis, turned over when `reversed`.
pub(super) fn add(mesh: &mut Mesh, more: &Mesh, at: f64, reversed: bool) {
    let side = if reversed { -1.0 } else { 1.0 };
    // Half a turn about X, as the placement of the feature.
    let placed = |p: DVec3| DVec3::new(p.x, side * p.y, side * p.z + at);
    for t in &more.tris {
        let [a, b, c] = t.p.map(placed);
        mesh.push_tri(a, b, c, t.face);
    }
    let first = mesh.edge_of.iter().max().map_or(0, |e| e + 1);
    mesh.edges.extend(more.edges.iter().map(|e| e.map(placed)));
    mesh.edge_of.extend(more.edge_of.iter().map(|e| e + first));
}

/// The part's own body while nothing is in it, else a new one, called
/// `name`.
pub(super) fn body_for(doc: &mut Document, name: &str) -> FeatureId {
    let free = doc.main_body().filter(|&main| {
        let mut features = doc.state.features.iter();
        !features.any(|f| f.id != main && doc.body_of(f.id) == Some(main))
    });
    let body = free.unwrap_or_else(|| doc.add_body());
    if free.is_none() && doc.state.features.iter().all(|f| f.name != name) {
        if let Some(f) = doc.feature_mut(body) {
            f.name = name.to_owned();
        }
    }
    body
}

/// The plane the back of a wheel stands on; the part's own at 0.
fn plane_at(doc: &mut Document, at: f64) -> Option<Reference> {
    if at == 0.0 {
        return None;
    }
    let plane = PlaneDef::Offset {
        plane: Reference::Frame(FrameRef::origin(FramePart::Xy)),
        offset: at,
        reversed: false,
    };
    let id = doc.add("Plane", FeatureKind::RefPlane(plane));
    Some(Reference::Plane(id))
}

impl Command for Stages {
    fn id(&self) -> &'static str {
        "stages"
    }

    fn prompt(&self) -> &'static str {
        "prompt_stages"
    }

    fn request(&self) -> Request {
        Request {
            pick: None,
            point: false,
            dialog: true,
        }
    }

    fn fields(&self) -> Vec<Field> {
        let [main, more] = numbers(self.kind);
        let shown = |rows: &[Row<Duties>]| -> Vec<Field> {
            rows.iter().map(|r| r.field(&self.duties)).collect()
        };
        let at = KINDS.iter().position(|k| *k == self.kind);
        let mut rows = vec![choice(KIND, KIND_NAMES, at)];
        rows.extend(shown(&main));
        if self.kind == Kind::Pump {
            rows.push(Field {
                key: COUNT,
                value: FieldValue::Integer {
                    value: i64::from(self.duties.pump.stages),
                    min: 1,
                    max: i64::from(MOST),
                },
            });
        }
        rows.extend(self.figures());
        let text = |key| Field {
            key,
            value: FieldValue::Text,
        };
        if self.train.is_err() {
            rows.push(text(NOTE));
        }
        if !self.warnings(Lang::En).is_empty() {
            rows.push(text(CHECK));
        }
        let made = |key| flag(key, !self.left_out.contains(&key));
        rows.extend(self.switches().into_iter().map(made));
        rows.push(more_heading());
        rows.extend(shown(&more));
        rows
    }

    fn text(&self, key: &str, lang: Lang) -> String {
        match (key, &self.train) {
            (CHECK, _) => self.warnings(lang),
            (NOTE, Err(why)) => tr(lang, why).to_owned(),
            _ => String::new(),
        }
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        match value {
            FieldValue::Bool(on) => {
                if let Some(k) = self.switches().into_iter().find(|k| *k == key) {
                    self.left_out.retain(|x| *x != k);
                    if !on {
                        self.left_out.push(k);
                    }
                }
            }
            FieldValue::Choice { selected, .. } if key == KIND => {
                self.kind = KINDS.get(selected).copied().unwrap_or(self.kind);
            }
            FieldValue::Integer { value, .. } if key == COUNT => {
                self.duties.pump.stages = value.clamp(1, i64::from(MOST)) as u32;
            }
            value => {
                let mut all = numbers(self.kind).into_iter().flatten();
                if let Some(r) = all.find(|r| r.key == key) {
                    r.take(&mut self.duties, value);
                }
            }
        }
        self.design();
    }

    fn preview(&self, _cx: &Cx) -> Option<Mesh> {
        Some(self.preview.clone())
    }

    fn ok_ready(&self) -> Option<Result<(), &'static str>> {
        let ready = self.train.as_ref().map(|_| ()).map_err(|why| *why);
        Some(ready.and(match self.wanted().next() {
            Some(_) => Ok(()),
            None => Err("err_es_none"),
        }))
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        if let Some(ready) = self.ok_ready() {
            ready?;
        }
        cx.doc.checkpoint();
        let mut last = None;
        // The wheels of a pump follow the first one.
        let mut first = None;
        for wheel in self.wanted() {
            let doc = &mut cx.doc;
            let plane = plane_at(doc, wheel.stage.at);
            let body = body_for(doc, &names(wheel.part).1);
            let equal = matches!(wheel.part, Part::PumpWheel(_));
            let made = BladedWheel {
                // Vanes behind a wheel have no duty of their own.
                duty: (wheel.part != Part::OutletVanes).then_some(wheel.stage.duty),
                plane,
                spec: wheel.stage.sized.spec.clone(),
                reversed: wheel.reversed,
                of: first.filter(|_| equal),
                ..BladedWheel::new(Default::default())
            };
            let kind = FeatureKind::BladedWheel(Box::new(made));
            let id = doc.add_to(Some(body), "Bladed Wheel", kind);
            first = first.or(Some(id));
            last = Some(id);
        }
        if let Some(id) = last {
            cx.select_only(id);
            cx.committed = Some(id);
        }
        Ok(Flow::Finish)
    }
}
