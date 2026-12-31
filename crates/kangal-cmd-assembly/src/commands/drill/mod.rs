// SPDX-License-Identifier: AGPL-3.0-or-later
//! Drill Through Parts (`asm_drill`, docs/design/product-cuts.md): a hole
//! through the parts of a product that lie on each other, made after they are
//! put together. A click on a flat face sets where it begins, square to the
//! face; a click on a hole follows it. The parts on the way are listed and can
//! be left whole or get a size of their own. The files of the parts are not
//! changed, unless asked.

mod plan;

use super::asm_multi::add_moved;
use super::asm_pick::{choose, refusal_of};
use crate::asm_constraint::Element;
use crate::command::{
    more_heading, Cell, Command, Cx, Field, FieldValue, Flow, Pick, Request, SelFilter, SelItem,
    Sheet, SheetRow,
};
use crate::i18n::{tr, Lang};
use crate::product::{constraint_item, constraint_of};
use crate::product_cuts::{tool_mesh, CutId, PartHere, ProductCut};
use crate::screw_holes::{Fit, SCREW_NAMES};
use crate::units::{NumberFormat, Quantity as Q};
use glam::DVec3;
use kangal_kernel::extents;
use kangal_kernel::geom::Mesh;
use kangal_kernel::transform::Transform;
use plan::{Line, Sizes};
use serde_json::Map;

const ON: &str = "f_pcut_on";
const TURN: &str = "f_pcut_turn";
const SCREW: &str = "f_pcut_screw";
const FIT: &str = "f_pcut_fit";
const DIAMETER: &str = "f_pcut_diameter";
const TAPPED: &str = "f_pcut_tapped";
const HEAD: &str = "f_pcut_head";
const BLIND: &str = "f_pcut_blind";
const DEPTH: &str = "f_pcut_depth";
const PARTS: &str = "f_pcut_parts";
const NOTE: &str = "f_pcut_note";
const FILES: &str = "f_pcut_files";
const FITS: &[&str] = &["fit_close", "fit_normal", "fit_loose"];
const COLUMNS: [&str; 4] = [
    "pcut_col_part",
    "pcut_col_cut",
    "pcut_col_diameter",
    "pcut_col_way",
];
const WORDS: [&str; 2] = ["pcut_yes", "pcut_no"];
/// Two clicks this close, mm, are one place.
const SAME: f64 = 1e-3;

/// A place picked.
#[derive(Clone, Debug)]
struct Place {
    item: SelItem,
    at: DVec3,
    /// The other end of the hole that was picked.
    end: Option<DVec3>,
}

/// What the list of parts was worked out from.
struct Worked {
    points: Vec<DVec3>,
    dir: DVec3,
    diameter: f64,
    here: Vec<PartHere>,
}

impl Worked {
    fn is_of(&self, points: &[DVec3], dir: DVec3, diameter: f64, here: &[PartHere]) -> bool {
        let same = |(a, b): (&PartHere, &PartHere)| {
            a.path == b.path
                && a.at == b.at
                && a.hidden == b.hidden
                && a.shapes.len() == b.shapes.len()
                && (a.shapes.iter().zip(&b.shapes)).all(|(x, y)| crate::build::Shape::ptr_eq(x, y))
        };
        self.points == points
            && self.dir == dir
            && self.diameter == diameter
            && self.here.len() == here.len()
            && self.here.iter().zip(here).all(same)
    }
}

/// The Drill Through Parts dialog; also used to change a cut.
#[derive(Default)]
pub struct DrillThrough {
    editing: Option<CutId>,
    places: Vec<Place>,
    dir: DVec3,
    sizes: Sizes,
    /// The depth shown when it is not through.
    depth: f64,
    lines: Vec<Line>,
    chosen: Option<usize>,
    files: bool,
    worked: Option<Worked>,
    lang: Lang,
    format: NumberFormat,
    refused: Option<&'static str>,
}

impl DrillThrough {
    pub fn new() -> Self {
        DrillThrough {
            depth: 15.0,
            ..DrillThrough::default()
        }
    }

    fn load(&mut self, cx: &Cx, cut: &ProductCut) {
        self.editing = Some(cut.id);
        self.dir = cut.dir();
        let item = SelItem::Feature(constraint_item(cut.id));
        let place = |p: &[f64; 3]| Place {
            item: item.clone(),
            at: DVec3::from_array(*p),
            end: None,
        };
        self.places = cut.points.iter().map(place).collect();
        (self.sizes, self.lines) = plan::read(cut, &cx.constraints.here);
        self.depth = self.sizes.depth.unwrap_or(self.depth);
    }

