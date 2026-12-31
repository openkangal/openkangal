// SPDX-License-Identifier: AGPL-3.0-or-later
//! Bodies (docs/design/analysis-bodies.md, "Bodies"): which solids take
//! part in the analysis, with which material and element size. Several can
//! be marked, in the list or in the view, and set at once. Everything is
//! changed on a copy of the analysis until OK.

use super::analysis_marks::Marks;
use super::analysis_setup::{write, NO_ANALYSIS};
use super::analysis_values::{quantity_of, LOCKED_STRESS as STRESS};
use super::flaw_rows::FlawRows;
use super::material_axes::{self, Offered};
use super::place_rows::{PlaceRows, BAD};
use crate::analysis::{AnalysedBody, Analysis, ItemId, OwnMaterial};
use crate::analysis_bodies::{has_directions, material_of_body, mesh_of_body, own_material};
use crate::analysis_case::proposed_size;
use crate::analysis_state::{current_mesh, current_or_blank};
use crate::command::{
    more_heading, Command, Cx, Field, FieldValue, Flow, ListRow, Overlay, Request, SelFilter,
    SelItem,
};
use crate::commands::material::MaterialList;
use crate::i18n::{tr, Lang};
use crate::material::Material;
use crate::units::{NumberFormat, Quantity};
use glam::DVec3;

const LIST: &str = "f_ana_bodies";
const ALL: &str = "f_ana_mark_all";
const ON: &str = "f_ana_body_on";
const OWN_SIZE: &str = "f_ana_body_own_size";
const SIZE: &str = "f_ana_body_size";
const OWN_MESH: &str = "f_ana_body_own_mesh";
const LOCKED: &str = "f_ana_locked";

pub struct Bodies {
    draft: Analysis,
    marks: Marks,
    materials: MaterialList,
    /// The element size proposed for the first marked body, mm.
    proposed: f64,
    /// What the axes of the material can be counted from; none when the
    /// material of the first marked body is alike in every direction.
    axes: Option<Offered>,
    /// How the stiffness of the first marked body differs from place to place.
    stiffer: PlaceRows,
    /// How holes are looked for in a scan of the first marked body.
    flaws: FlawRows,
    /// The bodies the view holds, for its highlight.
    held: Vec<SelItem>,
    format: NumberFormat,
}

impl Bodies {
    pub fn new(cx: &Cx) -> Self {
        Bodies {
            draft: Analysis::new(),
            marks: Marks::default(),
            materials: MaterialList::new(cx, None, "ana_material_of_part"),
            proposed: 1.0,
            axes: None,
            stiffer: PlaceRows::of(None, Quantity::Real),
            flaws: FlawRows::default(),
            held: Vec::new(),
            format: cx.options.reading_format(),
        }
    }

    fn marked(&self) -> impl Iterator<Item = &AnalysedBody> {
        (self.marks.marked().iter()).filter_map(|id| self.draft.body(*id))
    }

    fn change(&mut self, f: impl Fn(&mut AnalysedBody)) {
        for id in self.marks.marked().to_vec() {
            if let Some(b) = self.draft.body_mut(id) {
                f(b);
            }
        }
    }

    /// A row: name, material and size, or why it takes no part.
    fn row(&self, cx: &Cx, b: &AnalysedBody) -> String {
        let lang = cx.options.language;
        let study = current_or_blank(&self.draft, &cx.analysis);
        let source = cx.analysis.source.as_ref();
        let solid = source.and_then(|s| s.solid(Some(b.shown())));
        let (Some(source), Some(solid)) = (source, solid) else {
            return format!("{} : {}", b.name, tr(lang, "ana_body_gone"));
        };
        if !b.on {
            return format!("{} : {}", b.name, tr(lang, "ana_left_out"));
        }
        let material = material_of_body(&self.draft, &study, source, b);
        let material =
            material.map_or_else(|| tr(lang, "ana_no_material").into(), |m| m.name.clone());
        let mesh = mesh_of_body(&self.draft, &study, b);
        let size = mesh.size.unwrap_or_else(|| proposed_size(solid));
        let size = self.format.result(Quantity::Length, size);
        format!("{} : {material}, {size}", b.name)
    }

