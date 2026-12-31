// SPDX-License-Identifier: AGPL-3.0-or-later
//! Volute (Part Design): the Volute Definition dialog (docs/design/volute.md).
//! The wheel picked gives inlet, width, place and flow angle; without one
//! they are typed. Size Outlet fills outlet and tongue for the last section.
//! While values change the room of the flow is shown; OK makes the housing
//! around it, or the room itself.

use super::bladed_wheel::report::rounded;
use super::bladed_wheel::rows::{choice, flag, row, As, Row};
use super::feature::{self, note_row, note_text, Outcome};
use crate::body::{Body, Failure};
use crate::command::{
    more_heading, Command, Cx, Field, FieldValue, Flow, Pick, Request, SelFilter, SelItem, Unit,
};
use crate::doc::{FeatureId, FeatureKind};
use crate::i18n::Lang;
use crate::transformation::{item_of, pick_of, reference_of};
use crate::units::Quantity;
use crate::volute::shapes::{Growth, Shape, Sizes};
use crate::volute::{definition, tool, Followed, Volute, VoluteResult};
use kangal_kernel::geom::Mesh;
use kangal_kernel::tess::preview_mesh;
use std::sync::Arc;

const OF: &str = "f_vo_of";
const PLANE: &str = "f_vo_plane";
const CENTER: &str = "f_vo_center";
const SHAPE: &str = "f_vo_shape";
const GROWTH: &str = "f_vo_growth";
const RESULT: &str = "f_vo_result";
const SIZE: &str = "f_vo_size";
const TO_BACK: &str = "f_vo_to_back";
const CLOCKWISE: &str = "f_vo_clockwise";
const REVERSED: &str = "f_vo_reversed";
const NOTE: &str = "f_vo_note";

const SHAPES: [Shape; 3] = [Shape::Round, Shape::Trapezium, Shape::OneSided];
const SHAPE_NAMES: &[&str] = &["vo_round", "vo_trapezium", "vo_one_sided"];
const GROWTHS: [Growth; 2] = [Growth::Swirl, Growth::MeanSpeed];
const GROWTH_NAMES: &[&str] = &["vo_swirl", "vo_mean_speed"];
/// In the order of `VoluteResult::ALL`.
const RESULTS: &[&str] = &["vo_housing", "vo_fluid"];

/// The rows the wheel fills.
const INLET: [Row<Volute>; 3] = [
    row("f_vo_inlet", As::Length, |v| &mut v.spec.inlet),
    row("f_vo_width", As::Length, |v| &mut v.spec.width),
    row("f_vo_floor", As::Length, |v| &mut v.spec.floor),
];
const ANGLE: Row<Volute> = row("f_vo_angle", As::Angle, |v| &mut v.spec.flow_angle);
const OUTLET: [Row<Volute>; 2] = [
    row("f_vo_outlet", As::Length, |v| &mut v.spec.outlet),
    row("f_vo_outlet_length", As::Length, |v| {
        &mut v.spec.outlet_length
    }),
];
const WALL: Row<Volute> = row("f_vo_wall", As::Length, |v| &mut v.wall);
const TONGUE: Row<Volute> = row("f_vo_tongue", As::Length, |v| &mut v.spec.tongue);
const BASE: Row<Volute> = row("f_vo_base", As::Number, |v| &mut v.spec.base);
const FLANK: Row<Volute> = row("f_vo_flank", As::Angle, |v| &mut v.spec.flank);
const SPEED: Row<Volute> = row("f_vo_speed", As::Number, |v| &mut v.spec.speed);

/// The box the next pick fills.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Active {
    Of,
    Plane,
    Center,
}

/// The inputs a result was computed from.
struct Computed {
    data: Volute,
    followed: Option<Followed>,
    input: Option<Arc<Body>>,
    outcome: Outcome<Mesh>,
    /// What OK makes, not the room shown for it.
    exact: bool,
}

