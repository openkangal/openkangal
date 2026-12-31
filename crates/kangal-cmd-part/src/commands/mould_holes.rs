// SPDX-License-Identifier: AGPL-3.0-or-later
//! Mould Holes (docs/design/mould-details.md): the dialog with the lines of the
//! water, the points of the ejector pins, or the holes pins are made for. The
//! thinnest walls stand under the values, the places too thin are marked in the
//! view.

use super::bladed_wheel::rows::{choice, flag, row, As, Row};
use super::feature::{self, note_row, note_text, Outcome};
use crate::body::{Body, Failure};
use crate::command::{
    more_heading, Command, Cx, Field, FieldValue, Flow, Overlay, Pick, Request, SelFilter, SelItem,
    Unit,
};
use crate::doc::{FeatureId, FeatureKind};
use crate::i18n::{tr, Lang};
use crate::mould_holes::{made, DrilledFrom, HolesFor, Made, MouldHoles};
use crate::transformation::{item_of, pick_of, reference_of};
use crate::units::{NumberFormat, Quantity};
use kangal_kernel::geom::Mesh;
use kangal_kernel::tess::preview_mesh;
use std::sync::Arc;

const MAKES: &str = "f_mh_makes";
const PLACES: &str = "f_mh_places";
const POINTS: &str = "f_mh_points";
const PULL: &str = "f_mh_pull";
const FLIP: &str = "f_mh_flip";
const FROM: &str = "f_mh_from";
const OF: &str = "f_mh_of";
const FLAT: &str = "f_mh_flat";
const TO_FACE: &str = "f_mh_to_face";
const TO_HOLE: &str = "f_mh_to_hole";
const CIRCUIT: &str = "f_mh_circuit";
const LENGTHS: &str = "f_mh_lengths";
const NOTE: &str = "f_mh_state";

/// In the order of `HolesFor::ALL`.
const KINDS: &[&str] = &["mh_water", "mh_pins", "mh_pin_bodies"];
/// In the order of `DrilledFrom::ALL`.
const FROMS: &[&str] = &["mh_from_start", "mh_from_end", "mh_from_both", "mh_drawn"];

const DIAMETER: Row<MouldHoles> = row("f_mh_diameter", As::Length, |x| &mut x.diameter);
const WALL: Row<MouldHoles> = row("f_mh_wall", As::Length, |x| &mut x.wall);
const APART: Row<MouldHoles> = row("f_mh_apart", As::Length, |x| &mut x.apart);
const FIT: [Row<MouldHoles>; 3] = [
    row("f_mh_play", As::Length, |x| &mut x.play),
    row("f_mh_guided", As::Length, |x| &mut x.guided),
    row("f_mh_relief", As::Length, |x| &mut x.relief),
];
const PIN: [Row<MouldHoles>; 3] = [
    row("f_mh_behind", As::Length, |x| &mut x.behind),
    row("f_mh_foot_diameter", As::Length, |x| &mut x.foot_diameter),
    row("f_mh_foot_height", As::Length, |x| &mut x.foot_height),
];

/// The box the next pick fills.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Active {
    #[default]
    Places,
    Pull,
    Of,
}

/// What a result was worked out from, and what it is.
struct Computed {
    data: MouldHoles,
    from: Vec<Option<Arc<Body>>>,
    outcome: Outcome<(Mesh, Made)>,
}

/// The Mould Holes dialog; also used to change them.
#[derive(Default)]
pub struct MouldHolesCommand {
    editing: Option<FeatureId>,
    data: MouldHoles,
    /// The least walls were typed: they follow the diameter no more.
    own_walls: bool,
    active: Active,
    picks: Vec<Pick>,
    pull: Option<Pick>,
    refused: Option<&'static str>,
    computed: Option<Computed>,
    format: NumberFormat,
}

impl MouldHolesCommand {
    pub fn edit(id: FeatureId, data: &MouldHoles) -> Self {
        let active = match data.makes {
            HolesFor::PinBodies => Active::Of,
            _ => Active::Places,
        };
        MouldHolesCommand {
            editing: Some(id),
            data: data.clone(),
            own_walls: true,
            active,
            ..Self::default()
        }
    }

    pub fn show_selection(&self, cx: &mut Cx) {
        cx.selection = self.items();
    }

    fn items(&self) -> Vec<SelItem> {
        let refs = self.data.places.iter().chain(&self.data.pull);
        let of = self.data.of.map(SelItem::Feature);
        of.into_iter().chain(refs.filter_map(item_of)).collect()
    }

