// SPDX-License-Identifier: AGPL-3.0-or-later
//! Gear, Rack and Cable Joint: two joints of a mechanism whose motions keep
//! a ratio (docs/design/kinematics.md "Gears", "Racks and cables").

use super::super::asm_pick::{choose, refusal_of, slot, Chosen};
use super::{joint_row, mechanism_in_use, select};
use crate::asm_constraint::{refresh, Element};
use crate::asm_flexible::AsBuilt;
use crate::command::{Command, Cx, Field, FieldValue, Flow, ListRow, Request, SelFilter, SelItem};
use crate::kinematics::machine::Machine;
use crate::kinematics::{JointId, JointKind, Mechanism, MechanismId};
use crate::naming::SubRef;
use crate::product::ComponentId;
use kangal_kernel::curve::Curve;

/// How the wheels mesh, in the order of the choice.
const MESH: &[&str] = &["kin_external", "kin_internal"];
const SIZES: [&str; 2] = ["f_kin_teeth_1", "f_kin_teeth_2"];
/// The first two wheels of a belt.
const RADII: [&str; 2] = ["f_kin_belt_radius_1", "f_kin_belt_radius_2"];
const CROSSED: &str = "f_kin_belt_crossed";

/// Which of the three a dialog makes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Couple {
    Gear,
    Rack,
    Cable,
}

impl Couple {
    /// Between joints 0 and 0, with the ratio a new one starts with.
    fn start(self) -> JointKind {
        match self {
            Couple::Gear => JointKind::Gear {
                first: 0,
                second: 0,
                sizes: [20.0, 40.0],
                internal: false,
                phase: 0.0,
            },
            Couple::Rack => JointKind::Rack {
                turn: 0,
                slide: 0,
                travel: 100.0,
                phase: 0.0,
            },
            Couple::Cable => JointKind::Cable {
                first: 0,
                second: 0,
                ratio: 1.0,
                phase: 0.0,
            },
        }
    }

    /// The two lists and the kind of joint each offers.
    fn lists(self) -> [(&'static str, JointKind); 2] {
        use JointKind::{Prismatic, Revolute};
        match self {
            Couple::Gear => [("f_kin_gear_1", Revolute), ("f_kin_gear_2", Revolute)],
            Couple::Rack => [("f_kin_pinion", Revolute), ("f_kin_rack", Prismatic)],
            Couple::Cable => [("f_kin_cable_1", Prismatic), ("f_kin_cable_2", Prismatic)],
        }
    }
}

/// The rows of the ratio of `kind`; none for a joint that is no couple.
pub(super) fn ratio_fields(kind: &JointKind) -> Vec<Field> {
    let field = |key, value| Field { key, value };
    match *kind {
        JointKind::Gear {
            sizes, internal, ..
        } => vec![
            field(SIZES[0], FieldValue::Number(sizes[0])),
            field(SIZES[1], FieldValue::Number(sizes[1])),
            field(
                "f_kin_mesh",
                FieldValue::Choice {
                    options: MESH,
                    selected: usize::from(internal),
                },
            ),
        ],
        JointKind::Rack { travel, .. } => {
            vec![field("f_kin_travel", FieldValue::Length(travel))]
        }
        JointKind::Cable { ratio, .. } => vec![field("f_kin_ratio", FieldValue::Number(ratio))],
        JointKind::Belt { radii, crossed, .. } => vec![
            field(RADII[0], FieldValue::Length(radii[0])),
            field(RADII[1], FieldValue::Length(radii[1])),
            field(CROSSED, FieldValue::Bool(crossed)),
        ],
        _ => Vec::new(),
    }
}

/// A row of [`ratio_fields`] changed.
pub(super) fn set_ratio(kind: &mut JointKind, key: &str, value: &FieldValue) {
    match (kind, value) {
        (JointKind::Gear { sizes, .. }, FieldValue::Number(v)) => {
            if let Some(i) = SIZES.iter().position(|k| *k == key) {
                sizes[i] = *v;
            }
        }
        (JointKind::Gear { internal, .. }, FieldValue::Choice { selected, .. })
            if key == "f_kin_mesh" =>
        {
            *internal = *selected == 1;
        }
        (JointKind::Rack { travel, .. }, FieldValue::Length(v)) if key == "f_kin_travel" => {
            *travel = *v;
        }
        (JointKind::Cable { ratio, .. }, FieldValue::Number(v)) if key == "f_kin_ratio" => {
            *ratio = *v;
        }
        (JointKind::Belt { radii, .. }, FieldValue::Length(v)) => {
            if let Some(i) = RADII.iter().position(|k| *k == key) {
                radii[i] = *v;
            }
        }
        (JointKind::Belt { crossed, .. }, FieldValue::Bool(on)) if key == CROSSED => {
            *crossed = *on;
        }
        _ => {}
    }
}

pub(super) fn check_ratio(kind: &JointKind) -> Result<(), &'static str> {
    let some = |v: f64| v.is_finite() && v != 0.0;
    match *kind {
        JointKind::Gear { sizes, .. } | JointKind::Belt { radii: sizes, .. }
            if !sizes.iter().all(|s| some(*s) && *s > 0.0) =>
        {
            Err("err_kin_sizes")
        }
        JointKind::Rack { travel: v, .. } | JointKind::Cable { ratio: v, .. } if !some(v) => {
            Err("err_kin_ratio")
        }
        _ => Ok(()),
    }
}

