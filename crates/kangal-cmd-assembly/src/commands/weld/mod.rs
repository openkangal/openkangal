// SPDX-License-Identifier: AGPL-3.0-or-later
//! Weld (`asm_weld`, docs/design/welds.md): a seam between two parts of a
//! product. Faces of the first part and of the second say what it holds; where
//! it runs is found or given by edges. It is a thing of the product: the list
//! of welds, the mass, the sign on a drawing and the study read it.

mod drawn;
mod form;
pub mod list;

use super::asm_pick::{choose, refusal_of};
use crate::asm_constraint::ElementRef;
use crate::build::Shape;
use crate::command::{
    more_heading, Command, Cx, Field, FieldValue, Flow, Pick, Request, SelFilter, SelItem,
};
use crate::i18n::{tr, Lang};
use crate::naming::SubRef;
use crate::product::{constraint_item, constraint_of};
use crate::units::{NumberFormat, Quantity as Q};
use crate::welds::{self, Now, Pieces, Seam, SeamId, FILLER};
use form::Form;
use kangal_kernel::geom::Mesh;
use serde_json::Map;
use std::f64::consts::FRAC_PI_2;

const FIRST: &str = "f_weld_first";
const SECOND: &str = "f_weld_second";
const BROKEN: &str = "f_weld_broken";
const PIECE: &str = "f_weld_piece";
const CLEAR: &str = "f_weld_clear";
const FOUND: &str = "f_weld_found";
const NOTE: &str = "f_weld_note";
const EDGES: &str = "f_weld_edges";
const START: &str = "f_weld_start";
const END: &str = "f_weld_end";
const SITE: &str = "f_weld_site";
const PROCESS: &str = "f_weld_process";
const QUALITY: &str = "f_weld_quality";
const DENSITY: &str = "f_weld_density";

/// Something picked: its item for the box, and its name in its part.
type Picked = (SelItem, ElementRef);

/// The Weld dialog; also used to change one.
pub struct Weld {
    editing: Option<SeamId>,
    sides: [Vec<Picked>; 2],
    edges: Vec<Picked>,
    /// The next click takes an edge.
    picks_edges: bool,
    form: Form,
    broken: bool,
    pieces: Pieces,
    start: f64,
    end: f64,
    on_site: bool,
    process: String,
    quality: String,
    density: f64,
    /// The seam and the parts `now` was worked out for.
    worked: Option<(Seam, Vec<Shape>)>,
    now: Now,
    lang: Lang,
    format: NumberFormat,
    refused: Option<&'static str>,
}

impl Default for Weld {
    fn default() -> Weld {
        Weld {
            editing: None,
            sides: Default::default(),
            edges: Vec::new(),
            picks_edges: false,
            form: Form::default(),
            broken: false,
            pieces: Pieces {
                length: 50.0,
                gap: 50.0,
            },
            start: 0.0,
            end: 0.0,
            on_site: false,
            process: String::new(),
            quality: String::new(),
            density: FILLER,
            worked: None,
            now: Now::default(),
            lang: Lang::default(),
            format: NumberFormat::default(),
            refused: None,
        }
    }
}

impl Weld {
    fn load(&mut self, cx: &Cx, seam: &Seam) {
        // An element that is gone keeps its place under the item of the weld.
        let gone = SelItem::Feature(constraint_item(seam.id));
        let built = crate::asm_flexible::AsBuilt::of(cx);
        let all = |of: &[ElementRef]| -> Vec<Picked> {
            let item = |r: &ElementRef| {
                let there = built.as_ref().filter(|b| b.element(r).is_some());
                there.map_or(gone.clone(), |b| b.item_of(r))
            };
            of.iter().map(|r| (item(r), r.clone())).collect()
        };
        self.editing = Some(seam.id);
        self.sides = [all(&seam.sides[0]), all(&seam.sides[1])];
        self.edges = all(&seam.edges);
        self.form = Form::read(&seam.bead);
        self.broken = seam.pieces.is_some();
        self.pieces = seam.pieces.unwrap_or(self.pieces);
        (self.start, self.end) = (seam.start, seam.end);
        self.on_site = seam.on_site;
        self.process.clone_from(&seam.process);
        self.quality.clone_from(&seam.quality);
        self.density = seam.density;
    }

