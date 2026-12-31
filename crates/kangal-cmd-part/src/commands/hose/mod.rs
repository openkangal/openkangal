// SPDX-License-Identifier: AGPL-3.0-or-later
//! Hose (docs/design/pipes.md): two couplings picked or typed, the places the
//! second one goes to, and how the hose is bent and twisted in each.

mod tables;

use super::cable_bundle::DOWNS;
use super::feature::{self, Outcome};
use crate::body::Body;
use crate::cable_bundle::Down;
use crate::command::{
    more_heading, Command, Cx, Field, FieldValue, Flow, Overlay, Pick, Request, SelFilter, SelItem,
    Sheet,
};
use crate::doc::{FeatureId, FeatureKind};
use crate::hose::{made, worked, Finding, Hose, Worked};
use crate::i18n::{tr, Lang};
use crate::transformation::{item_of, pick_of, reference_of};
use kangal_kernel::brep::Solid;
use kangal_kernel::geom::Mesh;
use kangal_kernel::tess::preview_mesh;
use std::sync::Arc;

/// The name of the feature in the tree.
const BASE: &str = "Hose";

const ENDS: &str = "f_hose_ends";
const PLACE: &str = "f_hose_place";
const DIRECTION: &str = "f_hose_direction";
const REVERSED: &str = "f_hose_reversed";
const PLACES: &str = "f_hose_places";
const REMOVE: &str = "f_hose_remove_place";
const CHECKS: &str = "f_hose_checks";
const NOTE: &str = "f_hose_state";

/// A place that is bent too much.
const RED: [u8; 3] = [220, 40, 30];
/// The hose in the places that are not made.
const GREY: [u8; 3] = [130, 140, 150];

struct Computed {
    data: Hose,
    input: Option<Arc<Body>>,
    outcome: Outcome<Mesh>,
    solid: Option<Solid>,
    worked: Option<Worked>,
}

/// The Hose dialog; also used to redefine one.
#[derive(Default)]
pub struct HoseCommand {
    editing: Option<FeatureId>,
    data: Hose,
    /// The coupling a pick goes to.
    end: usize,
    /// The next pick gives its direction, not its place.
    directs: bool,
    filled: [Option<Pick>; 2],
    computed: Option<Computed>,
}

impl HoseCommand {
    pub fn new() -> Self {
        HoseCommand::default()
    }

    pub fn edit(_cx: &Cx, id: FeatureId, data: &Hose) -> Self {
        HoseCommand {
            editing: Some(id),
            data: data.clone(),
            ..HoseCommand::default()
        }
    }

    pub fn show_selection(&self, cx: &mut Cx) {
        let held = self.data.ends.iter().flat_map(|e| [&e.place, &e.direction]);
        cx.selection = held.flatten().filter_map(item_of).collect::<Vec<SelItem>>();
    }

    fn outcome(&self) -> &Outcome<Mesh> {
        const NONE: &Outcome<Mesh> = &Outcome::Missing("");
        self.computed.as_ref().map_or(NONE, |c| &c.outcome)
    }

    fn found(&self) -> Option<&Worked> {
        self.computed.as_ref()?.worked.as_ref()
    }

    /// Brings the result up to date when the values or the body changed.
    fn update(&mut self, cx: &Cx) {
        let input = cx.build.input(&cx.doc, self.editing);
        let same = self.computed.as_ref().is_some_and(|c| {
            c.data == self.data
                && match (&c.input, &input) {
                    (Some(a), Some(b)) => Arc::ptr_eq(a, b),
                    (None, None) => true,
                    _ => false,
                }
        });
        if same || kangal_kernel::interrupt::stopped() {
            return;
        }
        let (data, editing) = (&self.data, self.editing);
        let mut solid = None;
        let found = worked(&cx.doc, &cx.build, data, editing, input.as_deref());
        let outcome = if data.ends == Hose::default().ends {
            Outcome::Missing("err_hose_ends")
        } else {
            let tool = found.as_ref().map_err(Clone::clone).and_then(|w| {
                let tool = made(data, w, editing)?;
                let note = feature::body_takes(cx, editing, BASE, true, "", &tool)?;
                Ok((tool, note.or_else(|| w.warning())))
            });
            Outcome::noted(tool).map(|made| {
                let mesh = preview_mesh(&made.solid);
                solid = Some(made.solid);
                mesh
            })
        };
        if kangal_kernel::interrupt::stopped() {
            return;
        }
        self.computed = Some(Computed {
            data: self.data.clone(),
            input,
            outcome,
            solid,
            worked: found.ok(),
        });
    }
}

