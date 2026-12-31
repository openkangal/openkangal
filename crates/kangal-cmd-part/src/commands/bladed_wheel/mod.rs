// SPDX-License-Identifier: AGPL-3.0-or-later
//! Bladed Wheel (Part Design): the Bladed Wheel Definition dialog
//! (docs/design/bladed-wheel.md). A kind brings a sound wheel to start from;
//! Size fills the dimensions for the duty in the first rows; every dimension
//! can be typed. While they change the wheel is shown at once without its
//! fillets; OK builds it and says in words what does not fit.
//!
//! The rows are in [`rows`], the words of the sizing in [`report`].

mod checks;
pub(super) mod report;
pub(super) mod rows;
mod running;
mod section;
mod shaping;

use super::feature::{self, Outcome};
use crate::bladed_wheel::turbo::duty::{behind, size, Duty, Sized};
use crate::bladed_wheel::turbo::straighten::straighten;
use crate::bladed_wheel::turbo::{WheelKind, WheelSpec};
use crate::bladed_wheel::{draft, tool, BladedWheel, WheelResult};
use crate::body::{Body, Failure};
use crate::command::{
    Chart, Command, Cx, Field, FieldValue, Flow, Request, SelFilter, SelItem, Sheet,
};
use crate::doc::{FeatureId, FeatureKind};
use crate::i18n::Lang;
use crate::transformation::{item_of, reference_of};
use kangal_kernel::geom::Mesh;
use kangal_kernel::tess::preview_mesh;
use std::sync::Arc;

/// The box the next pick fills.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Active {
    Plane,
    Center,
    Of,
    Drives,
    After,
}

/// The inputs a result was computed from.
struct Computed {
    data: BladedWheel,
    input: Option<Arc<Body>>,
    outcome: Outcome<Mesh>,
    /// Made from the solid itself, not a draft of it.
    exact: bool,
}

/// The Bladed Wheel Definition dialog; also used to redefine one.
pub struct BladedWheelCommand {
    editing: Option<FeatureId>,
    data: BladedWheel,
    duty: Duty,
    active: Active,
    /// The compressor the turbine's duty was taken from.
    drives: Option<FeatureId>,
    /// Its dimensions, for the diffuser behind it.
    compressor: Option<WheelSpec>,
    /// The wheel whose swirl guide vanes take out.
    before: Option<WheelSpec>,
    /// What the boxes show, as of the last update.
    boxes: rows::Boxes,
    /// The last sizing, or why there is none.
    sized: Option<Result<Sized, &'static str>>,
    /// Which curve of the blade is shown and shaped.
    shape: shaping::Shown,
    checks: checks::Checks,
    /// The last pick was no wheel, plane or point.
    refused: Option<Failure>,
    computed: Option<Computed>,
}

impl Default for BladedWheelCommand {
    fn default() -> Self {
        BladedWheelCommand::of(None, BladedWheel::new(WheelKind::RadialCompressor))
    }
}

impl BladedWheelCommand {
    fn of(editing: Option<FeatureId>, data: BladedWheel) -> Self {
        BladedWheelCommand {
            editing,
            shape: shaping::Shown::of(&data.spec.hand),
            checks: checks::Checks::default(),
            duty: data.duty.unwrap_or_else(|| Duty::preset(data.spec.kind)),
            data,
            active: Active::Plane,
            drives: None,
            compressor: None,
            before: None,
            boxes: rows::Boxes::default(),
            sized: None,
            refused: None,
            computed: None,
        }
    }

    pub fn edit(id: FeatureId, data: &BladedWheel) -> Self {
        BladedWheelCommand::of(Some(id), data.clone())
    }

    /// Selects what the boxes hold in the view (highlighted while the
    /// dialog is open).
    pub fn show_selection(&self, cx: &mut Cx) {
        let picked = [&self.data.plane, &self.data.center];
        cx.selection = picked.into_iter().flatten().filter_map(item_of).collect();
        cx.selection.extend(self.data.of.map(SelItem::Feature));
    }

    /// Another kind: its preset, the place in the part kept.
    fn choose(&mut self, kind: WheelKind) {
        if kind == self.data.spec.kind {
            return;
        }
        let fresh = BladedWheel::new(kind);
        self.data.spec = fresh.spec;
        self.data.duty = None;
        self.duty = Duty::preset(kind);
        self.drives = None;
        self.compressor = None;
        self.before = None;
        self.data.running = None;
        self.sized = None;
    }