    /// Brings the rows, the material shown and the highlight up to date with
    /// the draft and the marks.
    fn follow(&mut self, cx: &Cx, marks_changed: bool) {
        let rows = self.draft.bodies.iter();
        let rows: Vec<(ItemId, String)> = rows.map(|b| (b.id, self.row(cx, b))).collect();
        self.marks.set_rows(rows);
        self.held = (self.marked())
            .map(|b| SelItem::Feature(b.shown()))
            .collect();
        self.axes = self.offered(cx);
        if !marks_changed {
            return;
        }
        let first = self.marked().next();
        let solid = first.and_then(|b| cx.analysis.source.as_ref()?.solid(Some(b.shown())));
        let proposed = solid.map_or(1.0, proposed_size);
        let own = first.and_then(|b| own_material(&self.draft, b)).cloned();
        let stiffer = first.and_then(|b| b.stiffer.as_ref());
        let stiffer = PlaceRows::of(stiffer, Quantity::Real);
        let flaws = FlawRows::of(cx, first.and_then(|b| b.flaws.as_ref()));
        self.stiffer = stiffer;
        self.flaws = flaws;
        self.proposed = proposed;
        self.materials = MaterialList::new(cx, own.as_ref(), "ana_material_of_part");
        self.materials.show_at(self.draft.temperature);
        if own.is_none() {
            self.materials.choose_none();
        }
    }

    /// The axes to choose from for the first marked body, when its material
    /// has directions.
    fn offered(&self, cx: &Cx) -> Option<Offered> {
        let source = cx.analysis.source.as_ref()?;
        let first = self.marked().next()?;
        let study = current_or_blank(&self.draft, &cx.analysis);
        material_of_body(&self.draft, &study, source, first).filter(|m| has_directions(m))?;
        let solid = source.solid(Some(first.shown()));
        Some(Offered::of(Some(source), solid, cx.options.language))
    }

    /// Gives the marked bodies `material`; bodies with the same one share
    /// it.
    fn give(&mut self, material: Option<Material>) {
        let id = material.map(|m| {
            let same = self.draft.materials.iter().find(|o| o.material == m);
            match same.map(|o| o.id) {
                Some(id) => id,
                None => {
                    let id = self.draft.new_id();
                    self.draft.materials.push(OwnMaterial { id, material: m });
                    id
                }
            }
        });
        self.change(|b| b.material = id);
    }

    /// Gives the marked bodies the stiffness of the rows.
    fn give_stiffness(&mut self) {
        let own = self.stiffer.own().cloned();
        self.change(|b| b.stiffer.clone_from(&own));
    }

    /// Gives the marked bodies one mesh of their own, a copy of the study's
    /// to change with Mesh, or takes it away.
    fn own_mesh(&mut self, cx: &Cx, own: bool) {
        let id = own.then(|| {
            let mut mesh = current_mesh(&self.draft, &cx.analysis).clone();
            (mesh.id, mesh.name) = self.draft.name_new("Tetrahedron Mesh");
            mesh.local_sizes.clear();
            let id = mesh.id;
            self.draft.meshes.push(mesh);
            id
        });
        self.change(|b| b.mesh = id);
    }
}

