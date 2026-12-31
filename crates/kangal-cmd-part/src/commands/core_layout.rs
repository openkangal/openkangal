// SPDX-License-Identifier: AGPL-3.0-or-later
//! Choke or Transformer (Part Design, docs/design/chokes.md): the smallest core
//! that does what is asked, with its turns, gap, wire, heat and warmth. OK
//! draws core and coils as bodies of their own, each a sketch and a pad, with
//! their materials.

use super::stages::body_for;
use crate::command::{more_heading, Command, Cx, Field, FieldValue, Flow, ListRow, Request};
use crate::doc::{Extrusion, FeatureId, FeatureKind};
use crate::i18n::Lang;
use crate::material::{self, Target};
use crate::sketch::{Sketch, SketchEntity, Support};
use crate::units::Quantity;
use kangal_kernel::geom::{Mesh, Plane};
use kangal_kernel::prism::prism;
use kangal_kernel::profile::{find_loops, regions};
use kangal_kernel::tess::preview_mesh;
use kangal_machine::wound_core::{
    wound_core, Asked, CoreLoss, Drawn, Duty, Found, Lies, Piece, Role, Size,
};

const KIND: &str = "f_cl_kind";
const INDUCTANCE: &str = "f_cl_inductance";
const CURRENT: &str = "f_cl_current";
const RIPPLE: &str = "f_cl_ripple";
const VOLTAGE: &str = "f_cl_voltage";
const OUT: &str = "f_cl_out";
const LOAD: &str = "f_cl_load";
const FREQUENCY: &str = "f_cl_frequency";
const WARMER: &str = "f_cl_warmer";
const CHOICE: &str = "f_cl_choice";
const TABLE: &str = "f_cl_table";
const NOTE: &str = "f_cl_note";
const STATE: &str = "f_cl_state";
const AROUND: &str = "f_cl_around";
const FLUX: &str = "f_cl_flux";
const PERMEABILITY: &str = "f_cl_permeability";
const LOSS: &str = "f_cl_loss";
const OF_FREQUENCY: &str = "f_cl_of_frequency";
const OF_FLUX: &str = "f_cl_of_flux";
const FILLED: &str = "f_cl_filled";
const OWN: &str = "f_cl_own";
const LEG: &str = "f_cl_leg";
const DEEP: &str = "f_cl_deep";
const HIGH: &str = "f_cl_high";
const WIDE: &str = "f_cl_wide";

const KINDS: &[&str] = &["cl_choke", "cl_transformer"];
const FERRITE: &str = "Ferrite MnZn for power";
const COPPER: &str = "Copper Cu-ETP";
/// V·s/mm² in a tesla, H in a mH, W/mm³ in a W/cm³.
const TESLA: f64 = 1e-6;
const MILLI: f64 = 1e-3;
const PER_CM: f64 = 1e-3;

/// The Choke or Transformer dialog.
pub struct CoreLayoutCommand {
    transformer: bool,
    /// mH, A, A from lowest to highest.
    choke: [f64; 3],
    /// V, V, A.
    turned: [f64; 3],
    /// All but the duty and the size.
    asked: Asked,
    own: bool,
    size: Size,
    /// Which of the cores found.
    chosen: usize,
    format: crate::units::NumberFormat,
    made: Option<(Asked, Result<Vec<Found>, String>)>,
    shown: Option<Mesh>,
}

impl Default for CoreLayoutCommand {
    fn default() -> Self {
        CoreLayoutCommand {
            transformer: false,
            choke: [0.1, 5.0, 2.0],
            turned: [300.0, 12.0, 5.0],
            asked: Asked {
                duty: Duty::Choke {
                    inductance: 1e-4,
                    current: 5.0,
                    ripple: 2.0,
                },
                frequency: 1e5,
                flux: 0.3 * TESLA,
                permeability: 2200.0,
                // Of a MnZn ferrite for power at room temperature, by the sheet
                // of measured losses named in the design note.
                loss: CoreLoss {
                    density: 0.67 * PER_CM,
                    frequency: 1e5,
                    flux: 0.2 * TESLA,
                    powers: [1.63, 2.25],
                },
                filled: 0.4,
                around: 40.0,
                warmer: 40.0,
                size: None,
            },
            own: false,
            size: Size {
                leg: 10.0,
                deep: 10.0,
                high: 22.0,
                wide: 8.0,
            },
            chosen: 0,
            format: Default::default(),
            made: None,
            shown: None,
        }
    }
}

