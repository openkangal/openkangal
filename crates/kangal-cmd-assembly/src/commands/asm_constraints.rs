// SPDX-License-Identifier: AGPL-3.0-or-later
//! The assembly constraints toolbar (docs/design/assembly.md
//! "Constraints"): Coincidence, Contact, Offset and Angle Constraint, each a
//! dialog with two selection boxes; Edit Constraint (a double-click on a
//! constraint), Deactivate / Activate and Update. A new or edited
//! constraint does not move anything: Update does.

use super::asm_pick::{can_suit, can_suit_any, child_of, choose, choose_stored};
use super::asm_pick::{refusal_of, slot, Chosen, Picked};
use super::kept_rows;
use crate::asm_constraint::{geometric, shown_in, SECTOR_KEYS};
use crate::asm_constraint::{
    measure, refresh, suits, suits_as, update, AngleMode, ConstraintId, ConstraintKind, Creation,
    Element, ElementRef, Orientation,
};
use crate::asm_flexible::AsBuilt;
use crate::asm_limits::{self, Tangent};
use crate::command::{
    more_heading, Command, Cx, Field, FieldValue, Flow, Pick, Request, SelFilter, SelItem,
};
use crate::product::{constraint_item, constraint_of, ComponentId, Placement};

/// The row that shows a dialog's refinements.
/// The row that updates the product at OK.
const AT_ONCE: &str = "f_asm_update_now";

pub(super) fn flag(key: &'static str, on: bool) -> Field {
    Field {
        key,
        value: FieldValue::Bool(on),
    }
}

pub(super) fn choice(
    key: &'static str,
    options: &'static [&'static str],
    selected: usize,
) -> Field {
    Field {
        key,
        value: FieldValue::Choice { options, selected },
    }
}

/// What kind of constraint the dialog makes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Base {
    Coincidence,
    Contact,
    Offset,
    Angle,
    /// Halfway between two faces of the second component.
    Middle,
    /// Axis system on axis system.
    Frame,
    /// Editing a Fix: only whether it is in space.
    Fix,
    /// Quick Constraint: the first kind the two elements suit, in
    /// this order: contact, coincidence, offset, angle, values as
    /// they are.
    Quick,
}

/// The dialog of Coincidence, Contact, Offset and Angle Constraint, and of
/// Edit Constraint (`editing`).
pub struct ConstraintDialog {
    base: Option<Base>,
    first: Option<Chosen>,
    second: Option<Chosen>,
    /// Planar angle: the axis. Middle: the other face of the second.
    third: Option<Chosen>,
    /// Middle: the other face of the first component, if it has one.
    fourth: Option<Chosen>,
    /// The box the next pick fills (0 to 3).
    active: usize,
    orientation: Orientation,
    distance: f64,
    mode: AngleMode,
    angle: f64,
    sector: u8,
    /// Contact: how round faces touch.
    tangent: Option<Tangent>,
    /// Offset, Angle: the value is free between two limits.
    limited: bool,
    limits: [f64; 2],
    /// OK updates the product too (kept between runs).
    at_once: bool,
    /// What happens after OK (not when editing).
    creation: Creation,
    /// The first element comes from the constraint made before (Chain,
    /// Stack): nothing is lost when the dialog closes on it alone.
    carried: bool,
    /// The value was typed: a new pick does not measure it again.
    typed: bool,
    editing: Option<ConstraintId>,
    /// The constraint OK wrote: the target of the value rows' formulas.
    made: Option<ConstraintId>,
    /// The Fix edited: its component and where it holds it (in space).
    fix: Option<(ComponentId, Option<Placement>)>,
    in_space: bool,
    /// Why the last pick was refused (the session shows it as the
    /// click's error, `Command::take_refusal`).
    refused: Option<&'static str>,
}

impl ConstraintDialog {
    fn new(base: Option<Base>) -> Self {
        ConstraintDialog {
            base,
            first: None,
            second: None,
            third: None,
            fourth: None,
            active: 0,
            orientation: Orientation::Undefined,
            distance: 0.0,
            mode: AngleMode::Angle,
            angle: std::f64::consts::FRAC_PI_2,
            sector: 0,
            tangent: None,
            limited: false,
            limits: [0.0; 2],
            at_once: false,
            creation: Creation::Default,
            carried: false,
            typed: false,
            editing: None,
            made: None,
            fix: None,
            in_space: true,
            refused: None,
        }
    }

    pub fn coincidence() -> Self {
        Self::new(Some(Base::Coincidence))
    }

