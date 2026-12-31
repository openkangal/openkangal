// SPDX-License-Identifier: AGPL-3.0-or-later
//! The joints two parts make with each other (all but gears, racks and
//! cables): two parts and the
//! elements of them the joint holds together (docs/design/kinematics.md
//! "Making a joint"). OK writes the assembly constraints that hold it,
//! brings the parts together and adds the joint to the mechanism.

use super::super::asm_pick::{choose, choose_stored, refusal_of, slot, Chosen, Picked};
use super::limits::Limits;
use super::{mechanism_in_use, select};
use crate::asm_constraint::{measure, refresh, AngleMode, ConstraintKind, Element, ElementRef};
use crate::asm_constraint::{Member, Orientation};
use crate::asm_flexible::AsBuilt;
use crate::command::{Command, Cx, Field, FieldValue, Flow, Pick, Request, SelFilter, SelItem};
use crate::kinematics::machine::Machine;
use crate::kinematics::{keep, JointKind};
use crate::product::{component_of, view_id, ComponentId, Placement, Product};

/// What a pair of boxes takes, one element of each part.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Need {
    Line,
    Plane,
    Point,
}

impl Need {
    fn boxes(self) -> [&'static str; 2] {
        match self {
            Need::Line => ["f_kin_line_1", "f_kin_line_2"],
            Need::Plane => ["f_kin_plane_1", "f_kin_plane_2"],
            Need::Point => ["f_kin_point_1", "f_kin_point_2"],
        }
    }

    fn prompt(self) -> &'static str {
        match self {
            Need::Line => "prompt_kin_line",
            Need::Plane => "prompt_kin_plane",
            Need::Point => "prompt_kin_point",
        }
    }

    fn check(self, e: &Element) -> Result<(), &'static str> {
        let fits = match self {
            Need::Line => e.axis().is_some(),
            Need::Plane => matches!(e, Element::Plane { .. }),
            Need::Point => matches!(e, Element::Point(_) | Element::Sphere { .. }),
        };
        match self {
            _ if fits => Ok(()),
            Need::Line => Err("err_kin_pick_line"),
            Need::Plane => Err("err_kin_pick_plane"),
            Need::Point => Err("err_kin_pick_point"),
        }
    }
}

/// The pairs of elements a joint of `kind` is made of.
fn needs(kind: &JointKind) -> &'static [Need] {
    match kind {
        JointKind::Revolute | JointKind::Prismatic => &[Need::Line, Need::Plane],
        JointKind::Cylindrical | JointKind::Screw { .. } => &[Need::Line],
        JointKind::Spherical => &[Need::Point],
        JointKind::Planar => &[Need::Plane],
        JointKind::Universal | JointKind::Even { .. } => &[Need::Point, Need::Line],
        _ => &[],
    }
}

/// The boxes of a rigid joint.
const PARTS: [&str; 2] = ["f_kin_part_1", "f_kin_part_2"];

/// The dialog of a joint of two parts.
pub struct JointDialog {
    kind: JointKind,
    chosen: [Option<(Chosen, ComponentId)>; 4],
    parts: [Option<ComponentId>; 2],
    /// The box the next pick fills.
    active: usize,
    /// The distance between the planes, as they are until it is typed.
    offset: f64,
    typed: bool,
    limits: Limits,
    refused: Option<&'static str>,
}

/// The component just below the active product that `item` is of.
fn part_of_item(cx: &Cx, item: &SelItem) -> Option<ComponentId> {
    let (SelItem::Feature(f) | SelItem::Sub { feature: f, .. }) = item else {
        return None;
    };
    let p = cx.doc.product()?;
    crate::product::component_at(p, *f)?;
    let path = cx.constraints.paths.path(crate::product::part_of(*f));
    p.mover(cx.constraints.active, component_of(*f), path)
}

/// `item` as one of the parts of a mechanism (for Fixed Part too).
pub(super) fn part(cx: &Cx, item: &SelItem) -> Result<ComponentId, &'static str> {
    part_of_item(cx, item).ok_or("err_kin_pick_part")
}