    fn failure(&self) -> Option<Failure> {
        let made = self.computed.as_ref().and_then(|c| c.outcome.failure());
        self.refused.map(Failure::from).or_else(|| made.cloned())
    }

    fn made(&self) -> Option<&Made> {
        self.computed.as_ref()?.outcome.made().map(|m| &m.1)
    }

    /// Does the kind chosen use the picks of the others? They are kept apart.
    fn used(&self) -> MouldHoles {
        let mut x = self.data.clone();
        if x.makes == HolesFor::PinBodies {
            x.places.clear();
            x.pull = None;
        } else {
            x.of = None;
        }
        if x.makes == HolesFor::Water {
            x.pull = None;
        }
        x
    }

    /// Works the holes out again when something about them changed.
    fn update(&mut self, cx: &Cx) {
        let data = self.used();
        let body_of = |f: FeatureId| cx.build.body(cx.build.home(f));
        // Its own body as it was before it, and all it is made from.
        let input = cx.build.input(&cx.doc, self.editing);
        let mut from = vec![input.clone()];
        from.extend(data.references().map(body_of));
        let same = |a: &Option<Arc<Body>>, b: &Option<Arc<Body>>| match (a, b) {
            (Some(a), Some(b)) => Arc::ptr_eq(a, b),
            (None, None) => true,
            _ => false,
        };
        let known = self.computed.as_ref().is_some_and(|c| {
            c.data == data
                && c.from.len() == from.len()
                && c.from.iter().zip(&from).all(|(a, b)| same(a, b))
        });
        if known || kangal_kernel::interrupt::stopped() {
            return;
        }
        let outcome = match data.makes {
            HolesFor::Water if data.places.is_empty() => Outcome::Missing("err_mh_no_line"),
            HolesFor::Pins if data.places.is_empty() => Outcome::Missing("err_mh_no_point"),
            HolesFor::PinBodies if data.of.is_none() => Outcome::Missing("err_mh_no_holes"),
            _ => Outcome::noted(self.work_out(cx, &data, input.as_deref(), &body_of)),
        };
        // Stopped: the last one stays until it is made again.
        if kangal_kernel::interrupt::stopped() {
            return;
        }
        self.computed = Some(Computed {
            data,
            from,
            outcome,
        });
    }

    #[allow(clippy::type_complexity)]
    fn work_out(
        &self,
        cx: &Cx,
        data: &MouldHoles,
        input: Option<&Body>,
        body_of: crate::operations::BodyOf,
    ) -> Result<((Mesh, Made), Option<Failure>), Failure> {
        let made = made(&cx.doc, &cx.build, data, self.editing, input, body_of)?;
        // New pins begin a body of their own.
        let own_body = data.adds() && self.editing.is_none();
        let note = match own_body {
            true => None,
            false => feature::body_takes(
                cx,
                self.editing,
                "MouldHoles",
                data.adds(),
                "err_hole_empty",
                &made.body,
            )?,
        };
        let note = made.note(&cx.doc).or(note);
        Ok(((preview_mesh(&made.body.solid), made), note))
    }