fn entity(p: &Piece) -> SketchEntity {
    match *p {
        Piece::Line([a, b]) => SketchEntity::Line {
            a: a.into(),
            b: b.into(),
        },
        Piece::Arc { centre, ends } => SketchEntity::Arc {
            center: centre.into(),
            start: ends[0].into(),
            end: ends[1].into(),
        },
    }
}

fn entities(d: &Drawn) -> Vec<SketchEntity> {
    d.loops.iter().flatten().map(entity).collect()
}

fn plane(d: &Drawn) -> Plane {
    match d.lies {
        Lies::Upright => Plane::ZX,
        Lies::Flat => Plane::XY,
    }
}

fn shown(f: &Found) -> Mesh {
    let mut out = Mesh::default();
    for d in f.drawn() {
        let all = regions(&find_loops(&entities(&d), 1e-6));
        let half = 0.5 * d.thick;
        out.join(preview_mesh(&prism(&plane(&d), &all, -half, half).0));
    }
    out
}

fn draw(cx: &mut Cx, f: &Found) -> Option<FeatureId> {
    let doc = &mut cx.doc;
    let base = |wanted: Plane| {
        let mut all = doc.state.features.iter();
        let found = all.find(|f| matches!(&f.kind, FeatureKind::Plane(p) if *p == wanted));
        found.map(|f| f.id)
    };
    let drawn = f.drawn();
    let planes: Option<Vec<FeatureId>> = drawn.iter().map(|d| base(plane(d))).collect();
    let mut last = None;
    for (d, plane) in drawn.iter().zip(planes?) {
        let (name, material) = match d.role {
            Role::Core => ("Core", FERRITE),
            Role::First => ("First Coil", COPPER),
            Role::Second => ("Second Coil", COPPER),
        };
        let body = body_for(doc, name);
        let mut sketch = Sketch::new(Support::Plane(plane));
        for e in entities(d) {
            sketch.add(e);
        }
        let sketch = doc.add_to(Some(body), "Sketch", FeatureKind::Sketch(sketch));
        if let Some(f) = doc.feature_mut(sketch) {
            f.hidden = true;
        }
        let mut pad = Extrusion::new(sketch, 0.5 * d.thick);
        pad.mirrored = true;
        last = Some(doc.add_to(Some(body), "Pad", FeatureKind::Pad(pad)));
        doc.state
            .materials
            .set(Target::Body(body), material::builtin(material));
    }
    last
}

fn row(key: &'static str, value: FieldValue) -> Field {
    Field { key, value }
}

fn number(key: &'static str, value: f64) -> Field {
    row(key, FieldValue::Number(value))
}

impl CoreLayoutCommand {
    fn wishes(&self) -> Asked {
        let duty = match self.transformer {
            false => {
                let [inductance, current, ripple] = self.choke;
                Duty::Choke {
                    inductance: MILLI * inductance,
                    current,
                    ripple,
                }
            }
            true => {
                let [voltage, out, load] = self.turned;
                Duty::Transformer { voltage, out, load }
            }
        };
        Asked {
            duty,
            size: self.own.then_some(self.size),
            ..self.asked
        }
    }

    fn all(&self) -> &[Found] {
        match &self.made {
            Some((_, Ok(all))) => all,
            _ => &[],
        }
    }

    fn found(&self) -> Option<&Found> {
        self.all().get(self.chosen)
    }

    fn update(&mut self) {
        let asked = self.wishes();
        if self.made.as_ref().is_some_and(|m| m.0 == asked) {
            return;
        }
        self.made = Some((asked, wound_core(&asked).map_err(|e| e.to_string())));
        self.choose(0);
    }