/// `kind`, a couple (of a belt its first two wheels), as the joints of `m` stand now.
pub(super) fn in_mesh(
    machine: &Machine,
    m: &Mechanism,
    mut kind: JointKind,
) -> Result<JointKind, &'static str> {
    let now = machine.phase(m, &kind)?;
    if let Some(phase) = kind.phase_mut() {
        *phase = now;
    }
    Ok(kind)
}

/// The boxes a wheel's circle is picked in, for its size.
const WHEELS: [&str; 2] = ["f_kin_wheel_1", "f_kin_wheel_2"];

/// The radius of the round face or circular edge `item` is, and its part.
pub(super) fn radius_of(
    cx: &Cx,
    item: &SelItem,
) -> Result<(Chosen, f64, ComponentId), &'static str> {
    const WHY: &str = "err_kin_wheel";
    let (chosen, part) = choose(cx, item)?;
    if let Some(Element::Cylinder { radius, .. }) = chosen.element {
        return Ok((chosen, radius, part));
    }
    let SelItem::Sub { feature, name } = item else {
        return Err(WHY);
    };
    let shape = cx.build.shapes.iter().find(|s| s.feature == *feature);
    let edge = shape.and_then(|s| match s.resolve(name) {
        Ok(SubRef::Edge(e)) => s.solid.edges.get(e),
        _ => None,
    });
    match edge.map(|e| &e.curve) {
        Some(Curve::Circle(c)) => Ok((chosen, c.radius, part)),
        _ => Err(WHY),
    }
}

pub struct CoupleDialog {
    couple: Couple,
    /// The circles the sizes were taken from, and the box the next pick
    /// goes to.
    wheels: [Option<Chosen>; 2],
    active: usize,
    refused: Option<&'static str>,
    mechanism: Option<MechanismId>,
    /// The joints each list offers and their rows.
    joints: [Vec<(JointId, ListRow)>; 2],
    chosen: [Option<usize>; 2],
    /// The ratio, between no joints yet.
    kind: JointKind,
}

impl CoupleDialog {
    pub fn new(couple: Couple) -> Self {
        CoupleDialog {
            couple,
            wheels: Default::default(),
            active: 0,
            refused: None,
            mechanism: None,
            joints: Default::default(),
            chosen: [None; 2],
            kind: couple.start(),
        }
    }

    /// The boxes it has: a gear's two wheels, a rack's pinion.
    fn boxes(&self) -> &'static [&'static str] {
        match self.couple {
            Couple::Gear => &WHEELS,
            Couple::Rack => &WHEELS[..1],
            Couple::Cable => &[],
        }
    }

    /// Takes the size of wheel `i` from its pitch radius.
    fn take_radius(&mut self, i: usize, radius: f64) {
        match &mut self.kind {
            JointKind::Gear { sizes, .. } => sizes[i] = radius,
            JointKind::Rack { travel, .. } => {
                *travel = (std::f64::consts::TAU * radius).copysign(*travel);
            }
            _ => {}
        }
    }

    fn list(&self, key: &str) -> Option<usize> {
        self.couple.lists().iter().position(|(k, _)| *k == key)
    }
}