    fn points(&self) -> Vec<DVec3> {
        self.places.iter().map(|p| p.at).collect()
    }

    /// Lists the parts on the way again when something about it changed.
    fn arrange(&mut self, cx: &Cx) {
        let (points, here) = (self.points(), &cx.constraints.here);
        let diameter = self.sizes.clear();
        let known = self.worked.as_ref();
        if known.is_some_and(|w| w.is_of(&points, self.dir, diameter, here)) {
            return;
        }
        if diameter.is_finite() && diameter > SAME {
            self.lines = plan::lines(here, &points, self.dir, diameter, &self.lines);
        }
        self.chosen = self.chosen.filter(|&i| i < self.lines.len());
        self.worked = Some(Worked {
            points,
            dir: self.dir,
            diameter,
            here: here.clone(),
        });
    }

    fn take(&mut self, cx: &Cx, item: &SelItem) -> Result<(), &'static str> {
        let (chosen, _) = choose(cx, item)?;
        let place = |at, end| Place {
            item: item.clone(),
            at,
            end,
        };
        let (place, dir) = match chosen.element.ok_or("err_pcut_pick")? {
            Element::Plane { origin, normal } => {
                let p = cx.pick_at.or_else(|| middle(cx, item)).unwrap_or(origin);
                (place(p - normal * (p - origin).dot(normal), None), -normal)
            }
            Element::Cylinder { origin, dir, .. } => {
                let [a, b] = ends(cx, item, origin, dir).ok_or("err_pcut_pick")?;
                let near = cx
                    .pick_at
                    .is_none_or(|p| (p - a).dot(dir).abs() <= (p - b).dot(dir).abs());
                match near {
                    true => (place(a, Some(b)), dir),
                    false => (place(b, Some(a)), -dir),
                }
            }
            _ => return Err("err_pcut_pick"),
        };
        if let Some(i) = (self.places.iter()).position(|q| q.at.distance(place.at) <= SAME) {
            self.places.remove(i);
            return Ok(());
        }
        if !self.places.is_empty() && self.dir.distance(dir) > 1e-9 {
            return Err("err_pcut_direction");
        }
        self.dir = dir;
        self.places.push(place);
        Ok(())
    }

    /// Why there is nothing to make yet.
    fn check(&self) -> Result<(), &'static str> {
        if self.places.is_empty() {
            return Err("err_pcut_no_place");
        }
        if !self.lines.iter().any(|l| l.on) {
            return Err("err_pcut_no_part");
        }
        let cut = self.made();
        match cut.sound() {
            true => Ok(()),
            false => Err("err_pcut_size"),
        }
    }

    fn made(&self) -> ProductCut {
        let mut sizes = self.sizes.clone();
        sizes.depth = sizes.depth.map(|_| self.depth);
        ProductCut {
            id: self.editing.unwrap_or(0),
            name: String::new(),
            points: self.places.iter().map(|p| p.at.to_array()).collect(),
            direction: self.dir.to_array(),
            targets: plan::targets(&self.lines, &sizes),
            screw: sizes.screw().map(|s| s.name.to_owned()),
            tapped: sizes.tapped && sizes.screw.is_some(),
            extra: Map::new(),
        }
    }

    /// Something to be said of the list.
    fn note(&self) -> Option<&'static str> {
        let on = self.lines.iter().filter(|l| l.on);
        if on.clone().any(|l| l.span.is_none()) {
            return Some("pcut_note_missed");
        }
        if self.sizes.tapped && self.sizes.screw.is_some() && on.count() < 2 {
            return Some("pcut_note_one_part");
        }
        let grazed = self.lines.iter().any(|l| l.grazed && !l.on);
        grazed.then_some("pcut_note_grazed")
    }

    fn mm(&self, v: f64) -> String {
        self.format.number(Q::Length, v)
    }
}

/// The middle of the face `item`, for a click without a place.
fn middle(cx: &Cx, item: &SelItem) -> Option<DVec3> {
    let SelItem::Sub { feature, name } = item else {
        return None;
    };
    let shape = cx.build.shapes.iter().find(|s| s.feature == *feature)?;
    match shape.resolve(name).ok()? {
        crate::naming::SubRef::Face(f) => Some(crate::body::face_center(&shape.solid, f)),
        _ => None,
    }
}