    fn choose(&mut self, i: usize) {
        self.chosen = i;
        self.shown = self.found().map(shown);
    }

    /// One line for each core that does it.
    fn cores(&self) -> Vec<ListRow> {
        let q = |of, v| self.format.text(of, v);
        let one = |f: &Found| {
            let s = f.size;
            ListRow::plain(format!(
                "Leg {} x {}, {} high, {} wide: {}, {} K warmer",
                q(Quantity::Length, s.leg),
                q(Quantity::Length, s.deep),
                q(Quantity::Length, s.high + s.leg),
                q(Quantity::Length, 2.0 * (s.leg + s.wide)),
                q(Quantity::Power, f.copper + f.core),
                f.warmer.round()
            ))
        };
        self.all().iter().map(one).collect()
    }

    /// What the chosen core has.
    fn table(&self, f: &Found) -> Vec<ListRow> {
        let q = |of, v| self.format.text(of, v);
        let mut out = Vec::new();
        for (i, c) in f.coils.iter().enumerate() {
            let which = match f.coils.len() {
                1 => "Coil",
                _ => ["First coil", "Second coil"][i.min(1)],
            };
            out.push(format!(
                "{which}: {} turns of {} x {} copper, {}, {:.2} times that for the alternating part",
                c.turns,
                c.wire.count,
                q(Quantity::Length, c.wire.diameter),
                q(Quantity::Resistance, c.resistance),
                c.factor
            ));
        }
        if f.gap > 0.0 {
            out.push(format!(
                "Gap in the middle leg: {}",
                q(Quantity::Length, f.gap)
            ));
        }
        out.push(format!(
            "Highest flux density: {}",
            q(Quantity::FluxDensity, f.flux / TESLA)
        ));
        out.push(format!(
            "Inductance: {}",
            q(Quantity::Inductance, f.inductance / MILLI)
        ));
        if let Some(l) = f.leakage {
            out.push(format!(
                "Of it between the coils: {}",
                q(Quantity::Inductance, l / MILLI)
            ));
        }
        out.push(format!(
            "Heat of copper and core: {}, {}",
            q(Quantity::Power, f.copper),
            q(Quantity::Power, f.core)
        ));
        out.into_iter().map(ListRow::plain).collect()
    }
}

