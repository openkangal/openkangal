// SPDX-License-Identifier: AGPL-3.0-or-later
//! Supports (docs/design/additive.md, "Supports"): walls, trees or a lattice
//! below what hangs, as a body of its own that touches the part with thin
//! necks and is cut or broken off.

use super::face_box::{face_of, FaceBox};
use super::support_marks::{self as by_hand, Marks};
use super::{feature, kept_rows, kept_up, subject, words};
use crate::body::Failure;
use crate::build::Shape;
use crate::command::{
    more_heading, Command, Cx, Field, FieldValue, Flow, ListRow, Overlay, Pick, Request, RowSign,
    SelFilter, SelItem,
};
use crate::doc::{FeatureId, FeatureKind};
use crate::i18n::{tr, Lang};
use crate::implicit::{body_marks, raw, ImplicitBody, StoredGrid, SupportForm, SupportRecipe};
use crate::settings;
use crate::table::{head, Cell, Table};
use crate::units::{NumberFormat, Quantity as Q};
use glam::DVec3;
use kangal_additive::support::{supports_by, whole_layers, Form, Left, Rules, Shape as Asked};
use kangal_kernel::geom::Mesh;
use kangal_make::printing::plate::{stand, stood, Stand, LEAN};
use kangal_make::printing::{way, ways, Way};
use kangal_make::shop::{PrintLimits, Printing};
use kangal_make::Part;

const BODY: &str = "f_make_body";
const UPS: &str = "f_make_ups";
const FORM: &str = "f_make_sup_form";
const ANGLE: &str = "f_make_sup_angle";
const PITCH: &str = "f_make_sup_pitch";
const THICK: &str = "f_make_sup_thick";
const NECK: &str = "f_make_sup_neck";
const LONG: &str = "f_make_sup_long";
const GAP: &str = "f_make_sup_gap";
const FREE: &str = "f_make_sup_free";
const PLATE: &str = "f_make_sup_plate";
const ABOVE: &str = "f_make_sup_above";
const BELOW: &str = "f_make_sup_below";
const LAYER: &str = "f_make_up_layer";
const SHOW: &str = "f_make_sup_show";
const FACTS: &str = "f_make_facts";
const NOTE: &str = "f_make_note";
const LOST: &str = "f_make_sup_lost";
const FORMS: &[&str] = &["make_sup_walls", "make_sup_trees", "make_sup_lattice"];
const FORM_OF: [Form; 3] = [Form::Walls, Form::Trees, Form::Lattice];
const KEPT: &[&str] = &[
    FORM, ANGLE, PITCH, THICK, NECK, LONG, GAP, PLATE, ABOVE, BELOW, LAYER,
];
/// The boxes in the order of [`Supports::active`].
const BOXES: [&str; 3] = [BODY, FREE, by_hand::FACE];

/// Finished supports, and what they were made from.
struct Made {
    of: (Shape, DVec3, Asked, Rules),
    /// None: nothing hangs.
    body: Option<(ImplicitBody, Mesh)>,
    volume: f64,
    contact: f64,
    left: Left,
    /// Branches that are thin for their length.
    slender: usize,
    /// How the part and its supports stand on the plate.
    stand: Option<Stand>,
}

/// The gaps as they are asked, mm.
#[derive(Clone, Copy)]
struct Gaps {
    above: f64,
    below: f64,
    layer: f64,
}

pub struct Supports {
    /// The feature opened again.
    editing: Option<FeatureId>,
    body: Option<FeatureId>,
    /// The box the next pick fills ([`BOXES`]).
    active: usize,
    keep_free: FaceBox,
    marks: Marks,
    plate_only: bool,
    gaps: Gaps,
    /// Faces that are gone.
    gone: usize,
    rules: Rules,
    refused: Option<&'static str>,
    up: DVec3,
    ups: Vec<Way>,
    /// The solid the ways up belong to.
    seen: Option<Shape>,
    asked: Asked,
    made: Option<Made>,
    failed: Option<Failure>,
    lang: Lang,
    reading: NumberFormat,
}

