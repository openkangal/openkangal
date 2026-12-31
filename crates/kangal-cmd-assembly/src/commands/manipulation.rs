// SPDX-License-Identifier: AGPL-3.0-or-later
//! Moving components (docs/design/assembly.md "Moving components"):
//! Manipulation (`asm_manipulation`, Manipulation Parameters), the
//! compass dialog (`compass_edit`, Parameters for Compass
//! Manipulation), Reset Compass (`compass_reset`) and Fix Component
//! (`asm_fix`). The drags themselves are the session's (session_move.rs);
//! these commands say how a drag moves and move by typed values.

use super::absent_rows::{AbsentRows, ABSENT};
use crate::command::{
    more_heading, Command, Cx, Field, FieldValue, Flow, ListRow, Pick, Request, SelFilter, SelItem,
};
use crate::compass::{DragRules, Motion, Placed};
use crate::product::{component_of, view_id, ComponentId, Product};
use crate::session_move::move_compass_by;
use crate::transformation::{item_geometry, Geometry};
use glam::DVec3;
use kangal_kernel::transform::Transform;
use std::f64::consts::PI;

/// The moves of the Manipulation dialog, in list order.
const MODES: &[&str] = &[
    "manip_along_x",
    "manip_along_y",
    "manip_along_z",
    "manip_along_line",
    "manip_in_xy",
    "manip_in_yz",
    "manip_in_xz",
    "manip_in_plane",
    "manip_about_x",
    "manip_about_y",
    "manip_about_z",
    "manip_about_axis",
];

/// The modes that take a reference (a line, a plane, an axis).
const ALONG_LINE: usize = 3;
const IN_PLANE: usize = 7;
const ABOUT_AXIS: usize = 11;

/// What a selection box shows for `item` of the view.
fn pick_of(cx: &Cx, item: &SelItem) -> Option<Pick> {
    match item {
        SelItem::Feature(f) => Some(Pick::Feature(*f)),
        SelItem::Sub { feature, name } => {
            let shape = cx.build.shape(*feature)?;
            let sub = shape.resolve(name).ok()?;
            Some(Pick::Sub(*feature, sub))
        }
        _ => None,
    }
}

/// The command `asm_manipulation`.
#[derive(Default)]
pub struct Manipulation {
    mode: usize,
    reference: Option<SelItem>,
    shown: Option<Pick>,
    /// What a drag heeds: constraints, clashes, steps, faces near by.
    rules: DragRules,
    /// What a clash is not looked for with.
    absent: AbsentRows,
}

impl Manipulation {
    pub fn new() -> Self {
        Self::default()
    }

    fn needs_reference(&self) -> bool {
        matches!(self.mode, ALONG_LINE | IN_PLANE | ABOUT_AXIS)
    }

    fn filter(&self) -> SelFilter {
        match self.mode {
            IN_PLANE => SelFilter::Plane,
            ABOUT_AXIS => SelFilter::Axis,
            _ => SelFilter::Direction,
        }
    }
}