    pub fn contact() -> Self {
        Self::new(Some(Base::Contact))
    }

    pub fn offset() -> Self {
        Self::new(Some(Base::Offset))
    }

    pub fn angle() -> Self {
        Self::new(Some(Base::Angle))
    }

    pub fn middle() -> Self {
        Self::new(Some(Base::Middle))
    }

    pub fn frame() -> Self {
        Self::new(Some(Base::Frame))
    }

    pub fn quick() -> Self {
        Self::new(Some(Base::Quick))
    }

    /// What Quick Constraint makes of the two elements picked: the first
    /// of Contact, Coincidence, Offset and Angle (Parallel when the angle
    /// is nil) that they suit, with the values they have now.
    fn quick_kind(&self) -> Option<ConstraintKind> {
        let (a, b) = (
            self.first.as_ref()?.element.as_ref()?,
            self.second.as_ref()?.element.as_ref()?,
        );
        let offset = ConstraintKind::Offset {
            distance: 0.0,
            orientation: Orientation::Undefined,
        };
        let angle = ConstraintKind::Angle {
            mode: AngleMode::Angle,
            angle: 0.0,
            sector: 0,
        };
        let candidates = [
            ConstraintKind::Contact,
            ConstraintKind::Coincidence {
                orientation: Orientation::Undefined,
            },
            match measure(&offset, a, b) {
                Some(d) if d.abs() > 1e-9 => ConstraintKind::Offset {
                    distance: d,
                    orientation: Orientation::Undefined,
                },
                // At no distance: a coincidence, which came before.
                _ => offset,
            },
            match measure(&angle, a, b) {
                Some(v) if v.abs() < 1e-9 || (v - std::f64::consts::PI).abs() < 1e-9 => {
                    ConstraintKind::Angle {
                        mode: AngleMode::Parallel,
                        angle: 0.0,
                        sector: 0,
                    }
                }
                Some(v) => ConstraintKind::Angle {
                    mode: AngleMode::Angle,
                    angle: shown_in(v, 0),
                    sector: 0,
                },
                None => angle,
            },
        ];
        candidates.into_iter().find(|k| suits(k, a, b).is_ok())
    }

    /// Edit Constraint: the kind comes from the constraint selected.
    pub fn edit() -> Self {
        Self::new(None)
    }

    fn kind(&self) -> Option<ConstraintKind> {
        Some(match self.base? {
            Base::Coincidence => ConstraintKind::Coincidence {
                orientation: self.orientation,
            },
            Base::Contact => ConstraintKind::Contact,
            Base::Offset => ConstraintKind::Offset {
                distance: self.distance,
                orientation: self.orientation,
            },
            Base::Angle => ConstraintKind::Angle {
                mode: self.mode,
                angle: self.angle,
                sector: self.sector,
            },
            Base::Middle => ConstraintKind::Middle {
                orientation: self.orientation,
            },
            Base::Frame => ConstraintKind::Frame,
            Base::Fix => {
                let (component, at) = self.fix?;
                ConstraintKind::Fix {
                    component,
                    at: if self.in_space { at } else { None },
                }
            }
            Base::Quick => return self.quick_kind(),
        })
    }

    /// Does the constraint made have a value?
    fn valued(&self) -> bool {
        match self.base {
            Some(Base::Offset) => true,
            Some(Base::Angle) => self.mode.valued(),
            _ => false,
        }
    }

    /// The limits it is made with.
    fn range(&self) -> Option<[f64; 2]> {
        (self.limited && self.valued()).then_some(self.limits)
    }

    /// Exchanges the elements: the first is the one Update moves. A
    /// distance typed keeps the places it asks for: along the other
    /// plane's normal it changes its sign when the two look the same way.
    fn swap(&mut self) {
        let normal = |c: &Option<Chosen>| match c.as_ref()?.element? {
            Element::Plane { normal, .. } => Some(normal),
            _ => None,
        };
        if let (Some(a), Some(b)) = (normal(&self.first), normal(&self.second)) {
            if a.dot(b) > 0.0 && self.base == Some(Base::Offset) {
                self.distance = -self.distance;
                self.limits = [-self.limits[1], -self.limits[0]];
            }
        }
        if self.base == Some(Base::Angle) && self.mode == AngleMode::Planar {
            // Signed: from the other element it is the other way round.
            let turned = |v: f64| shown_in(-geometric(v, self.sector), self.sector);
            self.angle = turned(self.angle);
            self.limits = [turned(self.limits[1]), turned(self.limits[0])];
            self.limits.sort_by(f64::total_cmp);
        }
        std::mem::swap(&mut self.first, &mut self.second);
        self.active = match self.active {
            0 if self.first.is_some() => 1,
            1 if self.second.is_some() => 0,
            k => k,
        };
    }