/// The Volute Definition dialog; also used to redefine one.
pub struct VoluteCommand {
    editing: Option<FeatureId>,
    data: Volute,
    active: Active,
    /// The dimensions with those of the wheel, as of the last update.
    followed: Option<Followed>,
    /// What the plane and centre boxes show.
    boxes: [Option<Pick>; 2],
    refused: Option<Failure>,
    computed: Option<Computed>,
}

impl Default for VoluteCommand {
    fn default() -> Self {
        VoluteCommand::of(None, Volute::default())
    }
}

fn reading(key: &'static str, value: f64, unit: Unit) -> Field {
    Field {
        key,
        value: FieldValue::Reading {
            value: rounded(value, 4),
            unit,
            approx: false,
        },
    }
}

impl VoluteCommand {
    fn of(editing: Option<FeatureId>, data: Volute) -> Self {
        VoluteCommand {
            editing,
            data,
            active: Active::Of,
            followed: None,
            boxes: [None; 2],
            refused: None,
            computed: None,
        }
    }

    pub fn edit(id: FeatureId, data: &Volute) -> Self {
        VoluteCommand::of(Some(id), data.clone())
    }

    /// Selects what the boxes hold in the view.
    pub fn show_selection(&self, cx: &mut Cx) {
        let picked = [&self.data.plane, &self.data.center];
        cx.selection = picked.into_iter().flatten().filter_map(item_of).collect();
        cx.selection.extend(self.data.of.map(SelItem::Feature));
    }

    fn failure(&self) -> Option<&Failure> {
        let made = self.computed.as_ref().and_then(|c| c.outcome.failure());
        self.refused.as_ref().or(made)
    }

    /// The dimensions as they count now.
    fn follow(&mut self, cx: &Cx) {
        self.boxes =
            [&self.data.plane, &self.data.center].map(|r| r.as_ref().map(|r| pick_of(cx, r)));
        self.followed = definition(&cx.doc, &self.data, self.editing).ok();
        if let Some(f) = &self.followed {
            // What the wheel gives stays when it is taken out of its box.
            self.data.spec = f.spec.clone();
        }
    }

    fn sizes(&self) -> Option<Sizes> {
        self.data.spec.sizes().ok()
    }

    fn size_outlet(&mut self) {
        // What cannot be sized is said by the note of the shape itself.
        let mut spec = self.data.spec.clone();
        if spec.suit().is_ok() {
            self.data.spec = spec;
        }
    }

    /// Brings the result up to date: the room, or when `exact` what OK makes.
    fn update(&mut self, cx: &Cx, exact: bool) {
        let exact = exact || self.data.result == VoluteResult::Fluid;
        let input = cx.build.input(&cx.doc, self.editing);
        let same = self.computed.as_ref().is_some_and(|c| {
            let body = match (&c.input, &input) {
                (Some(a), Some(b)) => Arc::ptr_eq(a, b),
                (None, None) => true,
                _ => false,
            };
            let values = c.data == self.data && c.followed == self.followed;
            body && values && (c.exact || !exact)
        });
        if same || kangal_kernel::interrupt::stopped() {
            return;
        }
        let shown = Volute {
            result: match exact {
                true => self.data.result,
                false => VoluteResult::Fluid,
            },
            ..self.data.clone()
        };
        let made = tool(&cx.doc, &cx.build, &shown, self.editing, input.as_deref());
        let made = made.and_then(|t| {
            let note = match exact {
                true => feature::body_takes(cx, self.editing, "Volute", true, "", &t)?,
                false => None,
            };
            Ok((preview_mesh(&t.solid), note))
        });
        if kangal_kernel::interrupt::stopped() {
            return;
        }
        self.computed = Some(Computed {
            data: self.data.clone(),
            followed: self.followed.clone(),
            input,
            outcome: Outcome::noted(made),
            exact,
        });
    }

    fn pick_item(&mut self, cx: &Cx, item: &SelItem) -> Result<(), Failure> {
        let picked = reference_of(item);
        let slot = match self.active {
            Active::Of => return self.pick_wheel(cx, item),
            Active::Plane => &mut self.data.plane,
            Active::Center => &mut self.data.center,
        };
        *slot = if *slot == picked { None } else { picked };
        Ok(())
    }