impl Command for Manipulation {
    fn id(&self) -> &'static str {
        "asm_manipulation"
    }

    fn prompt(&self) -> &'static str {
        if self.needs_reference() && self.reference.is_none() {
            "prompt_manip_reference"
        } else {
            "prompt_manip_drag"
        }
    }

    fn request(&self) -> Request {
        Request {
            pick: self.needs_reference().then(|| self.filter()),
            point: false,
            dialog: true,
        }
    }

    fn fields(&self) -> Vec<Field> {
        let mut out = vec![
            Field {
                key: "f_manip_mode",
                value: FieldValue::Choice {
                    options: MODES,
                    selected: self.mode,
                },
            },
            Field {
                key: "f_manip_reference",
                value: FieldValue::Slot {
                    filled: self.shown.filter(|_| self.needs_reference()),
                    active: self.needs_reference(),
                },
            },
            Field {
                key: "f_with_constraints",
                value: FieldValue::Bool(self.rules.respect),
            },
            Field {
                key: "f_manip_linkage",
                value: FieldValue::Bool(self.rules.linkage),
            },
            Field {
                key: "f_clash_detection",
                value: FieldValue::Choice {
                    options: crate::clash::Watch::KEYS,
                    selected: self.rules.watch.index(),
                },
            },
        ];
        let watches = self.rules.watch != crate::clash::Watch::Off;
        out.extend(self.absent.field().filter(|_| watches));
        out.extend([
            Field {
                key: "f_manip_snap",
                value: FieldValue::Bool(self.rules.snap),
            },
            more_heading(),
            Field {
                key: "f_manip_step",
                value: FieldValue::Length(self.rules.steps.length),
            },
            Field {
                key: "f_manip_step_angle",
                value: FieldValue::Angle(self.rules.steps.angle),
            },
        ]);
        out
    }

    fn rows(&self, key: &str) -> Vec<ListRow> {
        match key {
            ABSENT => self.absent.rows(),
            _ => Vec::new(),
        }
    }

    fn begin(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        self.rules = DragRules {
            respect: cx.options.flag(&crate::settings::RESPECT),
            ..cx.constraints.drag
        };
        self.absent = AbsentRows::of(cx, &[]);
        Ok(Flow::Continue)
    }

    fn field_enabled(&self, key: &str) -> bool {
        match key {
            "f_manip_reference" => self.needs_reference(),
            // A linkage keeps its constraints by itself.
            "f_with_constraints" => !self.rules.linkage,
            _ => true,
        }
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        match (key, value) {
            ("f_manip_mode", FieldValue::Choice { selected, .. }) if selected < MODES.len() => {
                if selected != self.mode {
                    self.mode = selected;
                    self.reference = None;
                    self.shown = None;
                }
            }
            ("f_manip_reference", FieldValue::Slot { filled: None, .. }) => {
                self.reference = None;
                self.shown = None;
            }
            ("f_with_constraints", FieldValue::Bool(on)) => self.rules.respect = on,
            ("f_manip_linkage", FieldValue::Bool(on)) => self.rules.linkage = on,
            ("f_manip_snap", FieldValue::Bool(on)) => self.rules.snap = on,
            ("f_manip_step", FieldValue::Length(v)) if v.is_finite() => {
                self.rules.steps.length = v.max(0.0);
            }
            ("f_manip_step_angle", FieldValue::Angle(v)) if v.is_finite() => {
                self.rules.steps.angle = v.max(0.0);
            }
            ("f_clash_detection", FieldValue::Choice { selected, .. })
                if selected < crate::clash::Watch::KEYS.len() =>
            {
                self.rules.watch = crate::clash::Watch::from_index(selected);
            }
            _ => {}
        }
    }

    fn pick(&mut self, cx: &mut Cx, item: &SelItem) -> Flow {
        if self.needs_reference() {
            self.reference = Some(item.clone());
            self.shown = pick_of(cx, item);
        }
        Flow::Continue
    }

    fn drag_rules(&self) -> Option<DragRules> {
        Some(self.rules)
    }

    fn drag_motion(&self, cx: &Cx, centre: DVec3) -> Option<Result<Motion, &'static str>> {
        let reference = || {
            self.reference
                .as_ref()
                .and_then(|r| item_geometry(cx, r))
                .ok_or("err_manip_reference")
        };
        let axis = [DVec3::X, DVec3::Y, DVec3::Z];
        Some(match self.mode {
            m @ 0..=2 => Ok(Motion::Along(axis[m])),
            ALONG_LINE => reference().and_then(|g| {
                g.direction()
                    .map(Motion::Along)
                    .ok_or("err_manip_reference")
            }),
            // The XY plane is that of Z; YZ that of X; XZ that of Y.
            4 => Ok(Motion::InPlane(DVec3::Z)),
            5 => Ok(Motion::InPlane(DVec3::X)),
            6 => Ok(Motion::InPlane(DVec3::Y)),
            IN_PLANE => reference().and_then(|g| match g {
                Geometry::Plane(p) => Ok(Motion::InPlane(p.normal())),
                _ => Err("err_manip_reference"),
            }),
            m @ 8..=10 => Ok(Motion::About {
                origin: centre,
                dir: axis[m - 8],
            }),
            _ => reference().and_then(|g| {
                g.axis()
                    .map(|(origin, dir)| Motion::About { origin, dir })
                    .ok_or("err_manip_reference")
            }),
        })
    }

    fn ok(&mut self, _cx: &mut Cx) -> Result<Flow, &'static str> {
        Ok(Flow::Finish)
    }
}