    /// Both boxes hold planes: the orientation means something.
    fn planes(&self) -> bool {
        let plane = |c: &Option<Chosen>| c.as_ref().is_some_and(Chosen::is_plane);
        plane(&self.first) && plane(&self.second)
    }

    /// Takes the value the two elements have now (Offset, Angle), unless
    /// one was typed.
    fn measure(&mut self) {
        if self.typed {
            return;
        }
        let (Some(a), Some(b), Some(kind)) = (&self.first, &self.second, self.kind()) else {
            return;
        };
        let (Some(a), Some(b)) = (&a.element, &b.element) else {
            return;
        };
        if let Some(v) = measure(&kind, a, b) {
            match self.base {
                Some(Base::Offset) => self.distance = v,
                Some(Base::Angle) => self.angle = shown_in(v, self.sector),
                _ => {}
            }
        }
    }

    /// A Planar angle waits for its axis.
    fn planar(&self) -> bool {
        self.base == Some(Base::Angle) && self.mode == AngleMode::Planar
    }

    /// The boxes of a Middle beside the first two: a face of the component
    /// the first one there is of.
    fn other_face(
        &self,
        cx: &Cx,
        (chosen, child): (Chosen, ComponentId),
        element: &Element,
    ) -> Result<Chosen, &'static str> {
        let face = |e: &Element| matches!(e, Element::Plane { .. });
        let one = if self.active == 2 {
            &self.second
        } else {
            &self.first
        };
        let one = one.as_ref().ok_or("err_asm_two_elements")?;
        if !face(element) || !one.element.as_ref().is_some_and(face) {
            return Err("err_asm_middle_types");
        }
        if child_of(cx, one) != Some(child) {
            return Err("err_asm_middle_two");
        }
        Ok(chosen)
    }

    /// The element picked for the active box, or why it does not take it: an element
    /// of the component in the other box, or one that does not go with the
    /// element there. With the other box empty (or its element gone), one
    /// this constraint can relate to nothing.
    fn fits(
        &self,
        cx: &Cx,
        (chosen, child): (Chosen, ComponentId),
    ) -> Result<Chosen, &'static str> {
        let element = chosen.element.ok_or("err_asm_pick_element")?;
        if self.base == Some(Base::Middle) && self.active >= 2 {
            return self.other_face(cx, (chosen, child), &element);
        }
        if self.active == 2 {
            // The axis: a line or that of a round face.
            return match element.axis() {
                Some(_) => Ok(chosen),
                None => Err("err_asm_planar_axis"),
            };
        }
        let other = if self.active == 0 {
            &self.second
        } else {
            &self.first
        };
        if other
            .as_ref()
            .is_some_and(|o| child_of(cx, o) == Some(child))
        {
            return Err("err_asm_same_component");
        }
        // Refused at the click, with the reason.
        let quick = self.base == Some(Base::Quick);
        match (other.as_ref().and_then(|o| o.element), self.kind()) {
            (_, _) if quick => can_suit_any(&element)?,
            (Some(o), Some(kind)) if self.active == 0 => self.suit(&kind, &element, &o)?,
            (Some(o), Some(kind)) => self.suit(&kind, &o, &element)?,
            (None, Some(kind)) => can_suit(&kind, &element)?,
            (_, None) => {}
        }
        Ok(chosen)
    }

    /// [`suits`], but that a contact of unlike round faces waits for its
    /// kind to be chosen: OK says so.
    fn suit(&self, kind: &ConstraintKind, a: &Element, b: &Element) -> Result<(), &'static str> {
        match suits_as(kind, self.tangent, a, b) {
            Err("err_asm_contact_radius") => Ok(()),
            r => r,
        }
    }

    /// Puts the element picked in the active box; refused, `take_refusal` says why.
    fn take(&mut self, cx: &Cx, picked: Picked) {
        let chosen = match picked.and_then(|p| self.fits(cx, p)) {
            Ok(chosen) => chosen,
            Err(key) => {
                self.refused = Some(key);
                return;
            }
        };
        match self.active {
            0 => {
                self.first = Some(chosen);
                self.carried = false;
                if self.second.is_none() {
                    self.active = 1;
                }
            }
            2 => {
                self.third = Some(chosen);
                return;
            }
            3 => {
                self.fourth = Some(chosen);
                self.active = 1;
                return;
            }
            _ => self.second = Some(chosen),
        }
        if self.base == Some(Base::Middle) && self.second.is_some() && self.third.is_none() {
            self.active = 2;
        }
        if self.second.is_some() && self.planar() && self.third.is_none() {
            self.active = 2;
        }
        self.measure();
    }

    /// Opens on constraint `id` (Edit Constraint).
    fn open_on(&mut self, cx: &Cx, id: ConstraintId) -> bool {
        let Some(k) = cx.doc.product().and_then(|p| p.constraint(id)).cloned() else {
            return false;
        };
        self.base = match k.kind {
            ConstraintKind::Coincidence { orientation } => {
                self.orientation = orientation;
                Some(Base::Coincidence)
            }
            ConstraintKind::Contact => Some(Base::Contact),
            ConstraintKind::Offset {
                distance,
                orientation,
            } => {
                self.distance = distance;
                self.orientation = orientation;
                Some(Base::Offset)
            }
            ConstraintKind::Angle {
                mode,
                angle,
                sector,
            } => {
                self.mode = mode;
                self.angle = angle;
                self.sector = sector;
                Some(Base::Angle)
            }
            ConstraintKind::Middle { orientation } => {
                self.orientation = orientation;
                Some(Base::Middle)
            }
            ConstraintKind::Frame => Some(Base::Frame),
            ConstraintKind::Fix { component, at } => {
                self.base = Some(Base::Fix);
                self.fix = Some((component, at));
                self.in_space = at.is_some();
                self.editing = Some(id);
                return true;
            }
            // Fix Together has its own dialog.
            ConstraintKind::FixTogether => return false,
        };
        self.tangent = k.tangent;
        self.limited = k.limits.is_some();
        self.limits = k.limits.unwrap_or([k.value().unwrap_or(0.0); 2]);
        self.typed = true;
        self.editing = Some(id);
        self.made = None;
        let Some(built) = AsBuilt::of(cx) else {
            return false;
        };
        let chosen: Vec<Option<Chosen>> = k
            .elements
            .iter()
            .map(|r| {
                let item = built.item_of(r);
                let element = built.element(r);
                Some(Chosen {
                    item,
                    reference: r.clone(),
                    element,
                })
            })
            .collect();
        self.first = chosen.first().cloned().flatten();
        self.second = chosen.get(1).cloned().flatten();
        self.third = chosen.get(2).cloned().flatten();
        self.fourth = chosen.get(3).cloned().flatten();
        // Reconnect: the box whose element is gone waits for the new one.
        let gone = |c: &Option<Chosen>| c.as_ref().is_some_and(|c| c.element.is_none());
        self.active = [&self.first, &self.second, &self.third, &self.fourth]
            .iter()
            .position(|c| gone(c))
            .unwrap_or(1);
        true
    }

    /// Whether every element of the constraint edited is still found.
    fn connected(&self) -> bool {
        [&self.first, &self.second, &self.third, &self.fourth]
            .iter()
            .filter_map(|c| c.as_ref())
            .all(|c| c.element.is_some())
    }
}

