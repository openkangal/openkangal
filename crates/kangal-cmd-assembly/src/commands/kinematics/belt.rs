// SPDX-License-Identifier: AGPL-3.0-or-later
//! Belt Joint: a belt or a chain over wheels that turn in revolute joints
//! (docs/design/kinematics.md "Belts"). The wheels are picked in the order the
//! belt runs over them; the window tells how long it is, and how far the last
//! wheel has to move for a length wanted.

use super::super::asm_pick::{refusal_of, slot, Chosen};
use super::couple::radius_of;
use super::{mechanism_in_use, select};
use crate::asm_constraint::refresh;
use crate::asm_flexible::AsBuilt;
use crate::command::{
    number_text, Command, Cx, Field, FieldValue, Flow, ListRow, Request, SelFilter, SelItem, Unit,
};
use crate::i18n::{tr, Lang};
use crate::kinematics::analysis::part_name;
use crate::kinematics::belt::{moved_for, round, BeltWheel, Circle, LITTLE};
use crate::kinematics::machine::Machine;
use crate::kinematics::{Joint, JointId, JointKind, Mechanism, MechanismId};
use crate::product::ComponentId;
use crate::units::{NumberFormat, Quantity};
use glam::DVec3;

const PICK: &str = "f_kin_belt_pick";
const WHEELS: &str = "f_kin_belt_wheels";
const RADIUS: &str = "f_kin_belt_radius";
const OUTSIDE: &str = "f_kin_belt_outside";
const REMOVE: &str = "f_kin_belt_remove";
const LENGTH: &str = "f_kin_belt_length";
const GIVEN: &str = "f_kin_belt_given";
const WANTED: &str = "f_kin_belt_wanted";
const NOTE: &str = "f_kin_belt_note";

/// Wheels that lie beside each other by more are told, mm.
const BESIDE: f64 = 0.01;

/// A wheel picked: its joint and what it is called.
struct Picked {
    joint: JointId,
    name: String,
    radius: f64,
    outside: bool,
}

#[derive(Default)]
pub struct BeltDialog {
    mechanism: Option<MechanismId>,
    machine: Option<Machine>,
    wheels: Vec<Picked>,
    /// The face picked last.
    last: Option<Chosen>,
    chosen: Option<usize>,
    /// The length the belt is to have; `None`: any.
    wanted: Option<f64>,
    format: NumberFormat,
    refused: Option<&'static str>,
}

/// The revolute joint of `m` that part `part` turns in about the line through
/// `at` along `axis`.
fn turns_in(
    machine: &Machine,
    m: &Mechanism,
    part: ComponentId,
    (at, axis): (DVec3, DVec3),
) -> Option<JointId> {
    let own = m.joints.iter().filter(|j| {
        j.kind == JointKind::Revolute && j.parts.contains(&part) && m.fixed != Some(part)
    });
    let mut own = own.filter(|j| {
        machine.turns_about(j.id).is_some_and(|(p, d)| {
            d.cross(axis).length() < 1e-6 && (at - p).cross(d).length() < 1e-3
        })
    });
    own.next().map(|j| j.id)
}

impl BeltDialog {
    pub fn new() -> Self {
        BeltDialog::default()
    }

