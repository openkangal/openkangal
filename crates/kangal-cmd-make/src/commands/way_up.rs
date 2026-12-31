// SPDX-License-Identifier: AGPL-3.0-or-later
//! Best Way Up (docs/design/additive.md, "Which way up"): directions all
//! round the part, weighed by what matters to the user. OK opens Supports
//! with the chosen one.

use super::face_box::{face_of, FaceBox};
use super::way::{Process, Way};
use super::{kept_rows, kept_up, subject, words};
use crate::build::Shape;
use crate::command::{
    more_heading, Command, Cx, Field, FieldValue, Flow, ListRow, Overlay, Pick, Request, RowSign,
    SelFilter, SelItem,
};
use crate::doc::{FeatureId, Reference};
use crate::i18n::{tr, Lang};
use crate::settings;
use crate::table::{head, Cell, Table};
use crate::units::{NumberFormat, Quantity as Q};
use glam::DVec3;
use kangal_make::printing::search::{search_with, Rated, Weights};
use kangal_make::printing::{Against, NotDown, Wishes};
use kangal_make::shop::PrintLimits;
use kangal_make::{Part, Shop};

const BODY: &str = "f_make_body";
const WAY: &str = "f_make_way";
const LAYER: &str = "f_make_up_layer";
const SUPPORT: &str = "f_make_up_support";
const HEIGHT: &str = "f_make_up_height";
const STEPS: &str = "f_make_up_steps";
const HANGING: &str = "f_make_up_hanging";
const MORE: &str = "f_make_up_more";
const FOUND: &str = "f_make_up_found";
const DOWN: &str = "f_make_up_down";
const CLEAN: &str = "f_make_up_clean";
const FINE: &str = "f_make_up_fine";
const PULL: &str = "f_make_up_pull";
const FINE_WEIGHT: &str = "f_make_up_fine_weight";
const PULL_WEIGHT: &str = "f_make_up_pull_weight";
const SAID: &str = "f_make_up_said";
/// The boxes in the order of [`WayUp::active`].
const BOXES: [&str; 5] = [BODY, DOWN, CLEAN, FINE, PULL];
const NEXT: &str = "f_make_up_next";
/// So many rows are shown.
const SHOWN: usize = 12;
const MOST: i64 = 400;

/// What the list was made from.
#[derive(Clone, PartialEq)]
struct Asked {
    way: usize,
    layer: f64,
    weights: Weights,
    more: usize,
    wishes: Wishes,
}

pub struct WayUp {
    body: Option<FeatureId>,
    /// Lying down, kept clean, with fine steps.
    faces: [FaceBox; 3],
    /// The way the part is pulled most.
    pull: Option<Reference>,
    pull_pick: Option<Pick>,
    /// The box the next pick fills ([`BOXES`]).
    active: usize,
    /// Faces that are gone.
    gone: usize,
    refused: Option<NotDown>,
    /// Why the last pick was not taken.
    not_taken: Option<&'static str>,
    asked: Asked,
    shop: Shop,
    seen: Option<(Shape, Asked)>,
    found: Vec<Rated>,
    chosen: usize,
    /// OK goes on to Supports.
    next: bool,
    lang: Lang,
    reading: NumberFormat,
    /// Where the arrow stands, and how long it is.
    arrow: Option<(DVec3, f64)>,
}

impl Default for WayUp {
    fn default() -> WayUp {
        WayUp {
            body: None,
            faces: Default::default(),
            pull: None,
            pull_pick: None,
            active: 0,
            gone: 0,
            refused: None,
            not_taken: None,
            asked: Asked {
                way: 0,
                layer: 0.2,
                weights: Weights {
                    support: 1.0,
                    height: 0.5,
                    steps: 0.5,
                    hanging: 0.5,
                },
                more: 60,
                wishes: Wishes {
                    fine_weight: 1.0,
                    pull_weight: 1.0,
                    ..Wishes::default()
                },
            },
            shop: Shop::default(),
            seen: None,
            found: Vec::new(),
            chosen: 0,
            next: true,
            lang: Lang::default(),
            reading: NumberFormat::default(),
            arrow: None,
        }
    }
}