/// Where the round face `item` begins and ends on its axis.
fn ends(cx: &Cx, item: &SelItem, origin: DVec3, dir: DVec3) -> Option<[DVec3; 2]> {
    let SelItem::Sub { feature, name } = item else {
        return None;
    };
    let shape = cx.build.shapes.iter().find(|s| s.feature == *feature)?;
    let crate::naming::SubRef::Face(f) = shape.resolve(name).ok()? else {
        return None;
    };
    let (spans, _) = extents::faces_along(&shape.solid, &[f], &[dir])?;
    let on = |v: f64| origin + dir * (v - origin.dot(dir));
    Some(spans.first()?.map(on))
}

fn row(key: &'static str, value: FieldValue) -> Field {
    Field { key, value }
}

impl Command for DrillThrough {
    fn id(&self) -> &'static str {
        "asm_drill"
    }

    fn prompt(&self) -> &'static str {
        "prompt_asm_drill"
    }

    fn request(&self) -> Request {
        Request {
            pick: Some(SelFilter::AsmElement),
            point: false,
            dialog: true,
        }
    }

    fn held(&self) -> Vec<SelItem> {
        self.places.iter().map(|p| p.item.clone()).collect()
    }

    fn reads_selection(&self) -> bool {
        self.editing.is_some()
    }

    fn begin(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        let p = cx.doc.product().ok_or("err_asm_not_product")?;
        let selected = cx.selection.iter().find_map(|item| match item {
            SelItem::Feature(f) => p.cut(constraint_of(*f)?).cloned(),
            _ => None,
        });
        // Faces come as picks, each with the point where it was clicked.
        if let Some(cut) = selected {
            self.load(cx, &cut);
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
        let n = self.places.len();
        let mut rows = vec![row(
            ON,
            FieldValue::Slot {
                filled: (n > 0).then_some(Pick::Several(n)),
                active: true,
            },
        )];
        if n > 0 && self.places.iter().all(|p| p.end.is_some()) {
            rows.push(row(TURN, FieldValue::Button { enabled: true }));
        }
        rows.push(row(
            SCREW,
            FieldValue::Choice {
                options: SCREW_NAMES,
                selected: self.sizes.screw.map_or(0, |i| i + 1),
            },
        ));
        if self.sizes.screw.is_some() {
            rows.push(row(
                FIT,
                FieldValue::Choice {
                    options: FITS,
                    selected: self.sizes.fit as usize,
                },
            ));
            if self.sizes.tapping().is_some() {
                rows.push(row(TAPPED, FieldValue::Bool(self.sizes.tapped)));
            }
            if self.sizes.screw().is_some_and(|s| s.counterbore.is_some()) {
                rows.push(row(HEAD, FieldValue::Bool(self.sizes.head)));
            }
        } else {
            rows.push(row(DIAMETER, FieldValue::Length(self.sizes.diameter)));
        }
        rows.push(row(BLIND, FieldValue::Bool(self.sizes.depth.is_some())));
        if self.sizes.depth.is_some() {
            rows.push(row(DEPTH, FieldValue::Length(self.depth)));
        }
        if n > 0 {
            rows.push(row(
                PARTS,
                FieldValue::Table {
                    rows: self.lines.len(),
                    selected: self.chosen,
                },
            ));
        }
        rows.extend(self.note().map(|key| row(NOTE, FieldValue::Info(key))));
        rows.push(more_heading());
        rows.push(row(FILES, FieldValue::Bool(self.files)));
        rows
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        match (key, value) {
            (ON, FieldValue::Slot { filled: None, .. }) => self.places.clear(),
            (SCREW, FieldValue::Choice { selected, .. }) => {
                self.sizes.screw = selected.checked_sub(1);
            }
            (FIT, FieldValue::Choice { selected, .. }) => {
                self.sizes.fit = Fit::ALL.get(selected).copied().unwrap_or(Fit::Normal);
            }
            (DIAMETER, FieldValue::Length(v)) => self.sizes.diameter = v,
            (TAPPED, FieldValue::Bool(b)) => self.sizes.tapped = b,
            (HEAD, FieldValue::Bool(b)) => self.sizes.head = b,
            (BLIND, FieldValue::Bool(b)) => self.sizes.depth = b.then_some(self.depth),
            (DEPTH, FieldValue::Length(v)) => {
                self.depth = v;
                self.sizes.depth = Some(v);
            }
            (FILES, FieldValue::Bool(b)) => self.files = b,
            _ => {}
        }
    }

    fn press(&mut self, _cx: &mut Cx, key: &str) -> Result<Flow, &'static str> {
        if key == TURN {
            for p in &mut self.places {
                if let Some(end) = p.end {
                    p.end = Some(p.at);
                    p.at = end;
                }
            }
            self.dir = -self.dir;
        }
        Ok(Flow::Continue)
    }

    fn sheet(&self, _key: &str) -> Sheet {
        let words = WORDS.map(|k| tr(self.lang, k).to_owned());
        let on = self.lines.iter().filter(|l| l.on).count();
        let mut k = 0;
        let mut rows = Vec::new();
        for l in &self.lines {
            let size = l.own.unwrap_or_else(|| self.sizes.of(k, on));
            k += usize::from(l.on);
            let way = match l.span {
                Some([a, b]) => format!("{} - {}", self.mm(a.max(0.0)), self.mm(b)),
                None => tr(self.lang, "pcut_not_met").to_owned(),
            };
            rows.push(SheetRow::of(vec![
                Cell::text(&l.name),
                Cell::chosen(words[usize::from(!l.on)].clone(), words.clone(), true),
                match l.on {
                    true => Cell::typed(self.mm(size), true),
                    false => Cell::text(""),
                },
                Cell::text(way),
            ]));
        }
        Sheet {
            columns: COLUMNS.map(|c| tr(self.lang, c).to_owned()).into(),
            rows,
        }
    }

    fn takes_number(&self, key: &str, cell: Option<(usize, usize)>) -> bool {
        key == PARTS && cell.is_some_and(|c| c.1 == 2)
    }

    fn set_cell(
        &mut self,
        _cx: &mut Cx,
        _key: &str,
        (at, column): (usize, usize),
        text: &str,
    ) -> Result<(), &'static str> {
        let words = WORDS.map(|k| tr(self.lang, k));
        let format = &self.format;
        let Some(l) = self.lines.get_mut(at) else {
            return Ok(());
        };
        match column {
            1 => {
                let yes = [words[0], WORDS[0], "yes"].contains(&text.trim());
                let no = [words[1], WORDS[1], "no"].contains(&text.trim());
                if yes == no {
                    return Err("err_pcut_yes_no");
                }
                (l.on, l.said) = (yes, true);
            }
            2 if text.trim().is_empty() => l.own = None,
            2 => {
                let v = format.parse_quantity(Q::Length, &text.trim().replace(',', "."));
                let v = v.map_err(|_| "err_pcut_size")?;
                if !(v.is_finite() && v > SAME) {
                    return Err("err_pcut_size");
                }
                l.own = Some(v);
            }
            _ => {}
        }
        Ok(())
    }

    fn select_row(&mut self, _cx: &mut Cx, key: &str, row: Option<usize>) {
        if key == PARTS {
            self.chosen = row.filter(|i| *i < self.lines.len());
        }
    }

    fn row_help(&self, key: &str, lang: Lang) -> String {
        let help = match key {
            PARTS => "f_pcut_parts_help",
            FILES => "f_pcut_files_help",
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

    fn preview(&self, _cx: &Cx) -> Option<Mesh> {
        let drilled = self.lines.iter().filter(|l| l.on);
        let end = drilled.filter_map(|l| l.span).map(|s| s[1]);
        let end = end.reduce(f64::max)?;
        let r = 0.5 * self.sizes.clear();
        let mut all = Mesh::default();
        for p in &self.places {
            let one = tool_mesh(p.at, self.dir, r, [-1.0, end + 1.0], None);
            add_moved(&mut all, &one, &Transform::identity());
        }
        Some(all)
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
                let cut = p.cuts.iter_mut().find(|c| c.id == id);
                let cut = cut.ok_or("err_pcut_gone")?;
                let (name, extra) = (cut.name.clone(), std::mem::take(&mut cut.extra));
                *cut = ProductCut {
                    name,
                    extra,
                    ..made
                };
                id
            }
            None => p.add_cut(made),
        };
        cx.selection = vec![SelItem::Feature(constraint_item(id))];
        if self.files {
            cx.constraints.cut_into_files = Some(id);
        }
        Ok(Flow::Finish)
    }
}