    fn take(&mut self, cx: &Cx, item: &SelItem) -> Result<(), &'static str> {
        let later = |f: FeatureId| {
            self.editing
                .is_some_and(|me| f == me || cx.doc.is_downstream(f, me))
        };
        if self.active == Active::Of {
            let id = match item {
                SelItem::Feature(id) => Some(*id),
                other => reference_of(other).and_then(|r| r.features().last().copied()),
            };
            let id = id.ok_or("err_mh_no_holes")?;
            let kind = cx.doc.feature(id).map(|f| &f.kind);
            if !matches!(kind, Some(FeatureKind::MouldHoles(h)) if h.makes == HolesFor::Pins) {
                return Err("err_mh_no_holes");
            }
            if later(id) {
                return Err("err_ref_later");
            }
            self.data.of = (self.data.of != Some(id)).then_some(id);
            return Ok(());
        }
        let r = crate::cutting::whole(cx, item).ok_or("err_mh_no_line")?;
        if r.features().iter().any(|&f| later(f)) {
            return Err("err_ref_later");
        }
        if self.active == Active::Pull {
            let suits = crate::transformation::item_geometry(cx, item)
                .is_some_and(|g| g.suits(SelFilter::Direction));
            let r = reference_of(item).filter(|_| suits);
            let r = Some(r.ok_or("err_ref_not_direction")?);
            self.data.pull = if self.data.pull == r { None } else { r };
            return Ok(());
        }
        let places = &mut self.data.places;
        match places.iter().position(|p| *p == r) {
            Some(at) => {
                places.remove(at);
            }
            None => places.push(r),
        }
        Ok(())
    }

    fn slot(&self, key: &'static str, filled: Option<Pick>, active: Active) -> Field {
        let active = self.active == active;
        Field {
            key,
            value: FieldValue::Slot { filled, active },
        }
    }

    fn places_slot(&self, key: &'static str) -> Field {
        let filled = match self.picks.as_slice() {
            [] => None,
            [one] => Some(*one),
            many => Some(Pick::Several(many.len())),
        };
        self.slot(key, filled, Active::Places)
    }

    /// The readings under the values.
    fn found(&self) -> Vec<Field> {
        let Some(m) = self.made() else {
            return Vec::new();
        };
        let length = |key, v: Option<f64>| {
            v.map(|value| Field {
                key,
                value: FieldValue::Reading {
                    value,
                    unit: Unit::Length,
                    approx: false,
                },
            })
        };
        let text = |key| Field {
            key,
            value: FieldValue::Text,
        };
        match self.data.makes {
            HolesFor::PinBodies => vec![text(LENGTHS)],
            makes => {
                let rows = [
                    length(TO_FACE, m.room.to_face),
                    length(TO_HOLE, m.room.to_hole),
                ];
                let mut rows: Vec<Field> = rows.into_iter().flatten().collect();
                if makes == HolesFor::Water {
                    rows.push(text(CIRCUIT));
                }
                rows
            }
        }
    }

    fn circuit(&self, lang: Lang) -> String {
        let Some(n) = self.made().map(|m| m.room.network) else {
            return String::new();
        };
        let mut text = tr(lang, "mh_circuit").replacen("{}", &n.groups.to_string(), 1);
        if n.rounds > 0 {
            text += &tr(lang, "mh_rounds").replacen("{}", &n.rounds.to_string(), 1);
        }
        text
    }

    fn lengths(&self) -> String {
        let all = self.made().map_or(&[][..], |m| &m.lengths);
        let one = |v: &f64| self.format.number(Quantity::Length, *v);
        all.iter().map(one).collect::<Vec<_>>().join("; ")
    }

    fn set_box(&mut self, key: &str, empty: bool, active: bool) {
        let which = match key {
            PLACES | POINTS => Active::Places,
            PULL => Active::Pull,
            OF => Active::Of,
            _ => return,
        };
        if empty {
            match which {
                Active::Places => self.data.places.clear(),
                Active::Pull => self.data.pull = None,
                Active::Of => self.data.of = None,
            }
        }
        if active {
            self.active = which;
        }
    }
}