/// The compass axes the dialog's increments go along and about.
const AXES: &[&str] = &["compass_u", "compass_v", "compass_w"];

/// The command `compass_edit`: where the compass is, what it moves, and
/// moves by typed increments or to a typed position.
pub struct EditCompass {
    /// The compass as it is now (kept in step with `Cx::compass`).
    compass: Option<Placed>,
    /// The position typed, while it differs from where the compass is.
    target: DVec3,
    axis: usize,
    step: f64,
    angle: f64,
    shown: Option<Pick>,
}

impl Default for EditCompass {
    fn default() -> Self {
        EditCompass {
            compass: None,
            target: DVec3::ZERO,
            axis: 0,
            step: 10.0,
            angle: PI / 12.0,
            shown: None,
        }
    }
}

impl EditCompass {
    pub fn new() -> Self {
        Self::default()
    }

    /// Takes the compass of `cx` (after a move, a pick, an undo).
    fn follow(&mut self, cx: &Cx) {
        self.compass = cx.compass.clone();
        if let Some(c) = &self.compass {
            self.target = c.origin;
        }
        if self.compass.is_none() {
            self.shown = None;
        }
    }

    fn moves(&self) -> bool {
        self.compass.as_ref().is_some_and(|c| !c.on.is_empty())
    }
}