const KEPT: &[&str] = &[
    WAY,
    LAYER,
    SUPPORT,
    HEIGHT,
    STEPS,
    HANGING,
    MORE,
    NEXT,
    FINE_WEIGHT,
    PULL_WEIGHT,
];

impl WayUp {
    fn limits(&self) -> PrintLimits {
        match Process::Printing.ways()[self.asked.way] {
            Way::Printed(kind) => PrintLimits::of(&self.shop, kind),
            _ => unreachable!("a way of printing"),
        }
    }

    fn read(&mut self, cx: &Cx) {
        self.lang = cx.options.language;
        self.reading = cx.options.reading_format();
        let body = self.body.filter(|b| subject::is_solid(cx, *b));
        let Some(shape) = body.and_then(|b| cx.build.shape(b)) else {
            (self.seen, self.arrow) = (None, None);
            self.found.clear();
            return;
        };
        let read = [0, 1, 2].map(|k| self.faces[k].found(shape));
        self.gone = read.iter().map(|r| r.1).sum();
        let [down, clean, fine] = read.map(|r| r.0);
        self.pull_pick = (self.pull.as_ref()).map(|r| crate::transformation::pick_of(cx, r));
        let pull = self.pull.as_ref().and_then(|r| {
            let there = crate::transformation::resolve(&cx.doc, &cx.build, None, None, r);
            there.ok()?.direction()
        });
        self.asked.wishes = Wishes {
            down,
            clean,
            fine,
            pull,
            ..self.asked.wishes
        };
        let same = |s: &(Shape, Asked)| Shape::ptr_eq(&s.0, shape) && s.1 == self.asked;
        if self.seen.as_ref().is_some_and(same) {
            return;
        }
        self.found.clear();
        let Some(part) = Part::new(&shape.solid, &shape.mesh, &shape.index) else {
            return;
        };
        self.arrow = Some((
            0.5 * (part.lo + part.hi),
            0.7 * (part.hi - part.lo).length(),
        ));
        let found = search_with(
            &part,
            &self.limits(),
            self.asked.layer,
            (self.asked.weights, &self.asked.wishes),
            self.asked.more,
            &kangal_kernel::interrupt::stopped,
        );
        self.refused = found.as_ref().err().copied();
        self.found = found.unwrap_or_default();
        self.found.truncate(SHOWN);
        self.chosen = 0;
        let whole = !kangal_kernel::interrupt::stopped();
        self.seen = whole.then(|| (shape.clone(), self.asked.clone()));
    }

    /// What of the faces to be kept clean speaks against a way.
    fn against(&self, r: &Rated) -> String {
        let one = |a: &Against| {
            let key = match a {
                Against::Held(..) => "make_against_held",
                Against::StoodOn(..) => "make_against_stood",
                Against::OnPlate(..) => "make_against_plate",
            };
            let area = self.reading.result(Q::Area, a.area());
            words::filled(tr(self.lang, key), &[area])
        };
        let all: Vec<String> = r.against.iter().map(one).collect();
        all.join("; ")
    }

    /// Why there is no list, or why its first row is not as wished.
    fn said(&self) -> Option<&'static str> {
        match self.refused {
            Some(NotDown::Curved(_)) => return Some("make_down_curved"),
            Some(NotDown::Apart(..)) => return Some("make_down_apart"),
            Some(NotDown::NotLowest(_)) => return Some("make_down_not_lowest"),
            None => {}
        }
        if self.gone > 0 {
            return Some("make_up_gone");
        }
        let best = self.found.first()?;
        (best.touched() > 0.0).then_some("make_up_none_clean")
    }

    fn table(&self) -> Table {
        let word = |key: &str| tr(self.lang, key).to_owned();
        let f = &self.reading;
        let row = |r: &Rated| {
            vec![
                Cell::text(words::direction(r.way.up)),
                Cell::of(f, Q::Length, r.way.size[2]),
                Cell::of(f, Q::Volume, r.way.hanging.below),
                Cell::of(f, Q::Area, r.hanging),
                Cell::of(f, Q::Length, r.steps),
                Cell::text(words::time(60.0 * r.way.hours)),
                Cell::text(self.against(r)),
            ]
        };
        Table {
            heads: vec![
                word("make_col_up"),
                head(&word("make_col_height"), f, Q::Length),
                head(&word("make_col_support"), f, Q::Volume),
                head(&word("make_col_hanging"), f, Q::Area),
                head(&word("make_col_steps"), f, Q::Length),
                word("make_col_time"),
                word("make_col_against"),
            ],
            rows: self.found.iter().map(row).collect(),
        }
    }
}