impl Command for CoupleDialog {
    fn id(&self) -> &'static str {
        self.kind.command()
    }

    /// What there is to do; with one of the two joints still open, which.
    fn prompt(&self) -> &'static str {
        match (self.chosen, self.couple) {
            ([None, Some(_)], Couple::Rack) => return "prompt_kin_pinion_open",
            ([Some(_), None], Couple::Rack) => return "prompt_kin_rack_open",
            ([None, Some(_)], _) => return "prompt_kin_first_open",
            ([Some(_), None], _) => return "prompt_kin_second_open",
            _ => {}
        }
        match self.couple {
            Couple::Gear => "prompt_kin_gear",
            Couple::Rack => "prompt_kin_rack",
            Couple::Cable => "prompt_kin_cable",
        }
    }

    fn request(&self) -> Request {
        Request {
            pick: (!self.boxes().is_empty()).then_some(SelFilter::AsmElement),
            point: false,
            dialog: true,
        }
    }

    fn begin(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        self.mechanism = mechanism_in_use(cx);
        let (Some(p), Some(built)) = (cx.doc.product(), AsBuilt::of(cx)) else {
            return Err("err_asm_not_product");
        };
        let Some(m) = self.mechanism.and_then(|id| p.mechanism(id)) else {
            return Ok(Flow::Continue);
        };
        let lists = self.couple.lists();
        self.joints = lists.map(|(_, kind)| {
            let fit = m.joints.iter().filter(|j| j.kind == kind);
            fit.map(|j| (j.id, joint_row(p, &built, j, ""))).collect()
        });
        // Where there is nothing to choose.
        self.chosen = if lists[0].1 == lists[1].1 {
            let two = self.joints[0].len() == 2;
            [two.then_some(0), two.then_some(1)]
        } else {
            [0, 1].map(|i| (self.joints[i].len() == 1).then_some(0))
        };
        Ok(Flow::Continue)
    }

    fn fields(&self) -> Vec<Field> {
        let list = |i: usize| Field {
            key: self.couple.lists()[i].0,
            value: FieldValue::List {
                rows: self.joints[i].len(),
                selected: self.chosen[i],
            },
        };
        let mut out = vec![list(0), list(1)];
        out.extend(self.boxes().iter().enumerate().map(|(i, key)| Field {
            key,
            value: slot(self.wheels[i].as_ref(), self.active == i),
        }));
        out.extend(ratio_fields(&self.kind));
        out
    }

    fn rows(&self, key: &str) -> Vec<ListRow> {
        self.list(key).map_or_else(Vec::new, |i| {
            self.joints[i].iter().map(|(_, r)| r.clone()).collect()
        })
    }

    fn select_row(&mut self, _cx: &mut Cx, key: &str, row: Option<usize>) {
        if let Some(i) = self.list(key) {
            self.chosen[i] = row.filter(|r| *r < self.joints[i].len());
        }
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        let wheel = WHEELS.iter().position(|k| *k == key);
        if let (Some(i), FieldValue::Slot { filled, .. }) = (wheel, value) {
            self.active = i;
            if filled.is_none() {
                self.wheels[i] = None;
            }
            return;
        }
        // A size typed is no longer the circle's.
        match SIZES.iter().position(|k| *k == key) {
            Some(i) => self.wheels[i] = None,
            None if key == "f_kin_travel" => self.wheels[0] = None,
            None => {}
        }
        set_ratio(&mut self.kind, key, &value);
    }

    fn pick(&mut self, cx: &mut Cx, item: &SelItem) -> Flow {
        self.refused = None;
        match radius_of(cx, item) {
            Ok((chosen, radius, _)) => {
                self.take_radius(self.active, radius);
                self.wheels[self.active] = Some(chosen);
                self.active = (self.active + 1) % self.boxes().len().max(1);
            }
            Err(why) => self.refused = Some(why),
        }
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

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        let id = |i: usize| Some(self.joints[i].get(self.chosen[i]?)?.0);
        let two = id(0).zip(id(1)).filter(|(a, b)| a != b);
        let (a, b) = two.ok_or(match self.couple {
            Couple::Gear => "err_kin_gear_two",
            Couple::Rack => "err_kin_rack_two",
            Couple::Cable => "err_kin_cable_two",
        })?;
        check_ratio(&self.kind)?;
        let to = self.mechanism.ok_or("err_kin_no_mechanism")?;
        let p = cx.doc.product().ok_or("err_asm_not_product")?;
        let m = p.mechanism(to).ok_or("err_kin_no_mechanism")?;
        let built = AsBuilt::of(cx).ok_or("err_asm_not_product")?;
        let machine = Machine::new(p, &built, m);
        let kind = in_mesh(&machine, m, self.kind.between(a, b))?;
        cx.doc.checkpoint();
        let made = cx
            .doc
            .product_mut()
            .and_then(|p| p.add_joint(to, kind, Vec::new(), Vec::new()));
        refresh(cx);
        if let Some(id) = made {
            select(cx, id);
        }
        Ok(Flow::Finish)
    }
}