    /// The joint as the rows have it, meshing nowhere yet.
    fn joint(&self) -> Result<(JointKind, Vec<BeltWheel>), &'static str> {
        let [one, two, more @ ..] = &self.wheels[..] else {
            return Err("err_kin_belt_two");
        };
        let kind = JointKind::Belt {
            first: one.joint,
            second: two.joint,
            radii: [one.radius, two.radius],
            crossed: two.outside,
            phase: 0.0,
        };
        let wheel = |w: &Picked| BeltWheel {
            joint: w.joint,
            radius: w.radius,
            outside: w.outside,
            phase: 0.0,
        };
        Ok((kind, more.iter().map(wheel).collect()))
    }

    /// The wheels in the plane of the belt, and how far they lie beside each
    /// other.
    fn circles(&self) -> Result<(Vec<Circle>, f64), &'static str> {
        let (kind, wheels) = self.joint()?;
        let machine = self.machine.as_ref().ok_or("err_kin_no_mechanism")?;
        machine.belt_wheels(&Joint::belt_of(kind, wheels))
    }

    fn take(&mut self, cx: &Cx, item: &SelItem) -> Result<(), &'static str> {
        const WHY: &str = "err_kin_belt_joint";
        let (chosen, radius, part) = radius_of(cx, item)?;
        let p = cx.doc.product().ok_or("err_asm_not_product")?;
        let m = self.mechanism.and_then(|id| p.mechanism(id));
        let line = chosen.element.as_ref().and_then(|e| e.axis()).ok_or(WHY)?;
        let machine = self.machine.as_ref().ok_or("err_kin_no_mechanism")?;
        let joint = m
            .and_then(|m| turns_in(machine, m, part, line))
            .ok_or(WHY)?;
        let built = AsBuilt::of(cx).ok_or("err_asm_not_product")?;
        match self.wheels.iter().position(|w| w.joint == joint) {
            // Another circle of a wheel gives its radius.
            Some(i) => {
                self.wheels[i].radius = radius;
                self.chosen = Some(i);
            }
            None => {
                self.wheels.push(Picked {
                    joint,
                    name: part_name(p, &built, part),
                    radius,
                    outside: false,
                });
                self.chosen = Some(self.wheels.len() - 1);
            }
        }
        self.last = Some(chosen);
        Ok(())
    }

    fn note(&self, lang: Lang) -> String {
        let circles = self.circles();
        let made = circles.and_then(|(c, beside)| Ok((round(&c)?, c, beside)));
        let (belt, circles, beside) = match made {
            Ok(made) => made,
            Err(why) => return tr(lang, why).to_owned(),
        };
        let mm = |v: f64| self.format.result(Quantity::Length, v);
        let mut out = Vec::new();
        let least = belt.wraps.iter().copied().fold(f64::INFINITY, f64::min);
        if least < LITTLE {
            let at = belt.wraps.iter().position(|w| *w == least).unwrap_or(0);
            out.push(
                tr(lang, "kin_belt_little")
                    .replacen("{wheel}", &self.wheels[at].name, 1)
                    .replacen("{}", &number_text(least.to_degrees(), 1), 1),
            );
        }
        if beside > BESIDE {
            out.push(tr(lang, "kin_belt_beside").replacen("{}", &mm(beside), 1));
        }
        if let Some(wanted) = self.wanted {
            out.push(match moved_for(&circles, wanted) {
                Some(way) => tr(lang, "kin_belt_move").replacen("{}", &mm(way.length()), 1),
                None => tr(lang, "kin_belt_no_place").to_owned(),
            });
        }
        out.join(" ")
    }
}