impl Default for Supports {
    fn default() -> Supports {
        Supports {
            editing: None,
            body: None,
            active: 0,
            keep_free: FaceBox::default(),
            marks: Marks::default(),
            plate_only: false,
            gaps: Gaps {
                above: 0.0,
                below: 0.0,
                layer: 0.2,
            },
            gone: 0,
            rules: Rules::default(),
            refused: None,
            up: DVec3::Z,
            ups: Vec::new(),
            seen: None,
            asked: Asked {
                form: Form::Walls,
                angle: std::f64::consts::FRAC_PI_4,
                pitch: 3.0,
                thick: 0.6,
                neck: 0.5,
                neck_height: 0.8,
                gap: 0.4,
            },
            made: None,
            failed: None,
            lang: Lang::default(),
            reading: NumberFormat::default(),
        }
    }
}

fn shape(cx: &Cx, body: Option<FeatureId>) -> Option<&Shape> {
    let body = body.filter(|b| subject::is_solid(cx, *b));
    cx.build.shape(body?)
}

impl Supports {
    /// Opens supports again.
    pub fn edit(id: FeatureId, recipe: &SupportRecipe) -> Supports {
        let form = match recipe.form {
            SupportForm::Walls => Form::Walls,
            SupportForm::Trees => Form::Trees,
            SupportForm::Lattice => Form::Lattice,
        };
        Supports {
            editing: Some(id),
            body: Some(recipe.body),
            keep_free: FaceBox {
                faces: recipe.keep_free.clone(),
            },
            marks: Marks::of(recipe.marks.clone()),
            plate_only: recipe.plate_only,
            gaps: Gaps {
                above: recipe.above,
                below: recipe.below,
                layer: recipe.layer,
            },
            up: DVec3::from(recipe.up).normalize_or(DVec3::Z),
            asked: Asked {
                form,
                angle: recipe.angle,
                pitch: recipe.pitch,
                thick: recipe.thick,
                neck: recipe.neck,
                neck_height: recipe.neck_height,
                gap: recipe.gap,
            },
            ..Supports::default()
        }
    }

    /// What is kept beside the grid.
    fn recipe(&self, body: FeatureId, shape: &Shape) -> SupportRecipe {
        let a = &self.asked;
        SupportRecipe {
            body,
            up: self.up.to_array(),
            form: match a.form {
                Form::Walls => SupportForm::Walls,
                Form::Trees => SupportForm::Trees,
                Form::Lattice => SupportForm::Lattice,
            },
            angle: a.angle,
            pitch: a.pitch,
            thick: a.thick,
            neck: a.neck,
            neck_height: a.neck_height,
            gap: a.gap,
            above: self.gaps.above,
            below: self.gaps.below,
            layer: self.gaps.layer,
            plate_only: self.plate_only,
            keep_free: self.keep_free.faces.clone(),
            marks: self.marks.list.clone(),
            made_for: body_marks(&shape.solid),
        }
    }

    fn read(&mut self, cx: &Cx) {
        self.lang = cx.options.language;
        self.reading = cx.options.reading_format();
        let Some(shape) = shape(cx, self.body) else {
            (self.seen, self.made, self.failed) = (None, None, None);
            self.ups.clear();
            return;
        };
        let same = |s: &Shape| Shape::ptr_eq(s, shape);
        if !self.seen.as_ref().is_some_and(same) {
            self.ups.clear();
            if let Some(part) = Part::new(&shape.solid, &shape.mesh, &shape.index) {
                let limits = PrintLimits::of(&settings::shop(cx), Printing::Filament);
                self.ups = ways(&part, &limits);
                if self.row().is_none() {
                    self.ups.insert(0, way(&part, &limits, self.up));
                }
            }
            self.seen = Some(shape.clone());
        }
        let (free, lost) = self.keep_free.found(shape);
        let (marks, gone) = self.marks.on(shape);
        self.gone = lost + gone;
        self.marks.read(cx);
        self.rules = Rules {
            plate_only: self.plate_only,
            above: whole_layers(self.gaps.above, self.gaps.layer),
            below: whole_layers(self.gaps.below, self.gaps.layer),
            keep_free: free.into_iter().map(|f| f as u32).collect(),
            marks,
        };
        let now = |m: &Made| {
            same(&m.of.0) && m.of.1 == self.up && m.of.2 == self.asked && m.of.3 == self.rules
        };
        if !self.made.as_ref().is_some_and(now) {
            self.made = None;
        }
    }

    fn row(&self) -> Option<usize> {
        self.ups.iter().position(|w| w.up.dot(self.up) > 0.9999)
    }

