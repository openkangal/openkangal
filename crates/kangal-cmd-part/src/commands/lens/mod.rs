// SPDX-License-Identifier: AGPL-3.0-or-later
//! Lens Row (Part Design): the Lens Row Definition dialog
//! (docs/design/optics.md, "Lens Row"). A form brings a sound lens to start
//! from, the table takes every surface, the focal length scales the whole;
//! Improve looks for smaller spots. OK makes each piece of glass in a body of
//! its own with its material.
//!
//! The table is in [`table`], the search in [`better`].

mod better;
/// Public for the tests that need the texts (`kangal-commands`, `core_tests`).
#[doc(hidden)]
pub mod table;

use super::feature::{self, Outcome};
use super::stages::{add, body_for};
use crate::body::Failure;
use crate::command::{
    more_heading, Command, Cx, Field, FieldValue, Flow, Pick, Request, SelFilter, SelItem, Sheet,
    Unit,
};
use crate::doc::{FeatureId, FeatureKind};
use crate::i18n::{tr, Lang};
use crate::lens::optics::lens::rows::LensRow;
use crate::lens::{self, body, give_material, Lens};
use crate::transformation::{item_of, pick_of, reference_of};
use crate::units::{NumberFormat, Quantity};
use better::{Facts, Light};
use kangal_kernel::geom::Mesh;
use kangal_kernel::tess::preview_mesh;

const BASE: &str = "Lens";
const FORM: &str = "f_lens_form";
const FOCAL: &str = "f_lens_focal";
const F_NUMBER: &str = "f_lens_f_number";
const BACK: &str = "f_lens_back";
const ROWS: &str = "f_lens_rows";
const ADD: &str = "f_lens_add";
const REMOVE: &str = "f_lens_remove";
const STOP: &str = "f_lens_stop";
const MARGIN: &str = "f_lens_margin";
const WIDTH: &str = "f_lens_width";
const ANGLE: &str = "f_lens_angle";
const ONE: &str = "f_lens_one";
const CONICS: &str = "f_lens_conics";
const GLASSES: &str = "f_lens_glasses";
const WIDE: &str = "f_lens_wide";
const IMPROVE: &str = "f_lens_improve";
const FIT: &str = "f_lens_fit";
const SAID: &str = "f_lens_said";
const PLANE: &str = "f_lens_plane";
const CENTER: &str = "f_lens_center";
const REVERSED: &str = "f_lens_reversed";
const NOTE: &str = "f_lens_state";

const FORMS: &[&str] = &["lens_own", "lens_single", "lens_pair", "lens_three"];

