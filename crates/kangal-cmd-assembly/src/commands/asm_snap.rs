// SPDX-License-Identifier: AGPL-3.0-or-later
//! Snap and Smart Move (docs/design/assembly.md "Moves"): two elements
//! picked, the first one's component moves at once so that the first
//! element lies on the second (Snap: coincident; Smart Move: in contact
//! when the elements allow it, else coincident). Reverse turns it over on
//! the second element; Smart Move can leave the constraint it moved by.
//! The move is one undo step; Cancel puts the component back.

use super::asm_pick::{can_suit_any, child_of, choose, choose_stored};
use super::asm_pick::{refusal_of, slot, Chosen, Picked};
use crate::asm_constraint::{
    measure, refresh, snapped, suits, ConstraintKind, Element, ElementRef, Orientation,
};
use crate::asm_flexible::AsBuilt;
use crate::command::{Command, Cx, Field, FieldValue, Flow, Request, SelFilter, SelItem};
use crate::product::{constraint_item, ComponentId};
use glam::DVec3;
use kangal_kernel::transform::Transform;

/// Snap (`asm_snap`) and Smart Move (`asm_smart_move`).
pub struct Snap {
    smart: bool,
    first: Option<Chosen>,
    second: Option<Chosen>,
    active: usize,
    /// The undo depth before the move (the move's own step follows).
    base: Option<usize>,
    /// The component moved and the kind it was moved by.
    moved: Option<(ComponentId, ConstraintKind)>,
    reversed: bool,
    /// How far off a plane the first element is left, along its normal.
    gap: f64,
    /// Smart Move: the constraint is made too.
    create: bool,
    /// Why the last pair could not be snapped.
    problem: Option<&'static str>,
    /// Why the last click was refused (`Command::take_refusal`).
    refused: Option<&'static str>,
}

impl Snap {
    fn new(smart: bool) -> Self {
        Snap {
            smart,
            first: None,
            second: None,
            active: 0,
            base: None,
            moved: None,
            reversed: false,
            gap: 0.0,
            create: smart,
            problem: None,
            refused: None,
        }
    }

    pub fn snap() -> Self {
        Self::new(false)
    }

    pub fn smart_move() -> Self {
        Self::new(true)
    }

    /// The kind the move follows: Snap makes the elements coincide;
    /// Smart Move puts them in contact when they suit it.
    fn kind(&self, a: &Element, b: &Element) -> ConstraintKind {
        let coincidence = ConstraintKind::Coincidence {
            orientation: Orientation::Undefined,
        };
        if self.smart && suits(&ConstraintKind::Contact, a, b).is_ok() {
            ConstraintKind::Contact
        } else {
            coincidence
        }
    }