    /// A click: a face goes to the side of its part, an edge to the line.
    fn take(&mut self, cx: &Cx, item: &SelItem) -> Result<(), &'static str> {
        let (chosen, _) = choose(cx, item)?;
        let SelItem::Sub { feature, name } = item else {
            return Err("err_weld_pick");
        };
        let shape = cx.build.shapes.iter().find(|s| s.feature == *feature);
        let sub = shape.and_then(|s| s.resolve(name).ok());
        let picked = (item.clone(), chosen.reference);
        let into = match (sub, self.picks_edges) {
            (Some(SubRef::Edge(_)), true) => &mut self.edges,
            (Some(SubRef::Face(_)), false) => {
                let same =
                    |(_, r): &Picked| r.component == picked.1.component && r.path == picked.1.path;
                let own = self.sides.iter().position(|s| s.first().is_some_and(same));
                let free = self.sides.iter().position(Vec::is_empty);
                let side = own.or(free).ok_or("err_weld_third")?;
                &mut self.sides[side]
            }
            (_, true) => return Err("err_weld_edge"),
            _ => return Err("err_weld_pick"),
        };
        match into.iter().position(|(_, r)| *r == picked.1) {
            Some(i) => {
                into.remove(i);
            }
            None => into.push(picked),
        }
        Ok(())
    }

    fn made(&self) -> Seam {
        let names = |of: &[Picked]| of.iter().map(|p| p.1.clone()).collect();
        Seam {
            id: self.editing.unwrap_or(0),
            number: 0,
            name: String::new(),
            sides: [names(&self.sides[0]), names(&self.sides[1])],
            edges: match self.form.is_fillet() {
                true => names(&self.edges),
                false => Vec::new(),
            },
            bead: self.form.bead(),
            start: self.start,
            end: self.end,
            pieces: self.broken.then_some(self.pieces),
            on_site: self.on_site,
            process: self.process.trim().to_owned(),
            quality: self.quality.trim().to_owned(),
            density: self.density,
            extra: Map::new(),
        }
    }

    /// The angle of the corner, as far as it is known.
    fn angle(&self) -> f64 {
        match self.now.angle > 0.0 {
            true => self.now.angle,
            false => FRAC_PI_2,
        }
    }

    /// Lays the weld again when something about it changed.
    fn arrange(&mut self, cx: &Cx) {
        let lay = |w: &mut Weld| {
            let seam = w.made();
            let shapes = &cx.build.shapes;
            let known = w.worked.as_ref().is_some_and(|(s, on)| {
                let same = on.iter().zip(shapes).all(|(a, b)| Shape::ptr_eq(a, b));
                *s == seam && on.len() == shapes.len() && same
            });
            if !seam.sound() {
                (w.now, w.worked) = (Now::default(), None);
            } else if !known {
                w.now = welds::of(&seam, shapes, &cx.constraints.paths);
                w.worked = Some((seam, shapes.clone()));
            }
        };
        lay(self);
        let angle = self.angle();
        if self.form.propose(self.now.thickness, angle) {
            lay(self);
        }
    }

    /// Why there is nothing to make yet.
    fn check(&self) -> Result<(), &'static str> {
        if self.sides.iter().any(Vec::is_empty) {
            return Err("err_weld_sides");
        }
        if !self.made().sound() {
            return Err("err_weld_size");
        }
        match self.now.problem {
            Some(why) if !self.now.runs_somewhere() => Err(why),
            _ => Ok(()),
        }
    }

    /// What it takes: size, length, metal.
    fn said(&self) -> String {
        let n = &self.now;
        let f = &self.format;
        let size = match self.form.is_fillet() {
            true => {
                let whole = welds::section::leg_of(n.throat, self.angle());
                format!(
                    "a = {}, z = {}",
                    f.result(Q::Length, n.throat),
                    f.result(Q::Length, whole)
                )
            }
            false => format!("s = {}", f.result(Q::Length, n.throat)),
        };
        let row = n.runs.iter().find_map(|r| r.row);
        let row = row.map_or(String::new(), |r| {
            format!(
                "; {} x {} ({})",
                r.count,
                f.result(Q::Length, self.pieces.length),
                f.result(Q::Length, r.gap)
            )
        });
        tr(self.lang, "weld_said")
            .replacen("{}", &size, 1)
            .replacen("{}", &(f.result(Q::Length, n.length) + &row), 1)
            .replacen("{}", &f.result(Q::Volume, n.volume), 1)
            .replacen("{}", &f.result(Q::Mass, n.mass), 1)
    }
}