impl Command for Bodies {
    fn id(&self) -> &'static str {
        "ana_bodies"
    }

    fn prompt(&self) -> &'static str {
        match self.marks.marked().is_empty() {
            true => "prompt_ana_bodies",
            false => "prompt_ana_bodies_set",
        }
    }

    fn request(&self) -> Request {
        Request {
            pick: Some(SelFilter::Body),
            point: false,
            dialog: true,
        }
    }

    fn begin(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        self.draft = cx.doc.analysis().ok_or(NO_ANALYSIS)?.clone();
        let source = cx.analysis.source.as_ref().ok_or("err_ana_no_part")?;
        // A single body opens too: only here it gets axes of its material, small
        // holes or a stress of its own.
        source.list_every_body(&mut self.draft);
        if self.draft.bodies.is_empty() {
            return Err("err_ana_no_body");
        }
        self.follow(cx, false);
        let edited = std::mem::take(&mut cx.analysis.edit_all);
        self.marks.mark_only(&edited);
        self.follow(cx, true);
        Ok(Flow::Continue)
    }

    fn fields(&self) -> Vec<Field> {
        let mut out = vec![
            Field {
                key: LIST,
                value: self.marks.field(),
            },
            Field {
                key: ALL,
                value: FieldValue::Button { enabled: true },
            },
        ];
        let Some(first) = self.marked().next() else {
            return out;
        };
        out.push(Field {
            key: ON,
            value: FieldValue::Bool(first.on),
        });
        if !first.on {
            return out;
        }
        self.materials.push_fields(&mut out);
        if let Some(axes) = &self.axes {
            axes.push_rows(first.grain, &mut out);
        }
        out.push(Field {
            key: OWN_SIZE,
            value: FieldValue::Bool(first.size.is_some()),
        });
        if let Some(size) = first.size {
            out.push(Field {
                key: SIZE,
                value: FieldValue::Length(size),
            });
        }
        out.push(more_heading());
        out.push(Field {
            key: OWN_MESH,
            value: FieldValue::Bool(first.mesh.is_some()),
        });
        self.stiffer.push_rows(&mut out);
        out.push(Field {
            key: LOCKED,
            value: FieldValue::Bool(first.locked.is_some()),
        });
        for (v, key) in first.locked.into_iter().flatten().zip(STRESS) {
            out.push(Field {
                key,
                value: FieldValue::Number(v),
            });
        }
        self.flaws.push_rows(first.flaws.as_ref(), &mut out);
        out
    }

    fn refined(&self) -> bool {
        self.marked().any(|b| b.mesh.is_some() || b.has_own_state())
    }

    fn rows(&self, key: &str) -> Vec<ListRow> {
        match key {
            LIST => self.marks.list(),
            _ if FlawRows::is_list(key) => self.flaws.list(),
            _ => {
                let grain = self.marked().next().and_then(|b| b.grain);
                match self.axes.as_ref().and_then(|a| a.list(key, grain)) {
                    Some(names) => names.into_iter().map(ListRow::plain).collect(),
                    None => self.materials.list_rows(key),
                }
            }
        }
    }

    fn text(&self, key: &str, lang: Lang) -> String {
        let first = self.marked().next().and_then(|b| b.flaws.as_ref());
        let own = self.flaws.text(key, first, lang);
        let own = own.or_else(|| self.stiffer.text(key));
        own.unwrap_or_else(|| self.materials.text(key))
    }

    fn field_quantity(&self, key: &str) -> Option<Quantity> {
        quantity_of(key)
    }

    fn live_text(&self, key: &str) -> bool {
        key == "f_mat_search"
    }

    fn set_text(&mut self, cx: &mut Cx, key: &str, text: &str) -> Result<(), &'static str> {
        self.stiffer.set_text(key, text)?;
        if self.stiffer.text(key).is_some() {
            self.give_stiffness();
        }
        self.materials.set_text(&cx.library, key, text);
        Ok(())
    }

    fn list_sign(&self, key: &str, row: usize) -> Option<crate::command::RowSign> {
        (key == LIST).then(|| self.marks.sign(row)).flatten()
    }

    fn select_row(&mut self, cx: &mut Cx, key: &str, row: Option<usize>) {
        if key == LIST {
            self.marks.click(row);
            return self.follow(cx, true);
        }
        if FlawRows::is_list(key) {
            return self.flaws.choose(cx, row.unwrap_or(0));
        }
        if material_axes::is_of(key) {
            let grain = self.marked().next().and_then(|b| b.grain);
            if let (Some(axes), Some(row)) = (&self.axes, row) {
                let next = axes.select(key, row, grain);
                self.change(|b| b.grain = next);
            }
            return self.follow(cx, false);
        }
        self.materials.select_row(key, row);
        if let Some(chosen) = self.materials.row().map(|m| m.cloned()) {
            self.give(chosen);
            self.follow(cx, false);
        }
    }

    fn set_field_in(&mut self, cx: &mut Cx, key: &str, value: FieldValue) {
        match (key, value) {
            (ON, FieldValue::Bool(on)) => self.change(|b| b.on = on),
            (OWN_SIZE, FieldValue::Bool(own)) => {
                let size = own.then_some(self.proposed);
                self.change(|b| b.size = size.map(|s| b.size.unwrap_or(s)));
            }
            (SIZE, FieldValue::Length(size)) if size > 0.0 => {
                self.change(|b| b.size = Some(size));
            }
            (OWN_MESH, FieldValue::Bool(own)) => self.own_mesh(cx, own),
            (LOCKED, FieldValue::Bool(on)) => {
                self.change(|b| b.locked = on.then_some(b.locked.unwrap_or_default()));
            }
            (key, FieldValue::Number(v)) if STRESS.contains(&key) => {
                let at = STRESS.iter().position(|k| *k == key).unwrap_or(0);
                self.change(|b| {
                    if let Some(stress) = b.locked.as_mut().filter(|_| v.is_finite()) {
                        stress[at] = v;
                    }
                });
            }
            (key, value) if self.stiffer.set(key, &value) => self.give_stiffness(),
            (key, value) if self.flaws.set(key, &value) => {
                if !self.flaws.is_on() {
                    self.change(|b| b.flaws = None);
                }
            }
            (key, value) if material_axes::is_of(key) => self.change(|b| {
                if let Some(grain) = &mut b.grain {
                    material_axes::set(grain, key, value);
                }
            }),
            _ => self.materials.set_family(&cx.library, key, &value),
        }
        self.follow(cx, false);
    }

    fn press(&mut self, cx: &mut Cx, key: &str) -> Result<Flow, &'static str> {
        if key == ALL {
            self.marks.toggle_all();
            self.follow(cx, true);
        } else if FlawRows::is_find(key) {
            // Each body has holes of its own.
            let first = self.marked().next().ok_or("err_ana_no_body")?;
            let (id, own) = (first.id, self.flaws.find(cx, first)?);
            if let Some(b) = self.draft.body_mut(id) {
                b.flaws = Some(own);
            }
            self.follow(cx, false);
        } else if self.materials.press(cx, key) {
            // The window opens in place of this dialog, which keeps what was
            // set in it.
            return self.ok(cx).inspect_err(|_| cx.follow_up = None);
        }
        Ok(Flow::Continue)
    }

    fn pick(&mut self, cx: &mut Cx, item: &SelItem) -> Flow {
        let shown = match item {
            SelItem::Feature(f) | SelItem::Sub { feature: f, .. } => cx.build.home(*f),
            _ => return Flow::Continue,
        };
        if let Some(id) = self.draft.body_shown(shown).map(|b| b.id) {
            self.marks.toggle(id);
            self.follow(cx, true);
        }
        Flow::Continue
    }

    /// Where the holes of the marked bodies are.
    fn overlay(&self) -> Overlay {
        let holes = self.marked().filter_map(|b| b.flaws.as_ref());
        Overlay {
            points: holes.flat_map(|h| h.middles()).map(DVec3::from).collect(),
            ..Overlay::default()
        }
    }

    fn held(&self) -> Vec<SelItem> {
        self.held.clone()
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        if !self.draft.bodies.iter().any(|b| b.on) {
            return Err("err_ana_no_body");
        }
        if !self.stiffer.fits() {
            return Err(BAD);
        }
        let mut next = self.draft.clone();
        next.drop_unused();
        if let Some(Some(m)) = self.materials.row() {
            cx.library.note_used(&m.name);
        }
        write(cx, next);
        Ok(Flow::Finish)
    }
}
