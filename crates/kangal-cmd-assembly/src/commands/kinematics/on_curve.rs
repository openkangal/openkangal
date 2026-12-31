// SPDX-License-Identifier: AGPL-3.0-or-later
//! Point on Curve and Rolling Joint: a point of one part led by the edges of
//! another, and edges of two parts that touch and roll on each other
//! (docs/design/kinematics.md "Joints on curves"). An edge picked stands for
//! all that go on from it smoothly.

use super::super::asm_pick::{choose, refusal_of, slot, Chosen, Picked};
use super::limits::Limits;
use super::{mechanism_in_use, select};
use crate::asm_constraint::refresh;
use crate::asm_flexible::AsBuilt;
use crate::command::{Command, Cx, Field, FieldValue, Flow, Request, SelFilter, SelItem, Unit};
use crate::kinematics::edge_track::EdgeTrack;
use crate::kinematics::machine::Machine;
use crate::kinematics::on_curve::{curve_of, edge_of_item, point_of};
use crate::kinematics::{keep, JointKind};
use crate::product::{ComponentId, Placement};
use kangal_solve::track::Track;

const LENGTHS: [&str; 2] = ["f_kin_curve_long_1", "f_kin_curve_long_2"];
pub(super) const SLIPS: &str = "f_kin_slips";

/// The dialog of a joint on curves.
pub struct CurveDialog {
    kind: JointKind,
    chosen: [Option<(Chosen, ComponentId)>; 2],
    /// The curves of the edges chosen.
    curves: [Option<EdgeTrack>; 2],
    active: usize,
    limits: Limits,
    refused: Option<&'static str>,
}

impl CurveDialog {
    pub fn new(kind: JointKind) -> Self {
        CurveDialog {
            kind,
            chosen: Default::default(),
            curves: Default::default(),
            active: 0,
            limits: Limits::default(),
            refused: None,
        }
    }

    fn boxes(&self) -> [&'static str; 2] {
        match self.kind {
            JointKind::PointCurve => ["f_kin_curve_point", "f_kin_curve_on"],
            _ => ["f_kin_curve_1", "f_kin_curve_2"],
        }
    }

    /// Whether box `i` takes a point, not an edge.
    fn of_point(&self, i: usize) -> bool {
        self.kind == JointKind::PointCurve && i == 0
    }

    /// What the active box makes of `item`.
    fn picked(&self, cx: &Cx, item: &SelItem) -> Picked {
        let found = if self.of_point(self.active) {
            let found = choose(cx, item)?;
            let built = AsBuilt::of(cx).ok_or("err_asm_not_product")?;
            point_of(&built, &found.0.reference).ok_or("err_kin_curve_point")?;
            found
        } else {
            let p = cx.doc.product().ok_or("err_asm_not_product")?;
            let paths = &cx.constraints.paths;
            let reference = edge_of_item(p, &cx.build.shapes, paths, item);
            let reference = reference.ok_or("err_kin_curve_edge")?;
            let part = p.child_in(cx.constraints.active, p.seat(&reference));
            let chosen = Chosen {
                item: item.clone(),
                reference,
                element: None,
            };
            (chosen, part.ok_or("err_asm_outside_active")?)
        };
        match &self.chosen[1 - self.active] {
            Some((_, other)) if *other == found.1 => Err("err_kin_same_part"),
            _ => Ok(found),
        }
    }

    /// The length of the curve a point goes along.
    fn along(&self) -> Option<f64> {
        self.curves[1].as_ref().map(|c| c.length())
    }
}