impl Command for CoreLayoutCommand {
    fn id(&self) -> &'static str {
        "core_layout"
    }

    fn prompt(&self) -> &'static str {
        "prompt_core_layout"
    }

    fn request(&self) -> Request {
        Request {
            pick: None,
            point: false,
            dialog: true,
        }
    }

    fn fields(&self) -> Vec<Field> {
        let a = &self.asked;
        let mut out = vec![row(
            KIND,
            FieldValue::Choice {
                options: KINDS,
                selected: usize::from(self.transformer),
            },
        )];
        out.extend(match self.transformer {
            false => [
                number(INDUCTANCE, self.choke[0]),
                number(CURRENT, self.choke[1]),
                number(RIPPLE, self.choke[2]),
            ],
            true => [
                number(VOLTAGE, self.turned[0]),
                number(OUT, self.turned[1]),
                number(LOAD, self.turned[2]),
            ],
        });
        out.push(number(FREQUENCY, a.frequency));
        out.push(number(WARMER, a.warmer));
        if let Some((_, Err(_))) = &self.made {
            out.push(row(STATE, FieldValue::Text));
        }
        if let Some(f) = self.found() {
            let list = |rows, selected| FieldValue::List { rows, selected };
            out.push(row(CHOICE, list(self.all().len(), Some(self.chosen))));
            out.push(row(TABLE, list(self.table(f).len(), None)));
            out.push(row(NOTE, FieldValue::Text));
        }
        out.extend([
            more_heading(),
            number(AROUND, a.around),
            number(FLUX, a.flux / TESLA),
            number(PERMEABILITY, a.permeability),
            number(LOSS, a.loss.density / PER_CM),
            number(OF_FREQUENCY, a.loss.powers[0]),
            number(OF_FLUX, a.loss.powers[1]),
            number(FILLED, a.filled),
            row(OWN, FieldValue::Bool(self.own)),
        ]);
        if self.own {
            let s = &self.size;
            let sides = [(LEG, s.leg), (DEEP, s.deep), (HIGH, s.high), (WIDE, s.wide)];
            out.extend(sides.map(|(key, v)| row(key, FieldValue::Length(v))));
        }
        out
    }

    fn field_quantity(&self, key: &str) -> Option<Quantity> {
        Some(match key {
            INDUCTANCE => Quantity::Inductance,
            CURRENT | RIPPLE | LOAD => Quantity::Current,
            VOLTAGE | OUT => Quantity::Voltage,
            FREQUENCY => Quantity::Frequency,
            FLUX => Quantity::FluxDensity,
            LOSS => Quantity::HeatDensity,
            _ => return None,
        })
    }

    fn rows(&self, key: &str) -> Vec<ListRow> {
        match (key, self.found()) {
            (CHOICE, _) => self.cores(),
            (TABLE, Some(f)) => self.table(f),
            _ => Vec::new(),
        }
    }

    fn text(&self, key: &str, lang: Lang) -> String {
        match (key, &self.made) {
            (STATE, Some((_, Err(why)))) => why.clone(),
            (NOTE, _) => crate::i18n::tr(lang, "cl_note").to_owned(),
            _ => String::new(),
        }
    }

    fn sync(&mut self, cx: &mut Cx) {
        self.format = cx.options.reading_format();
        self.update();
    }

    fn ok_ready(&self) -> Option<Result<(), &'static str>> {
        let made = self.made.as_ref()?;
        Some(made.1.as_ref().map(|_| ()).map_err(|_| "err_cl_none"))
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        if key == CHOICE {
            match value {
                FieldValue::List {
                    selected: Some(i), ..
                } if i < self.all().len() => self.choose(i),
                _ => {}
            }
            return;
        }
        let a = &mut self.asked;
        match (key, value) {
            (KIND, FieldValue::Choice { selected, .. }) => self.transformer = selected == 1,
            (OWN, FieldValue::Bool(on)) => self.own = on,
            (LEG, FieldValue::Length(v)) => self.size.leg = v,
            (DEEP, FieldValue::Length(v)) => self.size.deep = v,
            (HIGH, FieldValue::Length(v)) => self.size.high = v,
            (WIDE, FieldValue::Length(v)) => self.size.wide = v,
            (INDUCTANCE, FieldValue::Number(v)) => self.choke[0] = v,
            (CURRENT, FieldValue::Number(v)) => self.choke[1] = v,
            (RIPPLE, FieldValue::Number(v)) => self.choke[2] = v,
            (VOLTAGE, FieldValue::Number(v)) => self.turned[0] = v,
            (OUT, FieldValue::Number(v)) => self.turned[1] = v,
            (LOAD, FieldValue::Number(v)) => self.turned[2] = v,
            (FREQUENCY, FieldValue::Number(v)) => a.frequency = v,
            (WARMER, FieldValue::Number(v)) => a.warmer = v,
            (AROUND, FieldValue::Number(v)) => a.around = v,
            (FLUX, FieldValue::Number(v)) => a.flux = v * TESLA,
            (PERMEABILITY, FieldValue::Number(v)) => a.permeability = v,
            (LOSS, FieldValue::Number(v)) => a.loss.density = v * PER_CM,
            (OF_FREQUENCY, FieldValue::Number(v)) => a.loss.powers[0] = v,
            (OF_FLUX, FieldValue::Number(v)) => a.loss.powers[1] = v,
            (FILLED, FieldValue::Number(v)) => a.filled = v,
            _ => {}
        }
    }

    fn preview(&self, _cx: &Cx) -> Option<Mesh> {
        self.shown.clone()
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        self.update();
        let Some(f) = self.found().cloned() else {
            return Err("err_cl_none");
        };
        cx.doc.checkpoint();
        let last = draw(cx, &f).ok_or("err_cl_none")?;
        cx.select_only(last);
        cx.committed = Some(last);
        Ok(Flow::Finish)
    }
}