impl Command for EditCompass {
    fn id(&self) -> &'static str {
        "compass_edit"
    }

    fn prompt(&self) -> &'static str {
        if self.moves() {
            "prompt_compass_move"
        } else {
            "prompt_compass_on"
        }
    }

    fn request(&self) -> Request {
        Request {
            pick: Some(SelFilter::Component),
            point: false,
            dialog: true,
        }
    }

    fn begin(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        self.follow(cx);
        Ok(Flow::Continue)
    }

    fn fields(&self) -> Vec<Field> {
        let moves = self.moves();
        let mut rows = vec![Field {
            key: "f_compass_on",
            value: FieldValue::Slot {
                filled: self.shown,
                active: true,
            },
        }];
        for (key, v) in [
            ("f_compass_x", self.target.x),
            ("f_compass_y", self.target.y),
            ("f_compass_z", self.target.z),
        ] {
            rows.push(Field {
                key,
                value: FieldValue::Length(v),
            });
        }
        let button = |key| Field {
            key,
            value: FieldValue::Button { enabled: moves },
        };
        rows.push(button("f_compass_apply"));
        rows.push(Field {
            key: "f_compass_axis",
            value: FieldValue::Choice {
                options: AXES,
                selected: self.axis,
            },
        });
        rows.push(Field {
            key: "f_compass_step",
            value: FieldValue::Length(self.step),
        });
        rows.push(button("f_compass_minus"));
        rows.push(button("f_compass_plus"));
        rows.push(Field {
            key: "f_compass_angle",
            value: FieldValue::Angle(self.angle),
        });
        rows.push(button("f_compass_turn_minus"));
        rows.push(button("f_compass_turn_plus"));
        rows
    }

    fn field_enabled(&self, key: &str) -> bool {
        // The position belongs to a compass on components.
        !matches!(key, "f_compass_x" | "f_compass_y" | "f_compass_z") || self.moves()
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        match (key, value) {
            ("f_compass_x", FieldValue::Length(v)) => self.target.x = v,
            ("f_compass_y", FieldValue::Length(v)) => self.target.y = v,
            ("f_compass_z", FieldValue::Length(v)) => self.target.z = v,
            ("f_compass_axis", FieldValue::Choice { selected, .. }) if selected < 3 => {
                self.axis = selected
            }
            ("f_compass_step", FieldValue::Length(v)) => self.step = v,
            ("f_compass_angle", FieldValue::Angle(v)) => self.angle = v,
            _ => {}
        }
    }

    fn set_field_in(&mut self, cx: &mut Cx, key: &str, value: FieldValue) {
        // Emptying the box puts the compass back in the corner.
        if let ("f_compass_on", FieldValue::Slot { filled: None, .. }) = (key, value) {
            cx.compass = None;
            self.follow(cx);
            return;
        }
        self.set_field(key, value);
    }

    /// A component, or a face of one: the compass goes on it. On a planar
    /// face it lies on the face where it was picked (W along the normal);
    /// otherwise at the component's origin, along its axes.
    fn pick(&mut self, cx: &mut Cx, item: &SelItem) -> Flow {
        let (SelItem::Feature(f) | SelItem::Sub { feature: f, .. }) = item else {
            return Flow::Continue;
        };
        let Some(p) = cx.doc.product() else {
            return Flow::Continue;
        };
        let c: ComponentId = component_of(*f);
        let Some(world) = p.world(c) else {
            return Flow::Continue;
        };
        // The component picked itself (one inside a sub-product too: pick
        // it in the tree).
        let placed = match item_geometry(cx, item) {
            Some(Geometry::Plane(plane)) if matches!(item, SelItem::Sub { .. }) => {
                let at = cx
                    .pick_at
                    .map_or(plane.origin, |q| plane.point(plane.project(q), 0.0));
                Placed::facing(at, plane.normal(), vec![c])
            }
            _ => Placed {
                origin: world.translation,
                axes: world.rot,
                on: vec![c],
            },
        };
        cx.compass = Some(placed);
        self.shown = pick_of(cx, item).or(Some(Pick::Feature(view_id(c, 0))));
        self.follow(cx);
        Flow::Continue
    }

    fn sync(&mut self, cx: &mut Cx) {
        let typed = self
            .compass
            .as_ref()
            .is_some_and(|c| c.origin != self.target);
        let target = self.target;
        self.follow(cx);
        if typed {
            self.target = target;
        }
    }

    fn press(&mut self, cx: &mut Cx, key: &str) -> Result<Flow, &'static str> {
        let Some(c) = cx.compass.clone() else {
            return Err("err_compass_on_nothing");
        };
        let axis = c.axis(self.axis);
        let t = match key {
            "f_compass_apply" => Transform::translation(self.target - c.origin),
            "f_compass_minus" => Transform::translation(-axis * self.step),
            "f_compass_plus" => Transform::translation(axis * self.step),
            "f_compass_turn_minus" | "f_compass_turn_plus" => {
                let sign = if key == "f_compass_turn_plus" {
                    1.0
                } else {
                    -1.0
                };
                Transform::rotation(c.origin, axis, sign * self.angle)
                    .ok_or("err_compass_on_nothing")?
            }
            _ => return Ok(Flow::Continue),
        };
        move_compass_by(cx, &t)?;
        self.follow(cx);
        Ok(Flow::Continue)
    }

    fn ok(&mut self, _cx: &mut Cx) -> Result<Flow, &'static str> {
        Ok(Flow::Finish)
    }
}

/// The command `compass_reset`: the compass goes back to the corner.
#[derive(Default)]
pub struct ResetCompass;

impl Command for ResetCompass {
    fn id(&self) -> &'static str {
        "compass_reset"
    }

    fn request(&self) -> Request {
        Request {
            pick: None,
            point: false,
            dialog: false,
        }
    }

    fn prompt(&self) -> &'static str {
        "prompt_idle"
    }

    fn begin(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        cx.compass = None;
        Ok(Flow::Finish)
    }
}