/// The constraint selected (in the tree), if one is.
fn selected_constraint(cx: &Cx) -> Option<ConstraintId> {
    let p = cx.doc.product()?;
    cx.selection.iter().find_map(|s| match s {
        SelItem::Feature(f) => constraint_of(*f).filter(|id| p.constraint(*id).is_some()),
        _ => None,
    })
}

impl Command for ConstraintDialog {
    /// The value rows drive the constraint's value as a parameter: the one
    /// edited, or the one OK made.
    fn param_target(&self, key: &str) -> Option<crate::params::ParamRef> {
        let id = self.made.or(self.editing)?;
        let path = match key {
            "f_asm_offset" => crate::asm_constraint::PARAM_OFFSET,
            "f_asm_angle" => crate::asm_constraint::PARAM_ANGLE,
            _ => return None,
        };
        Some(crate::params::ParamRef::feature(constraint_item(id), path))
    }

    fn formula_row(&self, key: &str) -> Option<bool> {
        matches!(key, "f_asm_offset" | "f_asm_angle").then_some(true)
    }

    fn id(&self) -> &'static str {
        match self.base {
            _ if self.editing.is_some() => "asm_constraint_edit",
            Some(Base::Coincidence) => "asm_coincidence",
            Some(Base::Contact) => "asm_contact",
            Some(Base::Offset) => "asm_offset",
            Some(Base::Angle) => "asm_angle",
            Some(Base::Middle) => "asm_middle",
            Some(Base::Frame) => "asm_frame",
            Some(Base::Quick) => "asm_quick_constraint",
            None | Some(Base::Fix) => "asm_constraint_edit",
        }
    }

    fn prompt(&self) -> &'static str {
        if matches!(self.base, None | Some(Base::Fix)) {
            "prompt_asm_pick_constraint"
        } else if self.base == Some(Base::Frame) {
            "prompt_asm_frame"
        } else if self.active == 3 || (self.active == 2 && self.base == Some(Base::Middle)) {
            "prompt_asm_other_face"
        } else if self.active == 0 {
            "prompt_asm_first"
        } else if self.active == 2 {
            "prompt_asm_axis"
        } else {
            "prompt_asm_second"
        }
    }

    fn request(&self) -> Request {
        Request {
            pick: Some(if matches!(self.base, None | Some(Base::Fix)) {
                SelFilter::AsmConstraint
            } else {
                SelFilter::AsmElement
            }),
            point: false,
            dialog: true,
        }
    }

    fn reads_selection(&self) -> bool {
        self.base.is_some()
    }

    fn begin(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        if self.base.is_none() {
            if let Some(id) = selected_constraint(cx) {
                if !self.open_on(cx, id) {
                    return Err("err_asm_pick_constraint");
                }
            }
            return Ok(Flow::Continue);
        }
        self.creation = cx.constraints.creation;
        self.at_once = cx.options.flag(&crate::settings::UPDATE_AT_ONCE);
        kept_rows::recall(cx, self, &[AT_ONCE]);
        // What is selected already fills the boxes, in order.
        for item in &cx.selection.clone() {
            if self.second.is_none() {
                self.take(cx, choose(cx, item));
            }
        }
        // What was selected and does not suit is passed over in silence.
        self.refused = None;
        Ok(Flow::Continue)
    }

    fn refined(&self) -> bool {
        self.editing.is_some() && self.limited
    }

    fn fields(&self) -> Vec<Field> {
        let Some(base) = self.base else {
            return vec![Field {
                key: "f_asm_constraint",
                value: FieldValue::Slot {
                    filled: None,
                    active: true,
                },
            }];
        };
        let mut out = vec![
            Field {
                key: "f_asm_first",
                value: slot(self.first.as_ref(), self.active == 0),
            },
            Field {
                key: "f_asm_second",
                value: slot(self.second.as_ref(), self.active == 1),
            },
        ];
        match base {
            Base::Coincidence | Base::Offset => {
                if base == Base::Offset {
                    out.push(Field {
                        key: "f_asm_offset",
                        value: FieldValue::Length(self.distance),
                    });
                }
                out.push(Field {
                    key: "f_asm_orientation",
                    value: FieldValue::Choice {
                        options: Orientation::KEYS,
                        selected: self.orientation.index(),
                    },
                });
            }
            Base::Angle => {
                out.push(Field {
                    key: "f_asm_angle_mode",
                    value: FieldValue::Choice {
                        options: AngleMode::KEYS,
                        selected: self.mode.index(),
                    },
                });
                if self.mode == AngleMode::Planar {
                    out.push(Field {
                        key: "f_asm_axis",
                        value: slot(self.third.as_ref(), self.active == 2),
                    });
                }
                out.push(Field {
                    key: "f_asm_angle",
                    value: FieldValue::Angle(self.angle),
                });
                out.push(Field {
                    key: "f_asm_angle_sector",
                    value: FieldValue::Choice {
                        options: SECTOR_KEYS,
                        selected: self.sector as usize,
                    },
                });
            }
            Base::Middle => {
                out.push(Field {
                    key: "f_asm_second_face",
                    value: slot(self.third.as_ref(), self.active == 2),
                });
                out.push(Field {
                    key: "f_asm_first_face",
                    value: slot(self.fourth.as_ref(), self.active == 3),
                });
                out.push(Field {
                    key: "f_asm_orientation",
                    value: FieldValue::Choice {
                        options: Orientation::KEYS,
                        selected: self.orientation.index(),
                    },
                });
            }
            Base::Frame => {}
            Base::Contact => out.push(choice(
                "f_asm_contact_kind",
                Tangent::KEYS,
                Tangent::index(self.tangent),
            )),
            Base::Quick => out.push(Field {
                key: "f_asm_quick_kind",
                value: FieldValue::Info(match self.quick_kind() {
                    Some(k) => k.command(),
                    None if self.second.is_some() => "asm_quick_none",
                    None => "asm_quick_waiting",
                }),
            }),
            Base::Fix => {
                return vec![Field {
                    key: "f_asm_fix_in_space",
                    value: FieldValue::Bool(self.in_space),
                }]
            }
        }
        if self.editing.is_some() {
            out.push(Field {
                key: "f_asm_connection",
                value: FieldValue::Info(if self.connected() {
                    "asm_connected"
                } else {
                    "asm_disconnected"
                }),
            });
        } else {
            out.push(Field {
                key: "f_asm_creation_mode",
                value: FieldValue::Choice {
                    options: Creation::KEYS,
                    selected: self.creation as usize,
                },
            });
        }
        out.push(flag(AT_ONCE, self.at_once));
        out.push(more_heading());
        out.push(Field {
            key: "f_asm_swap",
            value: FieldValue::Button {
                enabled: self.base != Some(Base::Middle)
                    && (self.first.is_some() || self.second.is_some()),
            },
        });
        if self.valued() {
            out.push(flag("f_asm_limited", self.limited));
            if self.limited {
                let value = |v| match base {
                    Base::Angle => FieldValue::Angle(v),
                    _ => FieldValue::Length(v),
                };
                let rows = ["f_asm_limit_low", "f_asm_limit_high"];
                out.extend(rows.into_iter().zip(self.limits).map(|(key, v)| Field {
                    key,
                    value: value(v),
                }));
            }
        }
        out
    }

    fn field_enabled(&self, key: &str) -> bool {
        match key {
            // Planes only (greyed otherwise).
            "f_asm_orientation" => self.planes() || (self.first.is_none() || self.second.is_none()),
            "f_asm_offset" => !self.limited,
            "f_asm_angle" => self.mode.valued() && !self.limited,
            "f_asm_angle_sector" => self.mode.valued(),
            _ => true,
        }
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        match (key, value) {
            ("f_asm_first", FieldValue::Slot { filled, .. }) => {
                if filled.is_none() {
                    self.first = None;
                }
                self.active = 0;
            }
            ("f_asm_second", FieldValue::Slot { filled, .. }) => {
                if filled.is_none() {
                    self.second = None;
                }
                self.active = 1;
            }
            ("f_asm_axis" | "f_asm_second_face", FieldValue::Slot { filled, .. }) => {
                if filled.is_none() {
                    self.third = None;
                }
                self.active = 2;
            }
            ("f_asm_first_face", FieldValue::Slot { filled, .. }) => {
                if filled.is_none() {
                    self.fourth = None;
                }
                self.active = 3;
            }
            ("f_asm_angle_sector", FieldValue::Choice { selected, .. }) => {
                // The same geometry, shown in the other sector.
                let sector = selected.min(3) as u8;
                let shown = |v| shown_in(geometric(v, self.sector), sector);
                self.angle = shown(self.angle);
                self.limits = self.limits.map(shown);
                self.limits.sort_by(f64::total_cmp);
                self.sector = sector;
            }
            ("f_asm_offset", FieldValue::Length(v)) => {
                self.distance = v;
                self.typed = true;
            }
            ("f_asm_angle", FieldValue::Angle(v)) => {
                self.angle = v;
                self.typed = true;
            }
            ("f_asm_creation_mode", FieldValue::Choice { selected, .. }) => {
                self.creation = Creation::from_index(selected);
            }
            ("f_asm_orientation", FieldValue::Choice { selected, .. }) => {
                self.orientation = Orientation::from_index(selected);
            }
            ("f_asm_angle_mode", FieldValue::Choice { selected, .. }) => {
                self.mode = AngleMode::from_index(selected);
                if self.planar() && self.second.is_some() && self.third.is_none() {
                    self.active = 2;
                } else if self.active == 2 && !self.planar() {
                    self.active = 1;
                }
            }
            ("f_asm_fix_in_space", FieldValue::Bool(v)) => self.in_space = v,
            ("f_asm_contact_kind", FieldValue::Choice { selected, .. }) => {
                self.tangent = Tangent::from_index(selected)
            }
            (AT_ONCE, FieldValue::Bool(b)) => self.at_once = b,
            ("f_asm_limited", FieldValue::Bool(b)) => {
                self.limited = b;
                // They start at the value there is now.
                if b && self.limits[0] == self.limits[1] {
                    let v = if self.base == Some(Base::Angle) {
                        self.angle
                    } else {
                        self.distance
                    };
                    self.limits = [v; 2];
                }
            }
            ("f_asm_limit_low", FieldValue::Length(v) | FieldValue::Angle(v)) => self.limits[0] = v,
            ("f_asm_limit_high", FieldValue::Length(v) | FieldValue::Angle(v)) => {
                self.limits[1] = v
            }
            _ => {}
        }
    }

    fn pick(&mut self, cx: &mut Cx, item: &SelItem) -> Flow {
        if matches!(self.base, None | Some(Base::Fix)) {
            if let SelItem::Feature(f) = item {
                if let Some(id) = constraint_of(*f) {
                    self.open_on(cx, id);
                }
            }
            return Flow::Continue;
        }
        self.refused = None;
        self.take(cx, choose(cx, item));
        Flow::Continue
    }

    fn press(&mut self, _cx: &mut Cx, key: &str) -> Result<Flow, &'static str> {
        if key == "f_asm_swap" {
            self.swap();
        }
        Ok(Flow::Continue)
    }

    fn pick_element(&mut self, cx: &mut Cx, element: &ElementRef) -> bool {
        if matches!(self.base, None | Some(Base::Fix)) {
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
        match self.request().pick {
            Some(SelFilter::AsmElement) => refusal_of(cx, item),
            _ => Some("err_asm_pick_constraint"),
        }
    }

    fn prefers(&self, cx: &Cx, item: &SelItem) -> bool {
        matches!(self.base, None | Some(Base::Fix))
            || choose(cx, item).is_ok_and(|p| self.fits(cx, p).is_ok())
    }

    fn abandoned(&self) -> Option<&'static str> {
        let started = (self.first.is_some() && !self.carried) || self.second.is_some();
        (self.editing.is_none() && started).then_some("note_asm_not_made")
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        if let (Some(Base::Fix), Some(id), Some((component, at))) =
            (self.base, self.editing, self.fix)
        {
            // Made in space now: it holds the component where it is.
            let at = match at {
                Some(at) => Some(at),
                None => cx
                    .doc
                    .product()
                    .and_then(|p| p.world(component))
                    .map(|t| Placement::from_transform(&t)),
            };
            self.fix = Some((component, at));
            let kind = self.kind().ok_or("err_asm_pick_constraint")?;
            cx.doc.checkpoint();
            if let Some(k) = cx.doc.product_mut().and_then(|p| p.constraint_mut(id)) {
                k.kind = kind;
            }
            refresh(cx);
            cx.selection = vec![SelItem::Feature(constraint_item(id))];
            return Ok(Flow::Finish);
        }
        let (Some(a), Some(b)) = (&self.first, &self.second) else {
            return Err("err_asm_two_elements");
        };
        let kind = match self.base {
            Some(Base::Quick) => self.quick_kind().ok_or("err_asm_quick_none")?,
            _ => self.kind().ok_or("err_asm_pick_constraint")?,
        };
        let (Some(ea), Some(eb)) = (&a.element, &b.element) else {
            return Err("err_asm_reconnect");
        };
        let tangent = match kind {
            ConstraintKind::Contact => self.tangent,
            _ => None,
        };
        suits_as(&kind, tangent, ea, eb)?;
        let limits = self.range();
        if let Some(l) = limits {
            asm_limits::check(&kind, l)?;
        }
        let mut elements = vec![a.reference.clone(), b.reference.clone()];
        if self.planar() {
            let axis = self.third.as_ref().ok_or("err_asm_planar_axis")?;
            elements.push(axis.reference.clone());
        }
        if self.base == Some(Base::Middle) {
            // The box may hold a face of a component picked before.
            let other = self.third.as_ref().ok_or("err_asm_middle_face")?;
            if child_of(cx, other) != child_of(cx, b) {
                return Err("err_asm_middle_two");
            }
            elements.push(other.reference.clone());
            if let Some(own) = &self.fourth {
                if child_of(cx, own) != child_of(cx, a) {
                    return Err("err_asm_middle_two");
                }
                elements.push(own.reference.clone());
            }
        }
        let owner = cx.constraints.active;
        cx.constraints.creation = self.creation;
        cx.doc.checkpoint();
        let p = cx.doc.product_mut().ok_or("err_asm_two_elements")?;
        let id = match self.editing.and_then(|id| p.constraint_mut(id)) {
            Some(k) => {
                k.kind = kind;
                k.elements = elements;
                k.limits = limits;
                k.tangent = tangent;
                k.id
            }
            None => {
                let id = p.add_constraint(kind, elements);
                if let Some(k) = p.constraint_mut(id) {
                    k.owner = owner;
                    k.limits = limits;
                    k.tangent = tangent;
                }
                id
            }
        };
        // The constraint made is the one the value rows' formulas drive
        // (`param_target`, committed after OK).
        self.made = Some(id);
        refresh(cx);
        cx.note = crate::asm_notes::after_made(cx, id);
        if self.editing.is_none() {
            kept_rows::remember(cx, self, &[AT_ONCE]);
        }
        if self.at_once {
            // The constraint is made whether or not it can hold: a refusal
            // is said by its state and the note Update leaves.
            let made = cx.note.take();
            let _ = update(cx);
            cx.note = cx.note.take().or(made);
        }
        cx.selection = vec![SelItem::Feature(constraint_item(id))];
        Ok(Flow::Finish)
    }

    fn go_on(&mut self, _cx: &mut Cx) -> bool {
        if self.editing.is_some() || self.creation == Creation::Default {
            return false;
        }
        let second = self.second.take();
        if self.creation == Creation::Chain {
            self.first = second;
        }
        self.third = None;
        self.fourth = None;
        self.active = 1;
        self.carried = true;
        self.typed = false;
        self.made = None;
        true
    }
}