    /// Makes them, unless they are there already.
    fn make(&mut self, cx: &Cx) -> Result<(), &'static str> {
        self.read(cx);
        if self.made.is_some() {
            return Ok(());
        }
        let shape = shape(cx, self.body).ok_or("err_make_no_solid")?;
        let stopped = &kangal_kernel::interrupt::stopped;
        let made = supports_by(&shape.mesh.tris, self.up, &self.asked, &self.rules, stopped);
        let made = made.map_err(|e| raw("err_make_sup", e.to_string()));
        let made = made.and_then(|(made, left)| {
            let of = (shape.clone(), self.up, self.asked, self.rules.clone());
            // Tipping goes by the part and its supports together.
            let stands = |more: Option<&Mesh>| {
                let tris = shape.mesh.tris.iter();
                let all = tris.chain(more.into_iter().flat_map(|m| &m.tris));
                let all: Vec<[DVec3; 3]> = all.map(|t| t.p).collect();
                stand(&stood(&all, self.up), 0.0)
            };
            let Some(made) = made else {
                return Ok(Made {
                    of,
                    body: None,
                    volume: 0.0,
                    contact: 0.0,
                    left,
                    slender: 0,
                    stand: stands(None),
                });
            };
            let grid = StoredGrid::distance(&made.body);
            let grid = grid.map_err(|e| raw("err_make_sup", e.to_string()))?;
            let body = ImplicitBody::from_grids(None, Vec::new(), Vec::new(), vec![grid], None);
            let shown = crate::implicit::draft(&cx.doc, &cx.build, &body, &|_| None)?;
            let shown = shown.0.display();
            Ok(Made {
                of,
                volume: made.volume,
                contact: made.contact,
                left,
                slender: made.slender,
                stand: stands(Some(&shown)),
                body: Some((body, shown)),
            })
        });
        match made {
            Ok(made) => (self.made, self.failed) = (Some(made), None),
            Err(why) => (self.made, self.failed) = (None, Some(why)),
        }
        Ok(())
    }

    /// What there is to say about finished supports, a line for each.
    fn facts(&self, m: &Made, lang: Lang) -> String {
        let f = &self.reading;
        let say = |key: &str, values: &[String]| words::filled(tr(lang, key), values);
        let mut out = vec![match m.body {
            Some(_) => say(
                "make_sup_facts",
                &[f.result(Q::Volume, m.volume), f.result(Q::Area, m.contact)],
            ),
            None => tr(lang, "make_sup_none").to_owned(),
        }];
        if m.left.places > 0 {
            let values = [m.left.places.to_string(), f.result(Q::Area, m.left.area)];
            out.push(say("make_sup_left", &values));
        }
        if m.slender > 0 {
            out.push(say("make_sup_slender", &[m.slender.to_string()]));
        }
        match m.stand {
            Some(s) if s.lean < 0.0 => {
                out.push(say("make_stand_falls", &[f.result(Q::Length, s.height)]));
            }
            Some(s) if s.lean < LEAN => out.push(say(
                "make_stand_tips",
                &[f.result(Q::Angle, s.lean), f.result(Q::Length, s.brim)],
            )),
            _ => {}
        }
        out.join("\n")
    }

    fn table(&self) -> Table {
        let word = |key: &str| tr(self.lang, key).to_owned();
        let f = &self.reading;
        let row = |w: &Way| {
            vec![
                Cell::text(words::direction(w.up)),
                Cell::of(f, Q::Length, w.size[2]),
                Cell::of(f, Q::Volume, w.hanging.below),
            ]
        };
        Table {
            heads: vec![
                word("make_col_up"),
                head(&word("make_col_height"), f, Q::Length),
                head(&word("make_col_support"), f, Q::Volume),
            ],
            rows: self.ups.iter().map(row).collect(),
        }
    }
}