    /// Fills the dimensions for the duty.
    fn size(&mut self) {
        let now = &self.data.spec;
        let sized = match (&self.compressor, &self.before) {
            (Some(wheel), _) => behind(&self.duty, wheel, now),
            (_, Some(wheel)) => straighten(&self.duty, wheel, now),
            _ => size(&self.duty, now),
        };
        let sized = sized.map_err(report::sizing_error);
        if let Ok(s) = &sized {
            self.data.spec = s.spec.clone();
            // That of another wheel says nothing of the vanes behind it.
            self.data.duty = self.before.is_none().then_some(self.duty);
        }
        self.sized = Some(sized);
    }

    fn failure(&self) -> Option<&Failure> {
        let made = self.computed.as_ref().and_then(|c| c.outcome.failure());
        self.refused.as_ref().or(made)
    }

    /// Brings the result up to date, the solid itself when `exact`; it is
    /// made again only when the data or the body before the feature changed.
    fn update(&mut self, cx: &Cx, exact: bool) {
        // The passage and the housing have no draft.
        let exact = exact || self.data.result != WheelResult::Wheel;
        let input = cx.build.input(&cx.doc, self.editing);
        let same = self.computed.as_ref().is_some_and(|c| {
            let body = match (&c.input, &input) {
                (Some(a), Some(b)) => Arc::ptr_eq(a, b),
                (None, None) => true,
                _ => false,
            };
            body && c.data == self.data && (c.exact || !exact)
        });
        if same || kangal_kernel::interrupt::stopped() {
            return;
        }
        let (doc, build, body) = (&cx.doc, &cx.build, input.as_deref());
        let made = if exact {
            tool(doc, build, &self.data, self.editing, body).and_then(|t| {
                let note = feature::body_takes(cx, self.editing, "Bladed Wheel", true, "", &t)?;
                Ok((preview_mesh(&t.solid), note))
            })
        } else {
            draft(doc, build, &self.data, self.editing, body).map(|mesh| (mesh, None))
        };
        if kangal_kernel::interrupt::stopped() {
            return;
        }
        self.computed = Some(Computed {
            data: self.data.clone(),
            input,
            outcome: Outcome::noted(made),
            exact,
        });
    }

    /// The wheel picked; a face of it stands for it.
    fn other_wheel<'a>(
        &self,
        cx: &'a Cx,
        item: &SelItem,
    ) -> Result<(FeatureId, &'a BladedWheel), Failure> {
        let id = match item {
            SelItem::Feature(id) => Some(*id),
            other => reference_of(other).and_then(|r| r.features().first().copied()),
        };
        id.filter(|&id| Some(id) != self.editing)
            .and_then(|id| match &cx.doc.feature(id)?.kind {
                FeatureKind::BladedWheel(w) => Some((id, &**w)),
                _ => None,
            })
            .ok_or_else(|| "err_bw_of".into())
    }

    /// Takes the duty of the turbine from the compressor picked.
    fn drive(&mut self, cx: &Cx, item: &SelItem) -> Result<(), Failure> {
        let (id, wheel) = self.other_wheel(cx, item)?;
        let duty = match &wheel.duty {
            Some(d) if wheel.spec.kind == WheelKind::RadialCompressor => d,
            _ => return Err("err_bw_drives".into()),
        };
        if self.data.spec.kind == WheelKind::Diffuser {
            self.duty = *duty;
            self.compressor = Some(wheel.spec.clone());
            self.drives = Some(id);
            self.size();
            return Ok(());
        }
        let made = self.duty.driving(duty, &wheel.spec);
        self.duty = made.map_err(|e| Failure::from(report::sizing_error(e)))?;
        self.drives = Some(id);
        Ok(())
    }

    /// Sizes the vanes for the swirl behind the wheel picked.
    fn stand_behind(&mut self, cx: &Cx, item: &SelItem) -> Result<(), Failure> {
        let (id, wheel) = self.other_wheel(cx, item)?;
        let sound = matches!(
            wheel.spec.kind,
            WheelKind::AxialFan
                | WheelKind::Pump
                | WheelKind::RadialCompressor
                | WheelKind::Diffuser
        );
        let duty = wheel.duty.filter(|_| sound).ok_or("err_bw_after")?;
        self.duty = duty;
        self.before = Some(wheel.spec.clone());
        self.drives = Some(id);
        self.size();
        Ok(())
    }

    fn pick_item(&mut self, cx: &Cx, item: &SelItem) -> Result<(), Failure> {
        if self.active == Active::Drives {
            return self.drive(cx, item);
        }
        if self.active == Active::After {
            return self.stand_behind(cx, item);
        }
        if self.active == Active::Of {
            let (wheel, _) = self.other_wheel(cx, item)?;
            self.data.of = (self.data.of != Some(wheel)).then_some(wheel);
            if self.data.of.is_some() && self.data.result == WheelResult::Wheel {
                self.data.result = WheelResult::Passage;
            }
            return Ok(());
        }
        let picked = reference_of(item);
        let slot = match self.active {
            Active::Plane => &mut self.data.plane,
            _ => &mut self.data.center,
        };
        *slot = if *slot == picked { None } else { picked };
        Ok(())
    }
}