impl Command for CurveDialog {
    fn id(&self) -> &'static str {
        self.kind.command()
    }

    fn prompt(&self) -> &'static str {
        match self.of_point(self.active) {
            true => "prompt_kin_curve_point",
            false => "prompt_kin_curve_edge",
        }
    }

    fn request(&self) -> Request {
        Request {
            pick: Some(match self.of_point(self.active) {
                true => SelFilter::AsmElement,
                false => SelFilter::AsmEdge,
            }),
            point: false,
            dialog: true,
        }
    }

    fn fields(&self) -> Vec<Field> {
        let field = |key, value| Field { key, value };
        let mut out = Vec::new();
        for (i, key) in self.boxes().into_iter().enumerate() {
            let chosen = self.chosen[i].as_ref().map(|(c, _)| c);
            out.push(field(key, slot(chosen, i == self.active)));
            if let Some(c) = &self.curves[i] {
                let value = FieldValue::Reading {
                    value: c.length(),
                    unit: Unit::Length,
                    approx: false,
                };
                out.push(field(LENGTHS[i], value));
            }
        }
        if let JointKind::Rolling { slips } = self.kind {
            out.push(field(SLIPS, FieldValue::Bool(slips)));
        }
        out.extend(self.limits.fields(&self.kind));
        out
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        if let Some(i) = self.boxes().iter().position(|k| *k == key) {
            if let FieldValue::Slot { filled, .. } = value {
                if filled.is_none() {
                    (self.chosen[i], self.curves[i]) = (None, None);
                }
                self.active = i;
            }
            return;
        }
        if let (SLIPS, FieldValue::Bool(slips)) = (key, value) {
            self.kind = JointKind::Rolling { slips };
            return;
        }
        let driven = self.limits.command.is_some();
        self.limits.set(&self.kind, key, &value);
        // A new command goes from end to end.
        let long = self.along();
        let new = self.limits.command.as_mut().filter(|_| !driven);
        if let (Some(d), Some(long)) = (new, long) {
            (d.lower, d.upper) = (0.0, long);
        }
    }

    fn pick(&mut self, cx: &mut Cx, item: &SelItem) -> Flow {
        self.refused = None;
        match self.picked(cx, item) {
            Ok(found) => {
                let i = self.active;
                let built = AsBuilt::of(cx).filter(|_| !self.of_point(i));
                self.curves[i] = built.and_then(|b| curve_of(&b, &found.0.reference));
                self.chosen[i] = Some(found);
                if self.chosen[1 - i].is_none() {
                    self.active = 1 - i;
                }
            }
            Err(why) => self.refused = Some(why),
        }
        Flow::Continue
    }

    fn take_refusal(&mut self) -> Option<&'static str> {
        self.refused.take()
    }

    fn refusal(&self, cx: &Cx, item: &SelItem) -> Option<&'static str> {
        match self.of_point(self.active) {
            true => refusal_of(cx, item),
            false => refusal_of(cx, item).map(|_| "err_kin_curve_edge"),
        }
    }

    fn prefers(&self, cx: &Cx, item: &SelItem) -> bool {
        self.picked(cx, item).is_ok()
    }

    fn holds_pick(&self) -> bool {
        true
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        self.limits.check()?;
        let [Some((a, first)), Some((b, second))] = &self.chosen else {
            return Err("err_kin_elements");
        };
        let owner = cx.constraints.active;
        let to = mechanism_in_use(cx);
        let mut p = cx.doc.product().ok_or("err_asm_not_product")?.clone();
        let to = match to.filter(|id| p.mechanism(*id).is_some_and(|m| m.owner == owner)) {
            Some(id) => id,
            None => p.add_mechanism(owner),
        };
        let id = p
            .add_joint(to, self.kind, Vec::new(), vec![*first, *second])
            .ok_or("err_kin_no_mechanism")?;
        if let Some(j) = p.joint_mut(id) {
            j.on = vec![a.reference.clone(), b.reference.clone()];
            self.limits.write(j);
        }
        let built = AsBuilt::of(cx).ok_or("err_asm_not_product")?;
        let machine = Machine::new(&p, &built, p.mechanism(to).ok_or("err_kin_no_mechanism")?);
        if let Some((_, why)) = machine.broken.iter().find(|(j, _)| *j == id) {
            return Err(*why);
        }
        if !machine.assembled {
            return Err("err_kin_not_assembled");
        }
        keep::place(&mut p, &built, to, &machine);
        let zero = p.world(*second).zip(p.world(*first));
        let zero = zero.map(|(b, a)| Placement::from_transform(&b.then(&a.inverse())));
        if let Some(j) = p.joint_mut(id) {
            j.zero = zero.unwrap_or(j.zero);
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