impl Command for BeltDialog {
    fn id(&self) -> &'static str {
        "kin_belt"
    }

    fn prompt(&self) -> &'static str {
        "prompt_kin_belt"
    }

    fn request(&self) -> Request {
        Request {
            pick: Some(SelFilter::AsmElement),
            point: false,
            dialog: true,
        }
    }

    fn sync(&mut self, cx: &mut Cx) {
        self.format = cx.options.reading_format();
    }

    fn begin(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        self.sync(cx);
        self.mechanism = mechanism_in_use(cx);
        let (Some(p), Some(built)) = (cx.doc.product(), AsBuilt::of(cx)) else {
            return Err("err_asm_not_product");
        };
        let m = self.mechanism.and_then(|id| p.mechanism(id));
        self.machine = m.map(|m| Machine::new(p, &built, m));
        Ok(Flow::Continue)
    }

    fn fields(&self) -> Vec<Field> {
        let field = |key, value| Field { key, value };
        let mut out = vec![
            field(PICK, slot(self.last.as_ref(), true)),
            field(
                WHEELS,
                FieldValue::List {
                    rows: self.wheels.len(),
                    selected: self.chosen,
                },
            ),
        ];
        if let Some(i) = self.chosen {
            let w = &self.wheels[i];
            out.push(field(RADIUS, FieldValue::Length(w.radius)));
            if i > 0 {
                out.push(field(OUTSIDE, FieldValue::Bool(w.outside)));
            }
            out.push(field(REMOVE, FieldValue::Button { enabled: true }));
        }
        if self.wheels.len() < 2 {
            return out;
        }
        if let Ok(belt) = self.circles().and_then(|(c, _)| round(&c)) {
            let reading = FieldValue::Reading {
                value: belt.length,
                unit: Unit::Length,
                approx: false,
            };
            out.push(field(LENGTH, reading));
        }
        out.push(field(GIVEN, FieldValue::Bool(self.wanted.is_some())));
        if let Some(v) = self.wanted {
            out.push(field(WANTED, FieldValue::Length(v)));
        }
        if !self.note(Lang::En).is_empty() {
            out.push(field(NOTE, FieldValue::Text));
        }
        out
    }

    fn rows(&self, _key: &str) -> Vec<ListRow> {
        let row = |w: &Picked| {
            let radius = self.format.text(Quantity::Length, w.radius);
            ListRow::plain(&format!("{}: {radius}", w.name))
        };
        self.wheels.iter().map(row).collect()
    }

    fn text(&self, key: &str, lang: Lang) -> String {
        match key {
            NOTE => self.note(lang),
            _ => String::new(),
        }
    }

    fn select_row(&mut self, _cx: &mut Cx, _key: &str, row: Option<usize>) {
        self.chosen = row.filter(|r| *r < self.wheels.len());
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        let chosen = self.chosen;
        let wheel = chosen.and_then(|i| self.wheels.get_mut(i));
        match (key, value, wheel) {
            (RADIUS, FieldValue::Length(v), Some(w)) => w.radius = v,
            (OUTSIDE, FieldValue::Bool(on), Some(w)) => w.outside = on,
            (GIVEN, FieldValue::Bool(on), _) => {
                let now = self.circles().and_then(|(c, _)| round(&c));
                self.wanted = on.then(|| now.map_or(0.0, |r| r.length));
            }
            (WANTED, FieldValue::Length(v), _) => self.wanted = Some(v),
            _ => {}
        }
    }

    fn press(&mut self, _cx: &mut Cx, key: &str) -> Result<Flow, &'static str> {
        if let (REMOVE, Some(i)) = (key, self.chosen.take()) {
            self.wheels.remove(i);
            // The first wheel lies inside by itself.
            if let Some(first) = self.wheels.first_mut() {
                first.outside = false;
            }
        }
        Ok(Flow::Continue)
    }

    fn pick(&mut self, cx: &mut Cx, item: &SelItem) -> Flow {
        self.refused = self.take(cx, item).err();
        Flow::Continue
    }

    fn take_refusal(&mut self) -> Option<&'static str> {
        self.refused.take()
    }

    fn refusal(&self, cx: &Cx, item: &SelItem) -> Option<&'static str> {
        refusal_of(cx, item)
    }

    fn prefers(&self, cx: &Cx, item: &SelItem) -> bool {
        radius_of(cx, item).is_ok()
    }

    fn holds_pick(&self) -> bool {
        true
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        let (circles, _) = self.circles()?;
        round(&circles)?;
        let (kind, wheels) = self.joint()?;
        let to = self.mechanism.ok_or("err_kin_no_mechanism")?;
        let machine = self.machine.as_ref().ok_or("err_kin_no_mechanism")?;
        let p = cx.doc.product().ok_or("err_asm_not_product")?;
        let m = p.mechanism(to).ok_or("err_kin_no_mechanism")?;
        let kind = super::couple::in_mesh(machine, m, kind)?;
        let wheels = machine.belt_phases(m, &Joint::belt_of(kind, wheels))?;
        cx.doc.checkpoint();
        let made = cx.doc.product_mut().and_then(|p| {
            let id = p.add_joint(to, kind, Vec::new(), Vec::new())?;
            p.joint_mut(id)?.wheels = wheels;
            Some(id)
        });
        refresh(cx);
        if let Some(id) = made {
            select(cx, id);
        }
        Ok(Flow::Finish)
    }
}