/// Deactivate / Activate (`asm_constraint_toggle`): the selected
/// constraints change state at once; with none, a dialog takes one.
#[derive(Default)]
pub struct ToggleConstraint {
    target: Option<ConstraintId>,
}

impl ToggleConstraint {
    pub fn new() -> Self {
        Self::default()
    }
}

/// Deactivates `ids` (activates them when all are inactive), one undo step.
fn toggle(cx: &mut Cx, ids: &[ConstraintId]) -> bool {
    let Some(p) = cx.doc.product() else {
        return false;
    };
    let ids: Vec<ConstraintId> = ids
        .iter()
        .copied()
        .filter(|id| p.constraint(*id).is_some())
        .collect();
    if ids.is_empty() {
        return false;
    }
    let on = ids
        .iter()
        .all(|id| p.constraint(*id).is_some_and(|k| !k.active));
    cx.doc.checkpoint();
    if let Some(p) = cx.doc.product_mut() {
        for id in ids {
            if let Some(k) = p.constraint_mut(id) {
                k.active = on;
            }
        }
    }
    refresh(cx);
    true
}

impl Command for ToggleConstraint {
    fn id(&self) -> &'static str {
        "asm_constraint_toggle"
    }

    fn prompt(&self) -> &'static str {
        "prompt_asm_pick_constraint"
    }

    fn request(&self) -> Request {
        Request {
            pick: Some(SelFilter::AsmConstraint),
            point: false,
            dialog: true,
        }
    }

    fn begin(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        let ids: Vec<ConstraintId> = cx
            .selection
            .iter()
            .filter_map(|s| match s {
                SelItem::Feature(f) => constraint_of(*f),
                _ => None,
            })
            .collect();
        if toggle(cx, &ids) {
            return Ok(Flow::Finish);
        }
        Ok(Flow::Continue)
    }

    fn fields(&self) -> Vec<Field> {
        vec![Field {
            key: "f_asm_constraint",
            value: FieldValue::Slot {
                filled: self.target.map(|id| Pick::Feature(constraint_item(id))),
                active: true,
            },
        }]
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        if let ("f_asm_constraint", FieldValue::Slot { filled: None, .. }) = (key, value) {
            self.target = None;
        }
    }

    fn pick(&mut self, cx: &mut Cx, item: &SelItem) -> Flow {
        if let SelItem::Feature(f) = item {
            if let Some(id) = constraint_of(*f) {
                if cx.doc.product().is_some_and(|p| p.constraint(id).is_some()) {
                    self.target = Some(id);
                }
            }
        }
        Flow::Continue
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        let id = self.target.ok_or("err_asm_pick_constraint")?;
        toggle(cx, &[id]);
        Ok(Flow::Finish)
    }
}

/// Update of a product (`asm_update`): the constraints move the
/// components.
pub struct UpdateProduct;

impl Command for UpdateProduct {
    fn id(&self) -> &'static str {
        "asm_update"
    }

    fn prompt(&self) -> &'static str {
        "prompt_asm_update"
    }

    fn request(&self) -> Request {
        Request {
            pick: None,
            point: false,
            dialog: false,
        }
    }

    fn begin(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        update(cx)?;
        Ok(Flow::Finish)
    }
}