    /// Takes the wheel; a face of it stands for it. Picked again it is left.
    fn pick_wheel(&mut self, cx: &Cx, item: &SelItem) -> Result<(), Failure> {
        let id = match item {
            SelItem::Feature(id) => Some(*id),
            other => reference_of(other).and_then(|r| r.features().first().copied()),
        };
        let wheel = id.filter(|&id| {
            cx.doc
                .feature(id)
                .is_some_and(|f| f.kind.bladed_wheel().is_some())
        });
        let wheel = wheel.ok_or("err_vo_wheel")?;
        if self.data.of == Some(wheel) {
            self.data.of = None;
            return Ok(());
        }
        let with = Volute {
            of: Some(wheel),
            ..self.data.clone()
        };
        definition(&cx.doc, &with, self.editing)?;
        self.data = with;
        self.follow(cx);
        self.size_outlet();
        Ok(())
    }

    fn slot(&self, key: &'static str, filled: Option<Pick>, active: Active) -> Field {
        Field {
            key,
            value: FieldValue::Slot {
                filled,
                active: self.active == active,
            },
        }
    }

    /// The rows of the inlet: typed, or read from the wheel.
    fn inlet_rows(&self) -> Vec<Field> {
        let rows = INLET.iter().chain([&ANGLE]).map(|r| r.field(&self.data));
        let known = self.data.of.is_some();
        let angle = self.followed.as_ref().is_some_and(|f| f.angle);
        rows.map(|f| match f.value {
            FieldValue::Length(v) if known => reading(f.key, v, Unit::Length),
            FieldValue::Angle(v) if known && angle => reading(f.key, v, Unit::Angle),
            _ => f,
        })
        .collect()
    }

    fn figures(&self) -> Vec<Field> {
        let Some(s) = self.sizes() else {
            return Vec::new();
        };
        vec![
            reading("f_vo_throat", s.throat, Unit::Area),
            reading("f_vo_widening", s.widening, Unit::Of(Quantity::Real)),
            reading("f_vo_cone", s.cone, Unit::Angle),
            reading("f_vo_outside", 2.0 * s.outside, Unit::Length),
        ]
    }

    fn more(&self) -> Vec<Field> {
        let spec = &self.data.spec;
        let mut rows = vec![TONGUE.field(&self.data), BASE.field(&self.data)];
        if spec.growth == Growth::MeanSpeed {
            rows.push(SPEED.field(&self.data));
        }
        if self.data.of.is_none() {
            rows.push(flag(CLOCKWISE, spec.clockwise));
        }
        let [plane, center] = self.boxes;
        rows.extend([
            self.slot(PLANE, plane, Active::Plane),
            self.slot(CENTER, center, Active::Center),
            flag(REVERSED, self.data.reversed),
        ]);
        rows
    }

    fn set_choice(&mut self, key: &str, at: usize) {
        match key {
            SHAPE => self.data.spec.shape = SHAPES[at.min(2)],
            GROWTH => self.data.spec.growth = GROWTHS[at.min(1)],
            RESULT => self.data.result = VoluteResult::ALL[at.min(1)],
            _ => {}
        }
    }

    fn set_box(&mut self, key: &str, empty: bool, active: bool) {
        let which = match key {
            OF => Active::Of,
            PLANE => Active::Plane,
            CENTER => Active::Center,
            _ => return,
        };
        if empty {
            match which {
                Active::Of => self.data.of = None,
                Active::Plane => self.data.plane = None,
                Active::Center => self.data.center = None,
            }
        }
        if active {
            self.active = which;
        }
    }
}