impl Command for Supports {
    fn id(&self) -> &'static str {
        "make_supports"
    }

    fn prompt(&self) -> &'static str {
        match BOXES[self.active] {
            BODY => "prompt_make_supports",
            FREE => "prompt_make_sup_free",
            _ => "prompt_make_sup_mark",
        }
    }

    fn request(&self) -> Request {
        Request {
            pick: Some(match self.active {
                0 => SelFilter::Body,
                _ => SelFilter::Face,
            }),
            point: false,
            dialog: true,
        }
    }

    fn begin(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        if !cx.doc.is_part() {
            return Err("err_make_part_only");
        }
        if self.editing.is_some() {
            self.read(cx);
            return Ok(Flow::Continue);
        }
        let limits = PrintLimits::of(&settings::shop(cx), Printing::Filament);
        if limits.overhang > 0.0 {
            self.asked.angle = limits.overhang;
        }
        kept_rows::recall(cx, self, KEPT);
        self.up = kept_up::of(cx).unwrap_or(DVec3::Z);
        self.body = subject::first(cx);
        self.read(cx);
        Ok(Flow::Continue)
    }

    fn sync(&mut self, cx: &mut Cx) {
        self.read(cx);
    }

    fn fields(&self) -> Vec<Field> {
        let row = |key, value| Field { key, value };
        let a = &self.asked;
        let form = FORM_OF.iter().position(|f| *f == a.form).unwrap_or(0);
        let mut out = vec![
            row(
                BODY,
                FieldValue::Slot {
                    filled: self.body.map(Pick::Feature),
                    active: self.active == 0,
                },
            ),
            row(
                UPS,
                FieldValue::List {
                    rows: self.ups.len(),
                    selected: self.row(),
                },
            ),
            row(
                FORM,
                FieldValue::Choice {
                    options: FORMS,
                    selected: form,
                },
            ),
            row(ANGLE, FieldValue::Angle(a.angle)),
            row(PITCH, FieldValue::Length(a.pitch)),
            row(THICK, FieldValue::Length(a.thick)),
            row(NECK, FieldValue::Length(a.neck)),
            row(LONG, FieldValue::Length(a.neck_height)),
            row(GAP, FieldValue::Length(a.gap)),
            row(PLATE, FieldValue::Bool(self.plate_only)),
            row(FREE, self.keep_free.row(self.active == 1)),
            row(
                SHOW,
                FieldValue::Button {
                    enabled: self.seen.is_some(),
                },
            ),
        ];
        if self.made.is_some() {
            out.push(row(FACTS, FieldValue::Text));
        }
        out.extend(feature::note_row(NOTE, self.failed.as_ref()));
        if self.gone > 0 {
            out.push(row(LOST, FieldValue::Info("make_sup_gone")));
        }
        out.push(more_heading());
        out.push(row(ABOVE, FieldValue::Length(self.gaps.above)));
        out.push(row(BELOW, FieldValue::Length(self.gaps.below)));
        if self.gaps.above > 0.0 || self.gaps.below > 0.0 {
            out.push(row(LAYER, FieldValue::Length(self.gaps.layer)));
        }
        out.extend(self.marks.fields(self.active == 2));
        out
    }

    /// The body made is kept as it is: no parameter of it is left.
    fn formula_row(&self, _key: &str) -> Option<bool> {
        Some(false)
    }

    fn rows(&self, key: &str) -> Vec<ListRow> {
        if key == by_hand::LIST {
            return self.marks.rows(&self.reading, self.lang);
        }
        self.table().list()
    }

    fn list_columns(&self, key: &str, _lang: Lang) -> Vec<String> {
        if key == by_hand::LIST {
            return Vec::new();
        }
        self.table().heads
    }

    fn list_sign(&self, key: &str, row: usize) -> Option<RowSign> {
        if key == by_hand::LIST {
            return None;
        }
        (!self.ups.get(row)?.fits).then_some(RowSign::Bad)
    }

    fn select_row(&mut self, cx: &mut Cx, key: &str, row: Option<usize>) {
        if key == by_hand::LIST {
            self.marks.choose(row);
        } else if let Some(w) = row.and_then(|r| self.ups.get(r)) {
            self.up = w.up;
        }
        self.read(cx);
    }

    fn text(&self, key: &str, lang: Lang) -> String {
        match (key, &self.made) {
            (FACTS, Some(m)) => self.facts(m, lang),
            _ => feature::note_text(key, NOTE, self.failed.as_ref(), lang),
        }
    }

    fn row_help(&self, key: &str, lang: Lang) -> String {
        match key {
            UPS => tr(lang, "f_make_sup_ups_help").to_owned(),
            NECK => tr(lang, "f_make_sup_neck_help").to_owned(),
            PLATE => tr(lang, "f_make_sup_plate_help").to_owned(),
            ABOVE | BELOW => tr(lang, "f_make_sup_above_help").to_owned(),
            by_hand::FACE => tr(lang, "f_make_sup_mark_help").to_owned(),
            _ => String::new(),
        }
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        if self.marks.set(key, &value) {
            return;
        }
        let a = &mut self.asked;
        match (key, value) {
            (_, FieldValue::Slot { filled, active }) => {
                let Some(k) = BOXES.iter().position(|b| *b == key) else {
                    return;
                };
                match (k, filled) {
                    (0, None) => self.body = None,
                    (1, None) => self.keep_free = FaceBox::default(),
                    _ => {}
                }
                if active {
                    self.active = k;
                }
            }
            (PLATE, FieldValue::Bool(on)) => self.plate_only = on,
            (ABOVE, FieldValue::Length(v)) if v.is_finite() && v >= 0.0 => self.gaps.above = v,
            (BELOW, FieldValue::Length(v)) if v.is_finite() && v >= 0.0 => self.gaps.below = v,
            (LAYER, FieldValue::Length(v)) if v.is_finite() && v > 0.0 => self.gaps.layer = v,
            (FORM, FieldValue::Choice { selected, .. }) if selected < FORM_OF.len() => {
                a.form = FORM_OF[selected];
            }
            (ANGLE, FieldValue::Angle(v)) if v.is_finite() => a.angle = v,
            (PITCH, FieldValue::Length(v)) if v.is_finite() => a.pitch = v,
            (THICK, FieldValue::Length(v)) if v.is_finite() => a.thick = v,
            (NECK, FieldValue::Length(v)) if v.is_finite() => a.neck = v,
            (LONG, FieldValue::Length(v)) if v.is_finite() => a.neck_height = v,
            (GAP, FieldValue::Length(v)) if v.is_finite() => a.gap = v,
            _ => {}
        }
    }

    fn pick(&mut self, cx: &mut Cx, item: &SelItem) -> Flow {
        match self.active {
            0 => {
                if let Some(body) = subject::picked(cx, item) {
                    self.body = Some(body);
                }
            }
            1 => match face_of(cx, self.body, item) {
                Some(face) => self.keep_free.take(face),
                None => self.refused = Some("err_make_other_body"),
            },
            _ => self.refused = self.marks.take(cx, self.body, item).err(),
        }
        self.read(cx);
        Flow::Continue
    }

    fn press(&mut self, cx: &mut Cx, key: &str) -> Result<Flow, &'static str> {
        match key {
            SHOW => self.make(cx)?,
            by_hand::REMOVE => self.marks.remove(),
            _ => {}
        }
        Ok(Flow::Continue)
    }

    fn take_refusal(&mut self) -> Option<&'static str> {
        self.refused.take()
    }

    fn held(&self) -> Vec<SelItem> {
        self.keep_free.held(self.body)
    }

    /// A gap or something put there by hand shows the rows behind More.
    fn refined(&self) -> bool {
        self.gaps.above > 0.0 || self.gaps.below > 0.0 || !self.marks.list.is_empty()
    }

    /// What hangs and is not held, in red.
    fn overlay(&self) -> Overlay {
        let mut out = Overlay::default();
        for p in self.made.iter().flat_map(|m| &m.left.at) {
            out.coloured
                .push(([*p, *p - self.up], super::judge::CANNOT));
        }
        out
    }

    fn preview_replaces(&self, _cx: &Cx) -> Option<FeatureId> {
        self.editing.filter(|_| self.made.is_some())
    }

    fn preview(&self, _cx: &Cx) -> Option<Mesh> {
        let body = self.made.as_ref()?.body.as_ref()?;
        Some(body.1.clone())
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        let Some(of) = self.body else {
            return Ok(Flow::Finish);
        };
        let recipe = shape(cx, self.body).map(|s| self.recipe(of, s));
        // Opened and closed again: nothing is to be made.
        if let Some(FeatureKind::Implicit(own)) = self
            .editing
            .and_then(|id| cx.doc.feature(id))
            .map(|f| &f.kind)
        {
            if own.support == recipe {
                return Ok(Flow::Finish);
            }
        }
        self.make(cx)?;
        // Why there are none stands in the window.
        let made = self.made.take().ok_or("err_make_sup")?;
        kept_rows::remember(cx, self, KEPT);
        kept_up::keep(cx, self.up);
        let (mut body, _) = made.body.ok_or("err_make_sup_none")?;
        body.support = recipe;
        feature::commit(cx, self.editing, "Supports", FeatureKind::Implicit(body));
        Ok(Flow::Finish)
    }
}