impl Command for MouldHolesCommand {
    fn id(&self) -> &'static str {
        "mould_holes"
    }

    fn prompt(&self) -> &'static str {
        match (self.active, self.data.makes) {
            (Active::Pull, _) => "prompt_mh_pull",
            (Active::Of, _) => "prompt_mh_of",
            (_, HolesFor::Water) => "prompt_mould_holes",
            _ => "prompt_mh_points",
        }
    }

    fn editing(&self) -> Option<FeatureId> {
        self.editing
    }

    fn request(&self) -> Request {
        Request {
            pick: Some(match self.active {
                Active::Places => SelFilter::Wireframe,
                Active::Pull => SelFilter::Direction,
                Active::Of => SelFilter::TreeNode,
            }),
            point: false,
            dialog: true,
        }
    }

    fn held(&self) -> Vec<SelItem> {
        self.items()
    }

    fn reads_selection(&self) -> bool {
        true
    }

    fn begin(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        if self.editing.is_none() {
            // What is already selected: holes for pins, or the lines.
            let picked: Vec<SelItem> = cx.selection.clone();
            for item in &picked {
                self.active = Active::Of;
                if picked.len() == 1 && self.take(cx, item).is_ok() {
                    self.data.makes = HolesFor::PinBodies;
                    break;
                }
                self.active = Active::Places;
                // What cannot be a line is left out without a word.
                let _ = self.take(cx, item);
            }
        }
        self.sync(cx);
        Ok(Flow::Continue)
    }

    fn sync(&mut self, cx: &mut Cx) {
        self.format = cx.options.reading_format();
        let places = self.data.places.iter();
        self.picks = places.map(|r| pick_of(cx, r)).collect();
        self.pull = self.data.pull.as_ref().map(|r| pick_of(cx, r));
        self.update(cx);
    }

    fn fields(&self) -> Vec<Field> {
        let x = &self.data;
        let mut rows = vec![choice(MAKES, KINDS, Some(x.makes as usize))];
        match x.makes {
            HolesFor::Water => {
                rows.push(self.places_slot(PLACES));
                rows.push(DIAMETER.field(x));
                rows.push(choice(FROM, FROMS, Some(x.from as usize)));
                rows.push(WALL.field(x));
                rows.push(APART.field(x));
            }
            HolesFor::Pins => {
                rows.push(self.places_slot(POINTS));
                rows.push(self.slot(PULL, self.pull, Active::Pull));
                rows.push(flag(FLIP, x.reversed));
                rows.push(DIAMETER.field(x));
                rows.push(APART.field(x));
            }
            HolesFor::PinBodies => {
                rows.push(self.slot(OF, x.of.map(Pick::Feature), Active::Of));
                rows.extend(PIN.iter().map(|r| r.field(x)));
                if x.foot_height > 0.0 {
                    rows.push(flag(FLAT, x.flat));
                }
            }
        }
        rows.extend(self.found());
        rows.extend(note_row(NOTE, self.failure().as_ref()));
        if x.makes == HolesFor::Pins {
            rows.push(more_heading());
            rows.extend(FIT.iter().map(|r| r.field(x)));
        }
        rows
    }

    fn text(&self, key: &str, lang: Lang) -> String {
        match key {
            CIRCUIT => self.circuit(lang),
            LENGTHS => self.lengths(),
            _ => note_text(key, NOTE, self.failure().as_ref(), lang),
        }
    }

    fn row_help(&self, key: &str, lang: Lang) -> String {
        let help = match key {
            FROM => "f_mh_from_help",
            "f_mh_wall" => "f_mh_wall_help",
            "f_mh_apart" => "f_mh_apart_help",
            "f_mh_guided" => "f_mh_guided_help",
            FLAT => "f_mh_flat_help",
            CIRCUIT => "f_mh_circuit_help",
            _ => return String::new(),
        };
        tr(lang, help).to_owned()
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        self.refused = None;
        match (key, value) {
            (MAKES, FieldValue::Choice { selected, .. }) => {
                self.data.makes = HolesFor::ALL.get(selected).copied().unwrap_or_default();
                self.active = match self.data.makes {
                    HolesFor::PinBodies => Active::Of,
                    _ => Active::Places,
                };
            }
            (FROM, FieldValue::Choice { selected, .. }) => {
                self.data.from = DrilledFrom::ALL.get(selected).copied().unwrap_or_default();
            }
            (FLIP, FieldValue::Bool(on)) => self.data.reversed = on,
            (FLAT, FieldValue::Bool(on)) => self.data.flat = on,
            (key, FieldValue::Slot { filled, active }) => {
                self.set_box(key, filled.is_none(), active);
            }
            (key, value) => {
                if key == WALL.key || key == APART.key {
                    self.own_walls = true;
                }
                let mut all = FIT.iter().chain(&PIN).chain([&DIAMETER, &WALL, &APART]);
                let taken = all
                    .find(|r| r.key == key)
                    .is_some_and(|r| r.take(&mut self.data, value));
                if taken && key == DIAMETER.key && !self.own_walls {
                    self.data.usual_walls();
                }
            }
        }
    }

    fn pick(&mut self, cx: &mut Cx, item: &SelItem) -> Flow {
        self.refused = self.take(cx, item).err();
        self.show_selection(cx);
        Flow::Continue
    }

    fn preview(&self, _cx: &Cx) -> Option<Mesh> {
        Some(self.computed.as_ref()?.outcome.made()?.0.clone())
    }

    fn overlay(&self) -> Overlay {
        let mut out = Overlay::default();
        for c in self.made().map_or(&[][..], |m| &m.room.close) {
            let wall = self.format.number(Quantity::Length, c.wall);
            out.points.push(c.at);
            out.labels.push((c.at, wall));
        }
        out
    }

    /// A solid feature: refused while a geometrical set is in work.
    fn needs_body(&self) -> bool {
        true
    }

    fn holds_pick(&self) -> bool {
        !self.items().is_empty()
    }

    fn ok_ready(&self) -> Option<Result<(), &'static str>> {
        Some(self.computed.as_ref()?.outcome.ready().map(|_| ()))
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        self.update(cx);
        match &self.computed {
            Some(c) => c.outcome.ready()?,
            None => return Err("err_mh_no_line"),
        };
        let data = self.used();
        let own_body = data.adds() && self.editing.is_none();
        let kind = FeatureKind::MouldHoles(Box::new(data));
        if own_body {
            cx.doc.checkpoint();
            let id = cx.doc.add_body_of(Some("Pins"), "MouldHoles", kind);
            cx.select_only(id);
            cx.committed = Some(id);
        } else {
            feature::commit(cx, self.editing, "MouldHoles", kind);
        }
        Ok(Flow::Finish)
    }
}