impl JointDialog {
    pub fn new(kind: JointKind) -> Self {
        JointDialog {
            kind,
            chosen: Default::default(),
            parts: [None; 2],
            active: 0,
            offset: 0.0,
            typed: false,
            limits: Limits::default(),
            refused: None,
        }
    }

    fn is_rigid(&self) -> bool {
        self.kind == JointKind::Rigid
    }

    /// The keys of its boxes.
    fn boxes(&self) -> Vec<&'static str> {
        if self.is_rigid() {
            return PARTS.to_vec();
        }
        needs(&self.kind).iter().flat_map(|n| n.boxes()).collect()
    }

    /// What the active box takes.
    fn need(&self) -> Option<Need> {
        needs(&self.kind).get(self.active / 2).copied()
    }

    /// The first box of the planes, if the joint has them.
    fn planes_at(&self) -> Option<usize> {
        let at = needs(&self.kind).iter().position(|n| *n == Need::Plane);
        at.map(|i| 2 * i)
    }

    fn filled(&self, i: usize) -> bool {
        if self.is_rigid() {
            self.parts[i].is_some()
        } else {
            self.chosen[i].is_some()
        }
    }

    /// Whether the active box takes `picked`: a line or a plane, and of
    /// the part its side of the joint is.
    fn fits(&self, picked: &Picked) -> Result<(), &'static str> {
        let (c, part) = picked.as_ref().map_err(|e| *e)?;
        let element = c.element.as_ref().ok_or("err_asm_pick_element")?;
        self.need().map_or(Ok(()), |n| n.check(element))?;
        for (i, other) in self.chosen.iter().enumerate() {
            let Some((_, other)) = other.as_ref().filter(|_| i != self.active) else {
                continue;
            };
            let same_side = i % 2 == self.active % 2;
            if same_side && other != part {
                return Err("err_kin_other_part");
            }
            if !same_side && other == part {
                return Err("err_kin_same_part");
            }
        }
        Ok(())
    }

    fn take(&mut self, cx: &Cx, picked: Picked) {
        if let Err(why) = self.fits(&picked) {
            self.refused = Some(why);
            return;
        }
        self.chosen[self.active] = picked.ok();
        self.next();
        self.measure(cx);
    }

    /// The next empty box waits for the next pick.
    fn next(&mut self) {
        let n = self.boxes().len();
        if let Some(i) = (0..n)
            .map(|k| (self.active + k) % n)
            .find(|&i| !self.filled(i))
        {
            self.active = i;
        }
    }

    /// The constraint between the elements of a pair of boxes.
    fn holds(&self, need: Need) -> ConstraintKind {
        match need {
            Need::Plane => ConstraintKind::Offset {
                distance: self.offset,
                orientation: Orientation::Undefined,
            },
            // The arms of the cross between two shafts.
            Need::Line if self.kind == JointKind::Universal => ConstraintKind::Angle {
                mode: AngleMode::Perpendicular,
                angle: 0.0,
                sector: 0,
            },
            Need::Line | Need::Point => ConstraintKind::Coincidence {
                orientation: Orientation::Undefined,
            },
        }
    }

    fn measure(&mut self, _cx: &Cx) {
        let of = |i: usize| self.chosen[i].as_ref()?.0.element;
        let ends = self.planes_at().and_then(|i| of(i).zip(of(i + 1)));
        let Some((a, b)) = ends else {
            return;
        };
        let kind = self.holds(Need::Plane);
        if let Some(v) = measure(&kind, &a, &b).filter(|_| !self.typed) {
            // A hair's breadth apart is flush.
            self.offset = if v.abs() < 1e-6 { 0.0 } else { v };
        }
    }

    /// The kind of the joint between `parts`: that of an even one has the
    /// directions of the two shafts, which point the same way.
    fn kind_between(
        &self,
        p: &Product,
        parts: [ComponentId; 2],
    ) -> Result<JointKind, &'static str> {
        if !matches!(self.kind, JointKind::Even { .. }) {
            return Ok(self.kind);
        }
        let line = |part: ComponentId| {
            let mut lines = self.chosen[2..].iter().flatten();
            let (c, _) = lines.find(|(_, of)| *of == part)?;
            let (_, dir) = c.element.as_ref()?.axis()?;
            Some((p.world(part)?.inverse(), dir))
        };
        let [one, two] = parts.map(line);
        let ((to_one, a), (to_two, b)) = one.zip(two).ok_or("err_kin_elements")?;
        let b = if a.dot(b) < 0.0 { -b } else { b };
        Ok(JointKind::Even {
            shafts: [
                to_one.direction(a).to_array(),
                to_two.direction(b).to_array(),
            ],
        })
    }

    /// The constraints that hold the joint, added to `p`, and its parts.
    fn constraints(
        &self,
        p: &mut Product,
        owner: Option<ComponentId>,
    ) -> Result<(Vec<u64>, [ComponentId; 2]), &'static str> {
        let mut ids = Vec::new();
        let ends;
        if self.is_rigid() {
            let [Some(a), Some(b)] = self.parts else {
                return Err("err_kin_two_parts");
            };
            let mut members = Vec::new();
            for component in [a, b] {
                let at = p.world(component).ok_or("err_kin_two_parts")?;
                members.push(Member {
                    component,
                    at: Placement::from_transform(&at),
                });
            }
            let id = p.add_constraint(ConstraintKind::FixTogether, Vec::new());
            if let Some(k) = p.constraint_mut(id) {
                k.members = members;
            }
            ids.push(id);
            ends = [a, b];
        } else {
            let mut found: Vec<(ElementRef, ComponentId)> = Vec::new();
            for c in &self.chosen[..self.boxes().len()] {
                let (c, part) = c.as_ref().ok_or("err_kin_elements")?;
                found.push((c.reference.clone(), *part));
            }
            for (need, pair) in needs(&self.kind).iter().zip(found.chunks(2)) {
                // The shafts of an even joint are held by the joint itself.
                if matches!(self.kind, JointKind::Even { .. }) && *need == Need::Line {
                    continue;
                }
                let elements = pair.iter().map(|(e, _)| e.clone()).collect();
                ids.push(p.add_constraint(self.holds(*need), elements));
            }
            ends = [found[0].1, found[1].1];
        }
        for id in &ids {
            if let Some(k) = p.constraint_mut(*id) {
                k.owner = owner;
            }
        }
        Ok((ids, ends))
    }
}