    /// The element picked for the active box, or why it does not take it.
    fn fits(
        &self,
        cx: &Cx,
        (chosen, child): (Chosen, ComponentId),
    ) -> Result<Chosen, &'static str> {
        let element = chosen.element.ok_or("err_asm_pick_element")?;
        let other = if self.active == 0 {
            &self.second
        } else {
            &self.first
        };
        let Some(other) = other else {
            can_suit_any(&element)?;
            return Ok(chosen);
        };
        if child_of(cx, other) == Some(child) {
            return Err("err_asm_same_component");
        }
        if let Some(o) = &other.element {
            let (a, b) = if self.active == 0 {
                (&element, o)
            } else {
                (o, &element)
            };
            suits(&self.kind(a, b), a, b)?;
        }
        Ok(chosen)
    }

    /// Puts the element picked in the active box; refused, `take_refusal` says why.
    fn take(&mut self, cx: &Cx, picked: Picked) -> bool {
        self.refused = None;
        match picked.and_then(|p| self.fits(cx, p)) {
            Ok(chosen) if self.active == 0 => {
                self.first = Some(chosen);
                self.active = 1;
            }
            Ok(chosen) => self.second = Some(chosen),
            Err(key) => {
                self.refused = Some(key);
                return false;
            }
        }
        true
    }

    /// Takes the element picked and moves the component once there are two.
    fn put(&mut self, cx: &mut Cx, picked: Picked) {
        if self.take(cx, picked) && self.first.is_some() && self.second.is_some() {
            self.reversed = false;
            self.apply(cx);
        }
    }

    /// Puts the component back where it was.
    fn undo_move(&mut self, cx: &mut Cx) {
        if let Some(b) = self.base.take() {
            cx.doc.roll_back_to(b);
            refresh(cx);
        }
        self.moved = None;
    }

    /// Moves the first element's component onto the second element (from
    /// where it was before any move of this dialog).
    fn apply(&mut self, cx: &mut Cx) {
        self.undo_move(cx);
        self.problem = None;
        let (Some(a), Some(b)) = (self.first.clone(), self.second.clone()) else {
            return;
        };
        let (Some(ea), Some(eb)) = (&a.element, &b.element) else {
            return;
        };
        let kind = self.kind(ea, eb);
        let Some(p) = cx.doc.product() else {
            return;
        };
        let Some(built) = AsBuilt::of(cx) else {
            return;
        };
        let owner = cx.constraints.active;
        let result = snapped(p, &built, owner, &a.reference, &b.reference, &kind);
        let (c, mut at) = match result {
            Ok(r) => r,
            Err(key) => {
                self.problem = Some(key);
                return;
            }
        };
        if self.reversed {
            if let Some(turn) = reverse_turn(cx, &b.reference) {
                at = at.then(&turn);
            }
        }
        let mut kind = kind;
        if let (true, Some(Element::Plane { normal, .. })) = (
            self.gap != 0.0 && self.takes_gap(),
            element_now(cx, &b.reference),
        ) {
            at = at.then(&Transform::translation(normal * self.gap));
            // The constraint left behind keeps the gap; how it is measured
            // depends on the way the first element looks (below).
            kind = ConstraintKind::Offset {
                distance: self.gap,
                orientation: Orientation::Undefined,
            };
        }
        self.base = Some(cx.doc.undo_depth());
        cx.doc.checkpoint();
        if let Some(p) = cx.doc.product_mut() {
            p.set_world(c, &at);
        }
        if let ConstraintKind::Offset { orientation, .. } = kind {
            let ends = (element_now(cx, &a.reference), element_now(cx, &b.reference));
            if let (Some(ea), Some(eb)) = ends {
                if let Some(distance) = measure(&kind, &ea, &eb) {
                    kind = ConstraintKind::Offset {
                        distance,
                        orientation,
                    };
                }
            }
        }
        refresh(cx);
        self.moved = Some((c, kind));
    }

    /// Can the first element be left off the second: on a plane, with one
    /// an Offset takes.
    fn takes_gap(&self) -> bool {
        let offset = ConstraintKind::Offset {
            distance: 0.0,
            orientation: Orientation::Undefined,
        };
        let element = |c: &Option<Chosen>| c.as_ref().and_then(|c| c.element);
        match (element(&self.first), element(&self.second)) {
            (Some(a), Some(b @ Element::Plane { .. })) => suits(&offset, &a, &b).is_ok(),
            _ => false,
        }
    }

    fn can_reverse(&self) -> bool {
        self.moved.is_some()
            && self
                .second
                .as_ref()
                .and_then(|b| b.element)
                .is_some_and(|e| !matches!(e, Element::Point(_) | Element::Sphere { .. }))
    }
}

/// Element `r` where it is now.
fn element_now(cx: &Cx, r: &ElementRef) -> Option<Element> {
    let (p, built) = (cx.doc.product()?, AsBuilt::of(cx)?);
    let world = built.element(r)?;
    let seat = p.seat(r);
    let to_now = built
        .placed
        .world(seat)
        .unwrap_or_default()
        .inverse()
        .then(&p.world(seat)?);
    Some(world.moved(&to_now))
}

/// The half turn that turns a component over on element `r` (where it
/// is now): about a line through the element, across its direction.
fn reverse_turn(cx: &Cx, r: &ElementRef) -> Option<Transform> {
    let (origin, dir) = match element_now(cx, r)? {
        Element::Plane { origin, normal } => (origin, normal),
        e if e.axis().is_some() => e.axis()?,
        _ => return None,
    };
    let d = dir.normalize();
    let helper = if d.x.abs() < 0.9 { DVec3::X } else { DVec3::Y };
    let across = d.cross(helper).normalize();
    Transform::rotation(origin, across, std::f64::consts::PI)
}