impl Command for VoluteCommand {
    fn id(&self) -> &'static str {
        "volute"
    }

    fn prompt(&self) -> &'static str {
        match self.active {
            Active::Of => "prompt_volute",
            Active::Plane => "prompt_volute_plane",
            Active::Center => "prompt_bladed_wheel_center",
        }
    }

    fn editing(&self) -> Option<FeatureId> {
        self.editing
    }

    fn request(&self) -> Request {
        Request {
            pick: Some(match self.active {
                Active::Of => SelFilter::TreeNode,
                Active::Plane => SelFilter::Plane,
                Active::Center => SelFilter::RefPoint,
            }),
            point: false,
            dialog: true,
        }
    }

    fn fields(&self) -> Vec<Field> {
        let spec = &self.data.spec;
        let shape = SHAPES.iter().position(|s| *s == spec.shape);
        let growth = GROWTHS.iter().position(|g| *g == spec.growth);
        let result = VoluteResult::ALL
            .iter()
            .position(|r| *r == self.data.result);
        let mut rows = vec![self.slot(OF, self.data.of.map(Pick::Feature), Active::Of)];
        rows.extend(self.inlet_rows());
        rows.push(choice(SHAPE, SHAPE_NAMES, shape));
        match spec.shape {
            Shape::Trapezium => rows.push(FLANK.field(&self.data)),
            Shape::OneSided => rows.push(flag(TO_BACK, spec.to_back)),
            Shape::Round => {}
        }
        rows.push(choice(GROWTH, GROWTH_NAMES, growth));
        rows.extend(OUTLET.iter().map(|r| r.field(&self.data)));
        rows.push(Field {
            key: SIZE,
            value: FieldValue::Button { enabled: true },
        });
        rows.extend(self.figures());
        rows.push(choice(RESULT, RESULTS, result));
        if self.data.result == VoluteResult::Housing {
            rows.push(WALL.field(&self.data));
        }
        rows.extend(note_row(NOTE, self.failure()));
        rows.push(more_heading());
        rows.extend(self.more());
        rows
    }

    fn text(&self, key: &str, lang: Lang) -> String {
        note_text(key, NOTE, self.failure(), lang)
    }

    fn sync(&mut self, cx: &mut Cx) {
        self.follow(cx);
        self.update(cx, false);
    }

    fn ok_ready(&self) -> Option<Result<(), &'static str>> {
        let made = self.computed.as_ref()?;
        Some(made.outcome.ready().map(|_| ()))
    }

    fn press(&mut self, _cx: &mut Cx, key: &str) -> Result<Flow, &'static str> {
        if key == SIZE {
            self.size_outlet();
        }
        Ok(Flow::Continue)
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        self.refused = None;
        match value {
            FieldValue::Choice { selected, .. } => self.set_choice(key, selected),
            FieldValue::Bool(on) => match key {
                TO_BACK => self.data.spec.to_back = on,
                CLOCKWISE => self.data.spec.clockwise = on,
                REVERSED => self.data.reversed = on,
                _ => {}
            },
            FieldValue::Slot { filled, active } => self.set_box(key, filled.is_none(), active),
            value => {
                let single = [&ANGLE, &WALL, &TONGUE, &BASE, &FLANK, &SPEED];
                let mut all = INLET.iter().chain(&OUTLET).chain(single);
                if let Some(r) = all.find(|r| r.key == key) {
                    r.take(&mut self.data, value);
                }
            }
        }
    }

    fn pick(&mut self, cx: &mut Cx, item: &SelItem) -> Flow {
        self.refused = self.pick_item(cx, item).err();
        self.follow(cx);
        self.show_selection(cx);
        Flow::Continue
    }

    fn preview(&self, _cx: &Cx) -> Option<Mesh> {
        self.computed.as_ref()?.outcome.made().cloned()
    }

    /// A solid feature: refused while a geometrical set is in work.
    fn needs_body(&self) -> bool {
        true
    }

    fn holds_pick(&self) -> bool {
        self.data.of.is_some() || self.data.plane.is_some() || self.data.center.is_some()
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        self.follow(cx);
        self.update(cx, true);
        match &self.computed {
            Some(c) => c.outcome.ready()?,
            None => return Err("err_vo_failed"),
        };
        let kind = FeatureKind::Volute(Box::new(self.data.clone()));
        feature::commit(cx, self.editing, "Volute", kind);
        Ok(Flow::Finish)
    }
}