/// The lens a form stands for; the first is what is typed.
fn of_form(k: usize) -> Option<LensRow> {
    match k {
        1 => Some(LensRow::single()),
        2 => Some(LensRow::cemented_pair()),
        3 => Some(LensRow::three_lenses()),
        _ => None,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Active {
    Plane,
    Center,
}

struct Computed {
    data: Lens,
    outcome: Outcome<Mesh>,
}

/// The Lens Row Definition dialog; also used to redefine one.
pub struct LensCommand {
    editing: Option<FeatureId>,
    data: Lens,
    /// The glasses of the pieces as they were when the dialog opened.
    glasses: Vec<String>,
    /// The surface chosen in the table.
    chosen: usize,
    light: Light,
    facts: Option<Facts>,
    /// Spots before and after the last search, mm.
    better: Option<[f64; 2]>,
    active: Active,
    /// What the boxes show: plane and centre.
    boxes: [Option<Pick>; 2],
    refused: Option<Failure>,
    computed: Option<Computed>,
    format: NumberFormat,
    lang: Lang,
}

impl Default for LensCommand {
    fn default() -> Self {
        LensCommand::of(None, Lens::new(LensRow::single()))
    }
}

fn glasses(data: &Lens) -> Vec<String> {
    let pieces = data.row.elements();
    pieces.into_iter().map(|e| e.glass).collect()
}

impl LensCommand {
    fn of(editing: Option<FeatureId>, data: Lens) -> Self {
        LensCommand {
            editing,
            glasses: glasses(&data),
            facts: better::facts(&data.row),
            data,
            chosen: 0,
            light: Light::default(),
            better: None,
            active: Active::Plane,
            boxes: [None, None],
            refused: None,
            computed: None,
            format: table::format(NumberFormat::default()),
            lang: Lang::En,
        }
    }

    /// Opens the lens `id` is a piece of.
    pub fn edit(cx: &Cx, id: FeatureId, data: &Lens) -> Self {
        let first = data.of.and_then(|of| match &cx.doc.feature(of)?.kind {
            FeatureKind::Lens(first) => Some((of, &**first)),
            _ => None,
        });
        let (id, own) = first.unwrap_or((id, data));
        LensCommand::of(Some(id), own.clone())
    }

    /// Selects what the boxes hold in the view.
    pub fn show_selection(&self, cx: &mut Cx) {
        let picked = [&self.data.plane, &self.data.center];
        cx.selection = picked.into_iter().flatten().filter_map(item_of).collect();
    }

    fn failure(&self) -> Option<&Failure> {
        let made = self.computed.as_ref().and_then(|c| c.outcome.failure());
        self.refused.as_ref().or(made)
    }

    /// The row changed.
    fn changed(&mut self) {
        self.facts = better::facts(&self.data.row);
        self.better = None;
        self.chosen = self.chosen.min(self.data.row.rows.len().saturating_sub(1));
    }

    fn update(&mut self, cx: &Cx) {
        let same = |c: &Computed| c.data == self.data;
        if self.computed.as_ref().is_some_and(same) || kangal_kernel::interrupt::stopped() {
            return;
        }
        let made = self.data.pieces().map_err(Failure::from).and_then(|all| {
            let mut mesh = Mesh::default();
            for piece in &all {
                let own = body(&cx.doc, &cx.build, &self.data, self.editing, None, piece)?;
                add(&mut mesh, &preview_mesh(&own.solid), 0.0, false);
            }
            Ok(mesh)
        });
        self.computed = Some(Computed {
            data: self.data.clone(),
            outcome: Outcome::of(made),
        });
    }

    /// The whole lens larger or smaller, to this focal length.
    fn set_focal(&mut self, wanted: f64) -> Result<(), &'static str> {
        let now = self.facts.ok_or("err_lens_no_focus")?.focal;
        let by = wanted / now;
        if !by.is_finite() || !(1e-4..=1e4).contains(&by) {
            return Err("err_lens_focal");
        }
        self.data.row = self.data.row.scaled(by);
        self.light.width *= by;
        self.changed();
        Ok(())
    }

    fn slot(&self, key: &'static str, at: usize, active: Active) -> Field {
        row(
            key,
            FieldValue::Slot {
                filled: self.boxes[at],
                active: self.active == active,
            },
        )
    }

    /// Writes the features: the first piece, and a body for each piece that
    /// has none yet.
    fn write(&self, cx: &mut Cx) -> FeatureId {
        let pieces = glasses(&self.data);
        let kind = FeatureKind::Lens(Box::new(self.data.clone()));
        let first = match self.editing {
            Some(id) => {
                if let Some(f) = cx.doc.feature_mut(id) {
                    f.kind = kind;
                }
                id
            }
            None => {
                let body = body_for(&mut cx.doc, BASE);
                cx.doc.add_to(Some(body), BASE, kind)
            }
        };
        let mut all = vec![(first, 0)];
        all.extend(lens::others(&cx.doc, first));
        for k in 1..pieces.len() as u32 {
            if all.iter().all(|(_, own)| *own != k) {
                let body = cx.doc.add_body();
                let kind = FeatureKind::Lens(Box::new(Lens::piece_of(first, k)));
                all.push((cx.doc.add_to(Some(body), BASE, kind), k));
            }
        }
        for (id, k) in all {
            // A piece that is no longer there says so in the tree.
            if let Some(glass) = pieces.get(k as usize) {
                let before = self.glasses.get(k as usize).map(String::as_str);
                give_material(&mut cx.doc, id, before, glass);
            }
        }
        first
    }
}

fn row(key: &'static str, value: FieldValue) -> Field {
    Field { key, value }
}

fn reading(key: &'static str, value: f64, unit: Unit) -> Field {
    let value = FieldValue::Reading {
        value,
        unit,
        approx: false,
    };
    row(key, value)
}

impl Command for LensCommand {
    fn id(&self) -> &'static str {
        "lens"
    }

    fn prompt(&self) -> &'static str {
        match self.active {
            Active::Plane => "prompt_lens",
            Active::Center => "prompt_lens_center",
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
            }),
            point: false,
            dialog: true,
        }
    }

    fn fields(&self) -> Vec<Field> {
        let own = &self.data.row;
        let form = (1..FORMS.len()).find(|k| of_form(*k).as_ref() == Some(own));
        let button = |key| row(key, FieldValue::Button { enabled: true });
        let mut out = vec![row(
            FORM,
            FieldValue::Choice {
                options: FORMS,
                selected: form.unwrap_or(0),
            },
        )];
        if let Some(f) = &self.facts {
            out.push(row(FOCAL, FieldValue::Length(f.focal)));
            out.push(reading(F_NUMBER, f.f_number, Unit::Of(Quantity::Real)));
            out.push(reading(BACK, f.back_focus, Unit::Length));
        }
        out.extend([
            row(
                ROWS,
                FieldValue::Table {
                    rows: own.rows.len(),
                    selected: Some(self.chosen),
                },
            ),
            button(ADD),
            row(
                REMOVE,
                FieldValue::Button {
                    enabled: own.rows.len() > 2,
                },
            ),
            row(
                STOP,
                FieldValue::Integer {
                    value: own.stop as i64 + 1,
                    min: 1,
                    max: own.rows.len() as i64,
                },
            ),
            row(MARGIN, FieldValue::Length(self.data.margin)),
        ]);
        out.extend(feature::note_row(NOTE, self.failure()));
        out.extend([
            self.slot(PLANE, 0, Active::Plane),
            self.slot(CENTER, 1, Active::Center),
            row(REVERSED, FieldValue::Bool(self.data.reversed)),
            more_heading(),
            row(WIDTH, FieldValue::Length(self.light.width)),
            row(ANGLE, FieldValue::Angle(self.light.angle)),
            row(ONE, FieldValue::Bool(self.light.one)),
            row(CONICS, FieldValue::Bool(self.light.conics)),
            row(GLASSES, FieldValue::Bool(self.light.glasses)),
            row(WIDE, FieldValue::Bool(self.light.wide)),
            button(IMPROVE),
            button(FIT),
        ]);
        if self.better.is_some() {
            out.push(row(SAID, FieldValue::Text));
        }
        out
    }

    fn sheet(&self, _key: &str) -> Sheet {
        table::sheet(&self.data.row, &self.format, self.lang)
    }

    fn takes_number(&self, _key: &str, cell: Option<(usize, usize)>) -> bool {
        cell.is_some_and(|c| matches!(c.1, 1 | 2 | 4..=7))
    }

    fn set_cell(
        &mut self,
        cx: &mut Cx,
        _key: &str,
        cell: (usize, usize),
        text: &str,
    ) -> Result<(), &'static str> {
        self.refused = None;
        self.chosen = cell.0;
        table::set(&mut self.data.row, cell, text, &self.format, self.lang)?;
        self.changed();
        self.sync(cx);
        Ok(())
    }

    fn select_row(&mut self, _cx: &mut Cx, key: &str, at: Option<usize>) {
        if key == ROWS {
            self.chosen = at.unwrap_or(self.chosen);
        }
    }

    fn text(&self, key: &str, lang: Lang) -> String {
        if key != SAID {
            return feature::note_text(key, NOTE, self.failure(), lang);
        }
        let Some([before, after]) = self.better else {
            return String::new();
        };
        let shown = |v| self.format.result(Quantity::Length, v);
        tr(lang, "lens_said")
            .replace("{after}", &shown(after))
            .replace("{before}", &shown(before))
    }

    fn sync(&mut self, cx: &mut Cx) {
        self.lang = cx.options.language;
        self.format = table::format(cx.options.number_format());
        let picked = [&self.data.plane, &self.data.center];
        self.boxes = picked.map(|r| r.as_ref().map(|r| pick_of(cx, r)));
        self.update(cx);
    }

    fn ok_ready(&self) -> Option<Result<(), &'static str>> {
        let made = self.computed.as_ref()?;
        Some(made.outcome.ready().map(|_| ()))
    }

    fn press(&mut self, _cx: &mut Cx, key: &str) -> Result<Flow, &'static str> {
        self.refused = None;
        match key {
            ADD => {
                self.chosen = table::insert(&mut self.data.row, self.chosen);
                self.changed();
            }
            REMOVE => {
                table::remove(&mut self.data.row, self.chosen);
                self.changed();
            }
            FIT => {
                better::fit(&mut self.data.row, &self.light)?;
                self.changed();
            }
            IMPROVE => {
                let made = better::better(&self.data.row, &self.light)?;
                self.data.row = made.row;
                self.changed();
                self.better = Some([made.before, made.after]);
            }
            _ => {}
        }
        Ok(Flow::Continue)
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        self.refused = None;
        match (key, value) {
            (FORM, FieldValue::Choice { selected, .. }) => {
                if let Some(made) = of_form(selected) {
                    self.data.row = made;
                    self.changed();
                }
            }
            (FOCAL, FieldValue::Length(v)) => {
                self.refused = self.set_focal(v).err().map(Failure::from);
            }
            (STOP, FieldValue::Integer { value, .. }) => {
                let last = self.data.row.rows.len() as i64;
                self.data.row.stop = value.clamp(1, last.max(1)) as usize - 1;
                self.changed();
            }
            (MARGIN, FieldValue::Length(v)) => self.data.margin = v.max(0.0),
            (WIDTH, FieldValue::Length(v)) => self.light.width = v.max(0.0),
            (ANGLE, FieldValue::Angle(v)) => self.light.angle = v.abs(),
            (ONE, FieldValue::Bool(on)) => self.light.one = on,
            (CONICS, FieldValue::Bool(on)) => self.light.conics = on,
            (GLASSES, FieldValue::Bool(on)) => self.light.glasses = on,
            (WIDE, FieldValue::Bool(on)) => self.light.wide = on,
            (REVERSED, FieldValue::Bool(on)) => self.data.reversed = on,
            (PLANE | CENTER, FieldValue::Slot { filled, active }) => {
                let (which, at, slot) = match key {
                    PLANE => (Active::Plane, 0, &mut self.data.plane),
                    _ => (Active::Center, 1, &mut self.data.center),
                };
                if filled.is_none() {
                    *slot = None;
                    self.boxes[at] = None;
                }
                if active {
                    self.active = which;
                }
            }
            _ => {}
        }
    }

    fn pick(&mut self, cx: &mut Cx, item: &SelItem) -> Flow {
        self.refused = None;
        let picked = reference_of(item);
        let slot = match self.active {
            Active::Plane => &mut self.data.plane,
            Active::Center => &mut self.data.center,
        };
        *slot = if *slot == picked { None } else { picked };
        // At once: whoever reads the dialog after a click sees what it did.
        self.sync(cx);
        self.show_selection(cx);
        Flow::Continue
    }

    fn preview(&self, _cx: &Cx) -> Option<Mesh> {
        self.computed.as_ref()?.outcome.made().cloned()
    }

    fn holds_pick(&self) -> bool {
        self.data.plane.is_some() || self.data.center.is_some()
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        self.update(cx);
        match &self.computed {
            Some(c) => c.outcome.ready()?,
            None => return Err("err_lens_value"),
        };
        cx.doc.checkpoint();
        let first = self.write(cx);
        cx.select_only(first);
        cx.committed = Some(first);
        Ok(Flow::Finish)
    }
}