impl Command for Snap {
    fn id(&self) -> &'static str {
        if self.smart {
            "asm_smart_move"
        } else {
            "asm_snap"
        }
    }

    fn prompt(&self) -> &'static str {
        if self.active == 0 {
            "prompt_asm_snap_first"
        } else if self.moved.is_some() {
            "prompt_asm_snap_done"
        } else {
            "prompt_asm_snap_second"
        }
    }

    fn request(&self) -> Request {
        Request {
            pick: Some(SelFilter::AsmElement),
            point: false,
            dialog: true,
        }
    }

    fn begin(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        // Elements already selected come as picks (`Session::run`).
        cx.doc.product().ok_or("err_asm_not_product")?;
        if self.smart {
            self.create = cx.options.flag(&crate::settings::SMART_CREATE);
        }
        Ok(Flow::Continue)
    }

    fn fields(&self) -> Vec<Field> {
        let mut out = vec![
            Field {
                key: "f_snap_first",
                value: slot(self.first.as_ref(), self.active == 0),
            },
            Field {
                key: "f_snap_second",
                value: slot(self.second.as_ref(), self.active == 1),
            },
            Field {
                key: "f_snap_reverse",
                value: FieldValue::Button {
                    enabled: self.can_reverse(),
                },
            },
        ];
        if self.takes_gap() {
            out.push(Field {
                key: "f_snap_gap",
                value: FieldValue::Length(self.gap),
            });
        }
        if self.smart {
            out.push(Field {
                key: "f_smart_create",
                value: FieldValue::Bool(self.create),
            });
        }
        if let Some(key) = self.problem {
            out.push(Field {
                key: "f_snap_problem",
                value: FieldValue::Info(key),
            });
        }
        out
    }

    fn set_field_in(&mut self, cx: &mut Cx, key: &str, value: FieldValue) {
        match (key, value) {
            ("f_snap_first", FieldValue::Slot { filled, .. }) => {
                if filled.is_none() {
                    self.first = None;
                    self.undo_move(cx);
                }
                self.active = 0;
            }
            ("f_snap_second", FieldValue::Slot { filled, .. }) => {
                if filled.is_none() {
                    self.second = None;
                    self.undo_move(cx);
                }
                self.active = 1;
            }
            ("f_snap_gap", FieldValue::Length(v)) if v.is_finite() => {
                self.gap = v;
                self.apply(cx);
            }
            ("f_smart_create", FieldValue::Bool(v)) => self.create = v,
            _ => {}
        }
    }

    fn press(&mut self, cx: &mut Cx, key: &str) -> Result<Flow, &'static str> {
        if key == "f_snap_reverse" && self.can_reverse() {
            self.reversed = !self.reversed;
            self.apply(cx);
        }
        Ok(Flow::Continue)
    }

    fn pick(&mut self, cx: &mut Cx, item: &SelItem) -> Flow {
        self.put(cx, choose(cx, item));
        Flow::Continue
    }

    fn pick_element(&mut self, cx: &mut Cx, element: &ElementRef) -> bool {
        self.put(cx, choose_stored(cx, element));
        true
    }

    fn take_refusal(&mut self) -> Option<&'static str> {
        self.refused.take()
    }

    fn refusal(&self, cx: &Cx, item: &SelItem) -> Option<&'static str> {
        refusal_of(cx, item)
    }

    fn prefers(&self, cx: &Cx, item: &SelItem) -> bool {
        choose(cx, item).is_ok_and(|p| self.fits(cx, p).is_ok())
    }

    fn abandoned(&self) -> Option<&'static str> {
        self.first.is_some().then_some("note_asm_not_moved")
    }

    fn cancel(&mut self, cx: &mut Cx) -> bool {
        let moved = self.base.is_some();
        self.undo_move(cx);
        moved
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        let Some((_, kind)) = self.moved else {
            return Err(self.problem.unwrap_or("err_asm_two_elements"));
        };
        if self.smart && self.create {
            let (Some(a), Some(b)) = (&self.first, &self.second) else {
                return Err("err_asm_two_elements");
            };
            let elements = vec![a.reference.clone(), b.reference.clone()];
            let owner = cx.constraints.active;
            // In the move's undo step.
            if let Some(p) = cx.doc.product_mut() {
                let id = p.add_constraint(kind, elements);
                if let Some(k) = p.constraint_mut(id) {
                    k.owner = owner;
                }
                cx.selection = vec![SelItem::Feature(constraint_item(id))];
            }
            refresh(cx);
        }
        self.base = None;
        Ok(Flow::Finish)
    }
}