impl Command for WayUp {
    fn id(&self) -> &'static str {
        "make_way_up"
    }

    fn prompt(&self) -> &'static str {
        match BOXES[self.active] {
            BODY => "prompt_make_body",
            PULL => "prompt_make_up_pull",
            _ => "prompt_make_up_faces",
        }
    }

    fn request(&self) -> Request {
        Request {
            pick: Some(match BOXES[self.active] {
                BODY => SelFilter::Body,
                PULL => SelFilter::Direction,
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
        self.shop = settings::shop(cx);
        kept_rows::recall(cx, self, KEPT);
        self.body = subject::first(cx);
        self.read(cx);
        Ok(Flow::Continue)
    }

    fn sync(&mut self, cx: &mut Cx) {
        self.read(cx);
    }

    fn fields(&self) -> Vec<Field> {
        let row = |key, value| Field { key, value };
        let w = &self.asked.weights;
        let there = !self.found.is_empty();
        let wishes = &self.asked.wishes;
        let mut out = vec![
            row(
                BODY,
                FieldValue::Slot {
                    filled: self.body.map(Pick::Feature),
                    active: self.active == 0,
                },
            ),
            row(
                WAY,
                FieldValue::Choice {
                    options: Process::Printing.names(),
                    selected: self.asked.way,
                },
            ),
            row(LAYER, FieldValue::Length(self.asked.layer)),
            row(SUPPORT, FieldValue::Number(w.support)),
            row(HEIGHT, FieldValue::Number(w.height)),
            row(STEPS, FieldValue::Number(w.steps)),
            row(HANGING, FieldValue::Number(w.hanging)),
            row(
                MORE,
                FieldValue::Integer {
                    value: self.asked.more as i64,
                    min: 0,
                    max: MOST,
                },
            ),
            row(
                FOUND,
                FieldValue::List {
                    rows: self.found.len(),
                    selected: there.then_some(self.chosen),
                },
            ),
            row(NEXT, FieldValue::Bool(self.next)),
        ];
        let faces = [DOWN, CLEAN, FINE].into_iter().zip(&self.faces);
        let boxes = faces
            .enumerate()
            .map(|(k, (key, faces))| row(key, faces.row(self.active == k + 1)));
        // After the body, before the way of printing.
        out.splice(1..1, boxes);
        if let Some(said) = self.said() {
            out.push(row(SAID, FieldValue::Info(said)));
        }
        out.push(more_heading());
        if !self.faces[2].faces.is_empty() {
            out.push(row(FINE_WEIGHT, FieldValue::Number(wishes.fine_weight)));
        }
        out.push(row(
            PULL,
            FieldValue::Slot {
                filled: self.pull_pick,
                active: BOXES[self.active] == PULL,
            },
        ));
        if self.pull.is_some() {
            out.push(row(PULL_WEIGHT, FieldValue::Number(wishes.pull_weight)));
        }
        out
    }

    /// These are ways of looking, not numbers of the part.
    fn formula_row(&self, _key: &str) -> Option<bool> {
        Some(false)
    }

    fn rows(&self, _key: &str) -> Vec<ListRow> {
        self.table().list()
    }

    fn list_columns(&self, _key: &str, _lang: Lang) -> Vec<String> {
        self.table().heads
    }

    fn list_sign(&self, _key: &str, row: usize) -> Option<RowSign> {
        match self.found.get(row)?.way.fits {
            false => Some(RowSign::Bad),
            true if self.found[row].touched() > 0.0 => Some(RowSign::Warning),
            true => (row == 0).then_some(RowSign::Best),
        }
    }

    fn select_row(&mut self, _cx: &mut Cx, _key: &str, row: Option<usize>) {
        if let Some(row) = row.filter(|r| *r < self.found.len()) {
            self.chosen = row;
        }
    }

    fn text(&self, _key: &str, _lang: Lang) -> String {
        String::new()
    }

    fn row_help(&self, key: &str, lang: Lang) -> String {
        match key {
            SUPPORT | HEIGHT | STEPS | HANGING => tr(lang, "f_make_up_weight_help").to_owned(),
            FOUND => tr(lang, "f_make_up_found_help").to_owned(),
            CLEAN => tr(lang, "f_make_up_clean_help").to_owned(),
            DOWN => tr(lang, "f_make_up_down_help").to_owned(),
            PULL => tr(lang, "f_make_up_pull_help").to_owned(),
            _ => String::new(),
        }
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        let w = &mut self.asked.weights;
        match (key, value) {
            (_, FieldValue::Slot { filled, active }) => {
                let Some(k) = BOXES.iter().position(|b| *b == key) else {
                    return;
                };
                if filled.is_none() {
                    match k {
                        0 => self.body = None,
                        4 => self.pull = None,
                        k => self.faces[k - 1] = FaceBox::default(),
                    }
                }
                if active {
                    self.active = k;
                }
            }
            (FINE_WEIGHT, FieldValue::Number(v)) if v.is_finite() && v >= 0.0 => {
                self.asked.wishes.fine_weight = v;
            }
            (PULL_WEIGHT, FieldValue::Number(v)) if v.is_finite() && v >= 0.0 => {
                self.asked.wishes.pull_weight = v;
            }
            (WAY, FieldValue::Choice { selected, .. })
                if selected < Process::Printing.ways().len() =>
            {
                self.asked.way = selected;
            }
            (LAYER, FieldValue::Length(v)) if v.is_finite() && v > 0.0 => self.asked.layer = v,
            (SUPPORT, FieldValue::Number(v)) if v.is_finite() && v >= 0.0 => w.support = v,
            (HEIGHT, FieldValue::Number(v)) if v.is_finite() && v >= 0.0 => w.height = v,
            (STEPS, FieldValue::Number(v)) if v.is_finite() && v >= 0.0 => w.steps = v,
            (HANGING, FieldValue::Number(v)) if v.is_finite() && v >= 0.0 => w.hanging = v,
            (MORE, FieldValue::Integer { value, .. }) => {
                self.asked.more = value.clamp(0, MOST) as usize;
            }
            (NEXT, FieldValue::Bool(on)) => self.next = on,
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
            4 => self.pull = crate::transformation::reference_of(item),
            k => match face_of(cx, self.body, item) {
                Some(face) => self.faces[k - 1].take(face),
                None => self.not_taken = Some("err_make_other_body"),
            },
        }
        self.read(cx);
        Flow::Continue
    }

    fn take_refusal(&mut self) -> Option<&'static str> {
        self.not_taken.take()
    }

    fn held(&self) -> Vec<SelItem> {
        self.faces.iter().flat_map(|f| f.held(self.body)).collect()
    }

    fn refined(&self) -> bool {
        self.pull.is_some()
    }

    fn overlay(&self) -> Overlay {
        let mut out = Overlay::default();
        if let (Some(r), Some((from, long))) = (self.found.get(self.chosen), self.arrow) {
            let tip = from + r.way.up * long;
            let side = 0.08 * long * r.way.up.any_orthonormal_vector();
            let back = tip - 0.15 * long * r.way.up;
            for line in [[from, tip], [tip, back + side], [tip, back - side]] {
                out.coloured.push((line, super::judge::COSTLY));
            }
        }
        out
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        kept_rows::remember(cx, self, KEPT);
        if let Some(r) = self.found.get(self.chosen) {
            kept_up::keep(cx, r.way.up);
            if self.next {
                cx.follow_up = Some("make_supports");
            }
        }
        Ok(Flow::Finish)
    }
}