impl Command for JointDialog {
    fn id(&self) -> &'static str {
        self.kind.command()
    }

    fn prompt(&self) -> &'static str {
        self.need().map_or("prompt_kin_part", Need::prompt)
    }

    fn request(&self) -> Request {
        Request {
            pick: Some(if self.is_rigid() {
                SelFilter::Component
            } else {
                SelFilter::AsmElement
            }),
            point: false,
            dialog: true,
        }
    }

    fn fields(&self) -> Vec<Field> {
        let field = |key, value| Field { key, value };
        let mut out: Vec<Field> = self
            .boxes()
            .iter()
            .enumerate()
            .map(|(i, key)| {
                let active = i == self.active;
                let value = if self.is_rigid() {
                    FieldValue::Slot {
                        filled: self.parts[i].map(|c| Pick::Feature(view_id(c, 0))),
                        active,
                    }
                } else {
                    slot(self.chosen[i].as_ref().map(|(c, _)| c), active)
                };
                field(key, value)
            })
            .collect();
        if self.planes_at().is_some() {
            out.push(field("f_kin_offset", FieldValue::Length(self.offset)));
        }
        if let JointKind::Screw { pitch } = self.kind {
            out.push(field("f_kin_pitch", FieldValue::Length(pitch)));
        }
        out.extend(self.limits.fields(&self.kind));
        out
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        if let Some(i) = self.boxes().iter().position(|k| *k == key) {
            if let FieldValue::Slot { filled, .. } = value {
                if filled.is_none() {
                    if self.is_rigid() {
                        self.parts[i] = None;
                    } else {
                        self.chosen[i] = None;
                    }
                }
                self.active = i;
            }
            return;
        }
        match (key, value) {
            ("f_kin_offset", FieldValue::Length(v)) => {
                self.offset = v;
                self.typed = true;
            }
            ("f_kin_pitch", FieldValue::Length(v)) => self.kind = JointKind::Screw { pitch: v },
            (_, value) => self.limits.set(&self.kind, key, &value),
        }
    }

    fn pick(&mut self, cx: &mut Cx, item: &SelItem) -> Flow {
        self.refused = None;
        if !self.is_rigid() {
            self.take(cx, choose(cx, item));
            return Flow::Continue;
        }
        match part(cx, item) {
            Ok(c) if self.parts[1 - self.active] == Some(c) => {
                self.refused = Some("err_kin_same_part");
            }
            Ok(c) => {
                self.parts[self.active] = Some(c);
                self.next();
            }
            Err(why) => self.refused = Some(why),
        }
        Flow::Continue
    }

    fn pick_element(&mut self, cx: &mut Cx, element: &ElementRef) -> bool {
        if self.is_rigid() {
            return false;
        }
        self.refused = None;
        self.take(cx, choose_stored(cx, element));
        true
    }

    fn take_refusal(&mut self) -> Option<&'static str> {
        self.refused.take()
    }

    fn refusal(&self, cx: &Cx, item: &SelItem) -> Option<&'static str> {
        if self.is_rigid() {
            Some("err_kin_pick_part")
        } else {
            refusal_of(cx, item)
        }
    }

    fn prefers(&self, cx: &Cx, item: &SelItem) -> bool {
        self.is_rigid() || self.fits(&choose(cx, item)).is_ok()
    }

    fn holds_pick(&self) -> bool {
        true
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        self.limits.check()?;
        check_pitch(&self.kind)?;
        let owner = cx.constraints.active;
        let to = mechanism_in_use(cx);
        let mut p = cx.doc.product().ok_or("err_asm_not_product")?.clone();
        let to = match to.filter(|id| p.mechanism(*id).is_some_and(|m| m.owner == owner)) {
            Some(id) => id,
            None => p.add_mechanism(owner),
        };
        let (ids, mut ends) = self.constraints(&mut p, owner)?;
        // The part nearer the fixed one is the first: the values are of
        // the part that moves.
        if let Some(m) = p.mechanism(to) {
            let near = |c| m.fixed == Some(c) || (m.fixed.is_some() && m.parts().contains(&c));
            let second_fixed = m.fixed == Some(ends[1]);
            if second_fixed || (near(ends[1]) && !near(ends[0])) {
                ends.swap(0, 1);
            }
        }
        let kind = self.kind_between(&p, ends)?;
        let id = p
            .add_joint(to, kind, ids, ends.to_vec())
            .ok_or("err_kin_no_mechanism")?;
        let built = AsBuilt::of(cx).ok_or("err_asm_not_product")?;
        let machine = Machine::new(&p, &built, p.mechanism(to).ok_or("err_kin_no_mechanism")?);
        if let Some((_, why)) = machine.broken.iter().find(|(j, _)| *j == id) {
            return Err(*why);
        }
        if !machine.assembled {
            return Err("err_kin_not_assembled");
        }
        keep::place(&mut p, &built, to, &machine);
        // Zero is where the two parts came together.
        let world = |c| p.world(c);
        let zero = world(ends[1])
            .zip(world(ends[0]))
            .map(|(b, a)| Placement::from_transform(&b.then(&a.inverse())));
        if let Some(j) = p.joint_mut(id) {
            j.zero = zero.unwrap_or(j.zero);
            self.limits.write(j);
        }
        cx.doc.checkpoint();
        if let Some(now) = cx.doc.product_mut() {
            *now = p;
        }
        refresh(cx);
        select(cx, id);
        Ok(Flow::Finish)
    }
}

/// A thread climbs one way or the other.
pub(super) fn check_pitch(kind: &JointKind) -> Result<(), &'static str> {
    match kind {
        JointKind::Screw { pitch } if !pitch.is_finite() || *pitch == 0.0 => Err("err_kin_pitch"),
        _ => Ok(()),
    }
}