fn row(key: &'static str, value: FieldValue) -> Field {
    Field { key, value }
}

fn boxed(of: &[Picked], active: bool) -> FieldValue {
    FieldValue::Slot {
        filled: (!of.is_empty()).then_some(Pick::Several(of.len())),
        active,
    }
}

impl Command for Weld {
    fn id(&self) -> &'static str {
        "asm_weld"
    }

    fn prompt(&self) -> &'static str {
        match self.picks_edges {
            true => "prompt_weld_edges",
            false => "prompt_asm_weld",
        }
    }

    fn request(&self) -> Request {
        Request {
            pick: Some(SelFilter::AsmElement),
            point: false,
            dialog: true,
        }
    }

    fn held(&self) -> Vec<SelItem> {
        let all = self.sides.iter().flatten().chain(&self.edges);
        all.map(|p| p.0.clone()).collect()
    }

    fn reads_selection(&self) -> bool {
        self.editing.is_some()
    }

    fn begin(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        let p = cx.doc.product().ok_or("err_asm_not_product")?;
        let selected = cx.selection.iter().find_map(|item| match item {
            SelItem::Feature(f) => p.seam(constraint_of(*f)?).cloned(),
            _ => None,
        });
        // Faces come as picks, each with the point where it was clicked.
        if let Some(seam) = selected {
            self.load(cx, &seam);
        }
        self.sync(cx);
        Ok(Flow::Continue)
    }

    fn sync(&mut self, cx: &mut Cx) {
        self.lang = cx.options.language;
        self.format = cx.options.reading_format();
        self.arrange(cx);
    }

    fn fields(&self) -> Vec<Field> {
        let second = !self.sides[0].is_empty();
        let faces = !self.picks_edges;
        let mut rows = vec![
            row(FIRST, boxed(&self.sides[0], faces && !second)),
            row(SECOND, boxed(&self.sides[1], faces && second)),
        ];
        rows.extend(self.form.rows());
        rows.push(row(BROKEN, FieldValue::Bool(self.broken)));
        if self.broken {
            rows.push(row(PIECE, FieldValue::Length(self.pieces.length)));
            rows.push(row(CLEAR, FieldValue::Length(self.pieces.gap)));
        }
        if self.now.runs_somewhere() {
            rows.push(row(FOUND, FieldValue::Text));
        }
        let told = self.now.problem.map(FieldValue::Info);
        rows.extend(told.map(|value| row(NOTE, value)));
        rows.push(more_heading());
        if self.form.is_fillet() {
            rows.push(row(EDGES, boxed(&self.edges, self.picks_edges)));
        }
        rows.push(row(START, FieldValue::Length(self.start)));
        rows.push(row(END, FieldValue::Length(self.end)));
        if self.form.is_fillet() {
            rows.push(row(form::RAISED, FieldValue::Length(self.form.raised())));
        }
        rows.push(row(SITE, FieldValue::Bool(self.on_site)));
        rows.push(row(PROCESS, FieldValue::Edit));
        rows.push(row(QUALITY, FieldValue::Edit));
        rows.push(row(DENSITY, FieldValue::Number(self.density)));
        rows
    }

    fn field_quantity(&self, key: &str) -> Option<Q> {
        (key == DENSITY).then_some(Q::Density)
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        let angle = self.angle();
        if self.form.set(key, &value, angle) {
            self.picks_edges &= self.form.is_fillet();
            return;
        }
        match (key, value) {
            (FIRST | SECOND, FieldValue::Slot { filled, .. }) => {
                self.picks_edges = false;
                if filled.is_none() {
                    self.sides[usize::from(key == SECOND)].clear();
                }
            }
            (EDGES, FieldValue::Slot { filled, active }) => {
                self.picks_edges = active;
                if filled.is_none() {
                    self.edges.clear();
                }
            }
            (BROKEN, FieldValue::Bool(b)) => self.broken = b,
            (PIECE, FieldValue::Length(v)) => self.pieces.length = v,
            (CLEAR, FieldValue::Length(v)) => self.pieces.gap = v,
            (START, FieldValue::Length(v)) => self.start = v,
            (END, FieldValue::Length(v)) => self.end = v,
            (SITE, FieldValue::Bool(b)) => self.on_site = b,
            (DENSITY, FieldValue::Number(v)) => self.density = v,
            _ => {}
        }
    }

    fn text(&self, key: &str, _lang: Lang) -> String {
        match key {
            FOUND => self.said(),
            PROCESS => self.process.clone(),
            QUALITY => self.quality.clone(),
            _ => String::new(),
        }
    }

    fn set_text(&mut self, _cx: &mut Cx, key: &str, text: &str) -> Result<(), &'static str> {
        match key {
            PROCESS => text.clone_into(&mut self.process),
            QUALITY => text.clone_into(&mut self.quality),
            _ => {}
        }
        Ok(())
    }

    fn row_help(&self, key: &str, lang: Lang) -> String {
        let help = match key {
            EDGES => "f_weld_edges_help",
            CLEAR => "f_weld_clear_help",
            PROCESS => "f_weld_process_help",
            _ => return String::new(),
        };
        tr(lang, help).to_owned()
    }

    fn pick(&mut self, cx: &mut Cx, item: &SelItem) -> Flow {
        self.refused = self.take(cx, item).err();
        Flow::Continue
    }

    fn take_refusal(&mut self) -> Option<&'static str> {
        self.refused.take()
    }

    fn refusal(&self, cx: &Cx, item: &SelItem) -> Option<&'static str> {
        refusal_of(cx, item)
    }

    /// Faces for the sides, edges for the line.
    fn prefers(&self, cx: &Cx, item: &SelItem) -> bool {
        let SelItem::Sub { feature, name } = item else {
            return false;
        };
        let shape = cx.build.shapes.iter().find(|s| s.feature == *feature);
        match shape.and_then(|s| s.resolve(name).ok()) {
            Some(SubRef::Face(_)) => !self.picks_edges,
            Some(SubRef::Edge(_)) => self.picks_edges,
            _ => false,
        }
    }

    fn preview(&self, _cx: &Cx) -> Option<Mesh> {
        let piece = self.broken.then_some(self.pieces.length);
        let there = self.now.runs_somewhere();
        there.then(|| drawn::mesh(&self.now, self.start, self.end, piece))
    }

    fn ok_ready(&self) -> Option<Result<(), &'static str>> {
        Some(self.check())
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        self.arrange(cx);
        self.check()?;
        let made = self.made();
        cx.doc.checkpoint();
        let p = cx.doc.product_mut().ok_or("err_asm_not_product")?;
        let id = match self.editing {
            Some(id) => {
                let seam = p.welds.iter_mut().find(|w| w.id == id);
                let seam = seam.ok_or("err_weld_gone")?;
                *seam = Seam {
                    number: seam.number,
                    name: seam.name.clone(),
                    extra: std::mem::take(&mut seam.extra),
                    ..made
                };
                id
            }
            None => p.add_seam(made),
        };
        cx.selection = vec![SelItem::Feature(constraint_item(id))];
        Ok(Flow::Finish)
    }
}