impl Command for BladedWheelCommand {
    fn id(&self) -> &'static str {
        "bladed_wheel"
    }

    fn prompt(&self) -> &'static str {
        match self.active {
            Active::Plane => "prompt_bladed_wheel",
            Active::Center => "prompt_bladed_wheel_center",
            Active::Of => "prompt_bladed_wheel_of",
            Active::Drives if self.data.spec.kind == WheelKind::Diffuser => {
                "prompt_bladed_wheel_behind"
            }
            Active::Drives => "prompt_bladed_wheel_drives",
            Active::After => "prompt_bladed_wheel_after",
        }
    }

    fn editing(&self) -> Option<FeatureId> {
        self.editing
    }

    fn request(&self) -> Request {
        Request {
            pick: Some(match self.active {
                Active::Plane => SelFilter::Plane,
                Active::Center => SelFilter::RefPoint,
                Active::Of | Active::Drives | Active::After => SelFilter::TreeNode,
            }),
            point: false,
            dialog: true,
        }
    }

    fn fields(&self) -> Vec<Field> {
        self.rows()
    }

    fn text(&self, key: &str, lang: Lang) -> String {
        match key {
            rows::WARNINGS => match &self.sized {
                Some(Ok(s)) => report::warnings(s, lang),
                Some(Err(key)) => crate::i18n::tr(lang, key).to_string(),
                None => String::new(),
            },
            checks::NOTE => {
                let why = self.check_note();
                why.map_or_else(String::new, |k| crate::i18n::tr(lang, k).to_string())
            }
            _ => feature::note_text(key, rows::NOTE, self.failure(), lang),
        }
    }

    fn sync(&mut self, cx: &mut Cx) {
        self.boxes = rows::Boxes::of(cx, &self.data);
        self.check();
        self.update(cx, false);
    }

    fn ok_ready(&self) -> Option<Result<(), &'static str>> {
        let made = self.computed.as_ref()?;
        Some(made.outcome.ready().map(|_| ()))
    }

    fn press(&mut self, _cx: &mut Cx, key: &str) -> Result<Flow, &'static str> {
        if key == rows::SIZE {
            self.size();
            self.refused = self.follow_running().err().map(Failure::from);
        }
        if let Some(done) = self.press_shape(key) {
            done?;
        }
        Ok(Flow::Continue)
    }

    fn sheet(&self, key: &str) -> Sheet {
        match key {
            shaping::POINTS => self.shape_sheet(),
            _ => Sheet::default(),
        }
    }

    fn takes_number(&self, key: &str, cell: Option<(usize, usize)>) -> bool {
        key == shaping::POINTS && cell.is_some()
    }

    fn set_cell(
        &mut self,
        _cx: &mut Cx,
        _key: &str,
        at: (usize, usize),
        text: &str,
    ) -> Result<(), &'static str> {
        self.set_shape_cell(at, text)
    }

    fn select_row(&mut self, _cx: &mut Cx, key: &str, row: Option<usize>) {
        if key == shaping::POINTS {
            self.choose_point(row);
        }
    }

    fn chart(&self, key: &str) -> Chart {
        match key {
            shaping::CHART => self.shape_chart(),
            checks::CHART => self.check_chart(),
            _ => Chart::default(),
        }
    }

    fn chart_handles(&self, key: &str) -> Vec<[f64; 2]> {
        match key {
            shaping::CHART => self.shape_handles(),
            _ => Vec::new(),
        }
    }

    fn move_handle(&mut self, _key: &str, at: usize, to: [f64; 2]) -> Result<(), &'static str> {
        self.move_shape_handle(at, to)
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        self.refused = None;
        self.set_row(key, value);
        self.refused = self.follow_running().err().map(Failure::from);
    }

    fn pick(&mut self, cx: &mut Cx, item: &SelItem) -> Flow {
        self.refused = self.pick_item(cx, item).err();
        // At once: whoever reads the dialog after a click sees what it did.
        self.boxes = rows::Boxes::of(cx, &self.data);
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
        self.data.plane.is_some() || self.data.center.is_some() || self.data.of.is_some()
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        self.follow_running()?;
        self.update(cx, true);
        match &self.computed {
            Some(c) => c.outcome.ready()?,
            None => return Err("err_bw_failed"),
        };
        feature::commit(
            cx,
            self.editing,
            "Bladed Wheel",
            FeatureKind::BladedWheel(Box::new(self.data.clone())),
        );
        Ok(Flow::Finish)
    }
}