impl Command for HoseCommand {
    fn ok_ready(&self) -> Option<Result<(), &'static str>> {
        match self.outcome() {
            Outcome::Missing("") => None,
            outcome => Some(outcome.ready().map(|_| ())),
        }
    }

    fn id(&self) -> &'static str {
        "hose"
    }

    fn prompt(&self) -> &'static str {
        match self.directs {
            true => "prompt_hose_direction",
            false => "prompt_hose",
        }
    }

    fn editing(&self) -> Option<FeatureId> {
        self.editing
    }

    fn refined(&self) -> bool {
        let usual = Hose::default();
        let d = &self.data;
        d.straight.is_some()
            || d.change != 0.0
            || d.mass != 0.0
            || d.stiffness != 0.0
            || d.down != usual.down
    }

    fn request(&self) -> Request {
        Request {
            pick: Some(match self.directs {
                true => SelFilter::Direction,
                false => SelFilter::RefPoint,
            }),
            point: false,
            dialog: true,
        }
    }

    fn fields(&self) -> Vec<Field> {
        let d = &self.data;
        let row = |key, value| Field { key, value };
        let slot = |k: usize| FieldValue::Slot {
            filled: self.filled[k],
            active: self.directs == (k == 1),
        };
        let mut rows = vec![
            row(
                ENDS,
                FieldValue::Table {
                    rows: 2,
                    selected: Some(self.end),
                },
            ),
            row(PLACE, slot(0)),
            row(DIRECTION, slot(1)),
        ];
        let end = &d.ends[self.end];
        if end.direction.is_some() || end.along.is_some() {
            rows.push(row(REVERSED, FieldValue::Bool(end.reversed)));
        }
        rows.extend([
            row("f_hose_length", FieldValue::Length(d.length)),
            row("f_hose_outer", FieldValue::Length(d.outer)),
            row("f_hose_inner", FieldValue::Length(d.inner)),
            row("f_hose_least", FieldValue::Length(d.least)),
            row("f_hose_twist", FieldValue::Angle(d.twist)),
            row(
                PLACES,
                FieldValue::Table {
                    rows: d.places.len() + 2,
                    selected: Some(d.shown),
                },
            ),
        ]);
        if d.shown > 0 {
            rows.push(row(REMOVE, FieldValue::Button { enabled: true }));
        }
        if self.found().is_some_and(|w| !w.findings.is_empty()) {
            rows.push(row(CHECKS, FieldValue::Text));
        }
        rows.extend(feature::note_row(NOTE, self.outcome().failure()));
        rows.push(more_heading());
        let selected = Down::ALL.iter().position(|v| *v == d.down);
        rows.extend([
            row("f_hose_straight", FieldValue::Length(d.straight_on())),
            row("f_hose_change", FieldValue::Number(d.change)),
            row("f_hose_mass", FieldValue::Number(d.mass)),
            row("f_hose_stiffness", FieldValue::Number(d.stiffness)),
            row(
                "f_hose_down",
                FieldValue::Choice {
                    options: DOWNS,
                    selected: selected.unwrap_or(0),
                },
            ),
        ]);
        rows
    }

    fn sheet(&self, key: &str) -> Sheet {
        match key {
            ENDS => tables::ends(&self.data, self.found()),
            PLACES => tables::places(&self.data, self.found()),
            _ => Sheet::default(),
        }
    }

    fn takes_number(&self, key: &str, cell: Option<(usize, usize)>) -> bool {
        matches!(key, ENDS | PLACES) && cell.is_some_and(|c| (1..=5).contains(&c.1))
    }

    fn set_cell(
        &mut self,
        _cx: &mut Cx,
        key: &str,
        cell: (usize, usize),
        text: &str,
    ) -> Result<(), &'static str> {
        match key {
            ENDS => tables::set_end(&mut self.data, cell, text),
            PLACES => tables::set_place(&mut self.data, cell, text),
            _ => Ok(()),
        }
    }

    fn set_text(&mut self, _cx: &mut Cx, key: &str, text: &str) -> Result<(), &'static str> {
        if key == PLACES {
            tables::paste_places(&mut self.data, text)?;
            self.data.shown = 0;
        }
        Ok(())
    }

    fn text(&self, key: &str, lang: Lang) -> String {
        match key {
            CHECKS => {
                let all = self.found().into_iter().flat_map(|w| &w.findings);
                let one = |f: &Finding| format!("{}: {}", tr(lang, f.key), f.what);
                all.map(one).collect::<Vec<_>>().join("\n")
            }
            _ => feature::note_text(key, NOTE, self.outcome().failure(), lang),
        }
    }

    fn sync(&mut self, cx: &mut Cx) {
        let end = &self.data.ends[self.end];
        self.filled = [&end.place, &end.direction].map(|r| r.as_ref().map(|r| pick_of(cx, r)));
        self.update(cx);
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        let d = &mut self.data;
        let end = &mut d.ends[self.end];
        match (key, value) {
            (ENDS, FieldValue::Table { selected, .. }) => {
                self.end = selected.unwrap_or(0).min(1);
                self.directs = false;
            }
            // The empty last row is no place yet.
            (PLACES, FieldValue::Table { selected, .. }) => {
                d.shown = selected.filter(|r| *r <= d.places.len()).unwrap_or(0);
            }
            (PLACE, FieldValue::Slot { filled, active }) => {
                if filled.is_none() {
                    end.place = None;
                }
                self.directs &= !active;
            }
            (DIRECTION, FieldValue::Slot { filled, active }) => {
                if filled.is_none() {
                    end.direction = None;
                }
                self.directs = active;
            }
            (REVERSED, FieldValue::Bool(v)) => end.reversed = v,
            ("f_hose_length", FieldValue::Length(v)) => d.length = v,
            ("f_hose_outer", FieldValue::Length(v)) => d.outer = v,
            ("f_hose_inner", FieldValue::Length(v)) => d.inner = v,
            ("f_hose_least", FieldValue::Length(v)) => d.least = v,
            ("f_hose_twist", FieldValue::Angle(v)) => d.twist = v,
            ("f_hose_straight", FieldValue::Length(v)) => d.straight = Some(v),
            ("f_hose_change", FieldValue::Number(v)) => d.change = v,
            ("f_hose_mass", FieldValue::Number(v)) => d.mass = v,
            ("f_hose_stiffness", FieldValue::Number(v)) => d.stiffness = v,
            ("f_hose_down", FieldValue::Choice { selected, .. }) => {
                d.down = Down::ALL.get(selected).copied().unwrap_or_default();
            }
            _ => {}
        }
    }

    /// The place of coupling 1, then that of coupling 2; a box or a row chosen
    /// in between changes the order.
    fn pick(&mut self, cx: &mut Cx, item: &SelItem) -> Flow {
        let Some(r) = reference_of(item) else {
            return Flow::Continue;
        };
        let end = &mut self.data.ends[self.end];
        let held = match self.directs {
            true => &mut end.direction,
            false => &mut end.place,
        };
        *held = if held.as_ref() == Some(&r) {
            None
        } else {
            Some(r)
        };
        let next = !self.directs && self.end == 0 && self.data.ends[1].place.is_none();
        if next && self.data.ends[0].place.is_some() {
            self.end = 1;
        }
        self.show_selection(cx);
        Flow::Continue
    }

    fn press(&mut self, _cx: &mut Cx, key: &str) -> Result<Flow, &'static str> {
        let d = &mut self.data;
        if key == REMOVE && (1..=d.places.len()).contains(&d.shown) {
            d.places.remove(d.shown - 1);
            d.shown = 0;
        }
        Ok(Flow::Continue)
    }

    fn preview(&self, _cx: &Cx) -> Option<Mesh> {
        self.outcome().made().cloned()
    }

    fn preview_solid(&self) -> Option<&Solid> {
        self.computed.as_ref()?.solid.as_ref()
    }

    /// The middle line in every place, in red where it is bent too much.
    fn overlay(&self) -> Overlay {
        let mut out = Overlay::default();
        let Some(w) = self.found() else {
            return out;
        };
        for (k, laid) in w.laid.iter().enumerate() {
            let name = match k {
                0 => "2".to_owned(),
                k => format!("2, place {k}"),
            };
            out.points.push(laid.ends[1]);
            out.labels.push((laid.ends[1], name));
            let radii = laid.line.radii();
            for (piece, r) in laid.line.points.windows(2).zip(radii.windows(2)) {
                let colour = match r[0].min(r[1]) < self.data.least {
                    true => RED,
                    false if k != self.data.shown => GREY,
                    false => continue,
                };
                out.coloured.push(([piece[0], piece[1]], colour));
            }
        }
        if let Some(first) = w.laid.first() {
            out.points.push(first.ends[0]);
            out.labels.push((first.ends[0], "1".to_owned()));
        }
        out
    }

    /// A solid feature: refused while a geometrical set is in work.
    fn needs_body(&self) -> bool {
        true
    }

    fn holds_pick(&self) -> bool {
        self.data.ends.iter().any(|e| e.place.is_some())
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        self.update(cx);
        self.outcome().ready()?;
        let kind = FeatureKind::Hose(Box::new(self.data.clone()));
        feature::commit(cx, self.editing, BASE, kind);
        Ok(Flow::Finish)
    }
}