/// The command `asm_fix`: Fix Component. On selected components it acts at
/// once: all fixed already, they are freed; else they are all fixed. With
/// nothing selected, a dialog takes the component.
#[derive(Default)]
pub struct FixComponent {
    target: Option<ComponentId>,
}

impl FixComponent {
    pub fn new() -> Self {
        Self::default()
    }
}

/// Fixes the components `on` (frees them when all are fixed), as one undo
/// step. Returns whether anything changed.
fn toggle_fixed(cx: &mut Cx, on: &[ComponentId]) -> bool {
    let Some(p) = cx.doc.product() else {
        return false;
    };
    let on: Vec<ComponentId> = on
        .iter()
        .copied()
        .filter(|&c| p.component(c).is_some())
        .collect();
    if on.is_empty() {
        return false;
    }
    let fix = !on.iter().all(|&c| p.is_fixed(c));
    let owner = cx.constraints.active;
    cx.doc.checkpoint();
    if let Some(p) = cx.doc.product_mut() {
        for c in on {
            set_fixed(p, c, fix, owner);
        }
    }
    crate::asm_constraint::refresh(cx);
    true
}

/// Fixes component `c` with a Fix constraint (activating the one it has),
/// or frees it (its Fix constraint goes). A new one belongs to product
/// `owner` (the active one).
pub(crate) fn set_fixed(p: &mut Product, c: ComponentId, fix: bool, owner: Option<ComponentId>) {
    use crate::asm_constraint::ConstraintKind;
    let mine =
        |k: &ConstraintKind| matches!(k, ConstraintKind::Fix { component, .. } if *component == c);
    if fix {
        let here = p.fix_here(c);
        match p.constraints.iter_mut().find(|k| mine(&k.kind)) {
            Some(k) => {
                k.active = true;
                k.kind = here;
            }
            None => {
                let id = p.add_constraint(here, Vec::new());
                if let Some(k) = p.constraint_mut(id) {
                    k.owner = owner;
                }
            }
        }
    } else {
        p.constraints.retain(|k| !mine(&k.kind));
    }
}

impl Command for FixComponent {
    fn id(&self) -> &'static str {
        "asm_fix"
    }

    fn prompt(&self) -> &'static str {
        "prompt_asm_fix"
    }

    fn request(&self) -> Request {
        Request {
            pick: Some(SelFilter::Component),
            point: false,
            dialog: true,
        }
    }

    fn begin(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        let Some(p) = cx.doc.product() else {
            return Ok(Flow::Continue);
        };
        let mut on: Vec<ComponentId> = Vec::new();
        for item in &cx.selection {
            if let SelItem::Feature(f) | SelItem::Sub { feature: f, .. } = item {
                let c = component_of(*f);
                if p.component(c).is_some() && !on.contains(&c) {
                    on.push(c);
                }
            }
        }
        if toggle_fixed(cx, &on) {
            return Ok(Flow::Finish);
        }
        Ok(Flow::Continue)
    }

    fn fields(&self) -> Vec<Field> {
        vec![Field {
            key: "f_component",
            value: FieldValue::Slot {
                filled: self.target.map(|c| Pick::Feature(view_id(c, 0))),
                active: true,
            },
        }]
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        if let ("f_component", FieldValue::Slot { filled: None, .. }) = (key, value) {
            self.target = None;
        }
    }

    fn pick(&mut self, cx: &mut Cx, item: &SelItem) -> Flow {
        if let SelItem::Feature(f) | SelItem::Sub { feature: f, .. } = item {
            let c = component_of(*f);
            if cx.doc.product().is_some_and(|p| p.component(c).is_some()) {
                self.target = Some(c);
            }
        }
        Flow::Continue
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        let c = self.target.ok_or("err_asm_fix_none")?;
        toggle_fixed(cx, &[c]);
        cx.selection = vec![SelItem::Feature(view_id(c, 0))];
        Ok(Flow::Finish)
    }
}
