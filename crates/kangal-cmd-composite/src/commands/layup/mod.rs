// SPDX-License-Identifier: AGPL-3.0-or-later
//! Layup: plies of composite material on a surface, in one dialog: the
//! surface and the direction, the plies one by one or by zones, the rules they
//! break, and the materials (docs/design/composites.md, "In a part").
//!
//! The rows are in [`dialog`], those that few layups need in [`depth`]; here is
//! what they stand for.

mod depth;
mod dialog;
pub mod materials;
mod numbers;
mod plies;
mod solid;
mod wide;
mod zone_table;

use super::feature::Outcome;
use super::own_body;
use super::with_body::with_body;
use super::words;
use crate::body::{Body, Failure};
use crate::command::{Cx, Overlay, Pick, SelItem};
use crate::doc::{FeatureId, Reference};
use crate::i18n::Lang;
use crate::layup::{cells_of, resolve, Laid, Layup, OutOf, PlyRow, ZoneRow};
use crate::units::NumberFormat;
use kangal_composite::Stack;
use kangal_kernel::brep::Solid;
use kangal_kernel::geom::Mesh;
use kangal_kernel::tess::preview_mesh;
use kangal_layup::zones::Ends;
use std::sync::Arc;

/// The box the next pick fills.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Active {
    #[default]
    Surface,
    Direction,
    /// Of the chosen ply or zone.
    Contour,
    /// Along which the chosen ply is cut.
    Cut,
    /// The body that is filled.
    Solid,
    /// Around the fields without ends and seams.
    Keep,
    /// The curves of the net in one of its two directions.
    Net(usize),
}

/// What the values made, and from what.
struct Computed {
    data: Layup,
    input: Option<Arc<Body>>,
    outcome: Outcome<Mesh>,
    solid: Option<Solid>,
    laid: Option<Laid>,
}

/// The dialog of a new layup, or of one that is changed.
#[derive(Default)]
pub struct LayupCommand {
    editing: Option<FeatureId>,
    /// Plies and zones both; which of them count says `by_zones`.
    data: Layup,
    by_zones: bool,
    /// The plies follow from a solid, by `out_of`.
    by_solid: bool,
    out_of: OutOf,
    /// Zones with the plies told in the table.
    by_table: bool,
    /// The chosen row of the table of plies.
    ply: Option<usize>,
    /// Numbers of layers as they were typed; empty: those of the laminate.
    counts: String,
    /// From one step of the stairs to the next, mm; 0: the usual one.
    stair: f64,
    /// How pieces meet: edge to edge, overlapping, with a gap.
    joint: usize,
    /// The chosen row of the plies or zones.
    row: Option<usize>,
    /// The chosen row of the materials: new plies are made of it.
    material: usize,
    /// The layers of the material library, and the chosen one.
    library: Vec<String>,
    from: usize,
    active: Active,
    /// What the boxes show, as of the last update.
    filled: [Option<Pick>; 8],
    refused: Option<Failure>,
    computed: Option<Computed>,
    /// Size and broken rules.
    said: [String; 2],
    /// Of the fields kept free and of the seams for the roll.
    told: [String; 2],
    /// What came of the last proposal of cuts, a text key.
    advice: Option<&'static str>,
    /// The chosen rows of the turns of 0 degrees and of the named stacks.
    turn: Option<usize>,
    stack: Option<usize>,
    /// What an opened file left without its curves.
    opened: Vec<String>,
    lang: Lang,
    format: NumberFormat,
}

impl LayupCommand {
    pub fn edit(id: FeatureId, mut data: Layup) -> Self {
        let out_of = data.out_of.take();
        LayupCommand {
            editing: Some(id),
            by_zones: !data.zones.is_empty() && out_of.is_none(),
            by_table: !data.table.is_empty() && out_of.is_none(),
            by_solid: out_of.is_some(),
            out_of: out_of.unwrap_or_default(),
            joint: match data.joint {
                j if j > 0.0 => 1,
                j if j < 0.0 => 2,
                _ => 0,
            },
            data,
            ..LayupCommand::default()
        }
    }

    /// What OK writes: the zones only while they count.
    fn made(&self) -> Layup {
        let mut out = self.data.clone();
        if !self.by_zones {
            out.zones.clear();
            out.table.clear();
            out.borders.clear();
            out.net = Default::default();
        }
        if !self.by_table {
            out.table.clear();
        }
        out.out_of = self.by_solid.then(|| self.out_of.clone());
        out
    }

    fn outcome(&self) -> &Outcome<Mesh> {
        const NONE: &Outcome<Mesh> = &Outcome::Missing("");
        self.computed.as_ref().map_or(NONE, |c| &c.outcome)
    }

    fn note(&self) -> Option<&Failure> {
        self.refused.as_ref().or(self.outcome().failure())
    }

    /// What is still missing: an empty box is no error while the dialog is
    /// open.
    fn check(&self) -> Result<(), &'static str> {
        if self.data.surface.is_none() {
            return Err("err_layup_no_surface");
        }
        if self.data.direction.is_none() {
            return Err("err_layup_no_direction");
        }
        if self.by_solid {
            return match self.out_of.solid {
                None => Err("err_layup_no_solid"),
                Some(_) if self.out_of.laminate.trim().is_empty() => Err("err_layup_no_layers"),
                Some(_) => Ok(()),
            };
        }
        let none = match (self.by_zones, self.by_table) {
            (true, true) => self.data.zones.is_empty() || self.data.table.is_empty(),
            (true, false) => self.data.zones.is_empty(),
            (false, _) => self.data.plies.is_empty(),
        };
        if none {
            return Err("err_layup_no_plies");
        }
        Ok(())
    }

    /// Brings the result up to date; the kernel runs only when something
    /// changed.
    fn update(&mut self, cx: &Cx) {
        let input = cx.build.input(&cx.doc, self.editing);
        let data = self.made();
        let same = self.computed.as_ref().is_some_and(|c| {
            let same_body = match (&c.input, &input) {
                (Some(a), Some(b)) => Arc::ptr_eq(a, b),
                (None, None) => true,
                _ => false,
            };
            c.data == data && same_body
        });
        if same || kangal_kernel::interrupt::stopped() {
            return;
        }
        let (mut solid, mut laid) = (None, None);
        let outcome = match self.check() {
            Err(key) => Outcome::Missing(key),
            Ok(()) => Outcome::of(with_body(cx, self.editing, &data, input.as_deref()).map(
                |(l, body)| {
                    laid = Some(l);
                    let mesh = preview_mesh(&body.solid);
                    solid = Some(body.solid);
                    mesh
                },
            )),
        };
        // Stopped: the last result stays until it is made again.
        if kangal_kernel::interrupt::stopped() {
            return;
        }
        self.computed = Some(Computed {
            data,
            input,
            outcome,
            solid,
            laid,
        });
    }

    /// The contour of the chosen ply or zone.
    fn contour(&mut self) -> Option<&mut Option<Reference>> {
        let row = self.row.filter(|_| !self.by_solid)?;
        match self.by_zones {
            true => self.data.zones.get_mut(row).map(|z| &mut z.contour),
            false => self.data.plies.get_mut(row).map(|p| &mut p.contour),
        }
    }

    /// The box the next pick goes into.
    fn slot(&mut self) -> Option<&mut Option<Reference>> {
        match self.active {
            Active::Surface => Some(&mut self.data.surface),
            Active::Direction => Some(&mut self.data.direction),
            Active::Contour => self.contour(),
            Active::Cut => self.chosen_ply().map(|p| &mut p.cut),
            // A body, not a reference: `take_body`.
            Active::Solid => None,
            Active::Keep => Some(&mut self.data.keep_free),
            Active::Net(k) => self.data.net.curves.get_mut(k),
        }
    }

    /// The chosen zone.
    fn zone(&mut self) -> Option<&mut ZoneRow> {
        let row = self.row.filter(|_| self.by_zones)?;
        self.data.zones.get_mut(row)
    }

    /// Zones from the cells of the net, all with the laminate of the chosen
    /// zone.
    fn take_cells(&mut self, cx: &Cx) -> Result<(), Failure> {
        let body_of = |f: FeatureId| cx.build.body(cx.build.home(f));
        let cells = cells_of(&cx.doc, &cx.build, &self.data, &body_of)?;
        let old = self.data.zones.get(self.row.unwrap_or(0));
        let laminate = old.map_or_else(String::new, |z| z.laminate.clone());
        self.data.cells_into_zones(&cells, &laminate);
        if self.by_table {
            // One that cannot be read leaves an empty table.
            let _ = self.data.fill_table();
        }
        self.ply = None;
        self.choose_none();
        Ok(())
    }

    fn chosen_ply(&mut self) -> Option<&mut PlyRow> {
        let row = self.row.filter(|_| !self.by_zones && !self.by_solid)?;
        self.data.plies.get_mut(row)
    }

    /// Finds straight cuts with which the cloth of the chosen ply does not
    /// lock. It is asked of the ply without the cuts it has.
    fn propose(&mut self, cx: &Cx) -> Result<(), Failure> {
        let Some(row) = self.row.filter(|_| !self.by_zones && !self.by_solid) else {
            return Ok(());
        };
        self.check()?;
        let mut data = self.made();
        (data.plies[row].cut, data.plies[row].cut_angles) = (None, Vec::new());
        let body_of = |f: FeatureId| cx.build.body(cx.build.home(f));
        let me = self.editing.unwrap_or(FeatureId(0));
        let laid = resolve(&cx.doc, &cx.build, &data, me, &body_of)?;
        let found = laid.propose_cuts(row).map_err(|e| Failure {
            key: "err_layup",
            detail: Some(crate::body::Detail::raw(e.to_string())),
        })?;
        self.advice = Some(match &found {
            Some(none) if none.is_empty() => "layup_needs_no_cut",
            Some(_) => "layup_cuts_help",
            None => "layup_no_cut_helps",
        });
        if let Some(angles) = found.filter(|a| !a.is_empty()) {
            let ply = &mut self.data.plies[row];
            (ply.cut, ply.cut_angles) = (None, angles);
        }
        Ok(())
    }

    /// Into the active box, or out of it when it is there already. After the
    /// surface comes the direction.
    fn pick_item(&mut self, cx: &Cx, item: &SelItem) {
        if self.active == Active::Solid {
            return self.take_body(cx, item);
        }
        let picked = match self.active {
            Active::Direction if !self.data.follow => crate::transformation::reference_of(item),
            _ => crate::cutting::whole(cx, item),
        };
        let (Some(new), active) = (picked, self.active) else {
            return;
        };
        let Some(slot) = self.slot() else {
            // Told, or a script believes that its contour was taken.
            self.refused = Some("err_layup_no_row".into());
            return;
        };
        let out = slot.as_ref() == Some(&new);
        *slot = (!out).then_some(new);
        // A contour takes the place of a rule.
        if active == Active::Contour && !out {
            if let Some(rule) = self.rule() {
                *rule = None;
            }
            if let Some(zone) = self.zone() {
                zone.cell = None;
            }
        }
        if active == Active::Surface && !out && self.data.direction.is_none() {
            self.active = Active::Direction;
        }
        let next = self.by_solid && self.out_of.solid.is_none();
        if active == Active::Direction && !out && next {
            self.active = Active::Solid;
        }
    }

    /// Does the layup take something that is made from its own plies? Error: from
    /// the layup itself.
    ///
    /// Decision: asked before the plies are looked at: they would only say that
    /// such a contour lies off the surface. The session names the ring after
    /// the commit and takes the commit back.
    fn waits_for_itself(&self, cx: &Cx) -> Result<bool, &'static str> {
        let Some(me) = self.editing else {
            return Ok(false);
        };
        let data = self.made();
        if data.references().any(|f| f == me) {
            return Err("err_ref_later");
        }
        // A ring that was there before is not told again by the session.
        let old = cx.doc.order().cyclic.contains(&me);
        Ok(!old && data.references().any(|f| cx.doc.is_downstream(f, me)))
    }

    /// The body an item stands for is filled; the one the plies go into cannot
    /// be.
    fn take_body(&mut self, cx: &Cx, item: &SelItem) {
        let Some(body) = cx.body_of_item(item) else {
            return;
        };
        if own_body::body(cx, self.editing) == Some(body) {
            self.refused = Some("err_layup_own_body".into());
            return;
        }
        let out = self.out_of.solid == Some(body);
        self.out_of.solid = (!out).then_some(body);
    }

    fn laid(&self) -> Option<&Laid> {
        self.computed.as_ref()?.laid.as_ref()
    }

    /// What to look at in the plies of a solid.
    fn findings(&self) -> String {
        let told = self.laid().and_then(|l| l.source.as_ref());
        told.map_or_else(String::new, |s| {
            solid::findings(
                &self.out_of,
                &s.told,
                self.data.slope,
                &self.format,
                self.lang,
            )
        })
    }

    /// The rows the chosen one is among.
    fn count(&self) -> usize {
        if self.by_solid {
            return self.laid().map_or(0, |l| l.plies.len());
        }
        match self.by_zones {
            true => self.data.zones.len(),
            false => self.data.plies.len(),
        }
    }

    /// The laminate that is looked at: of all plies, or of the chosen zone.
    fn shown(&self) -> Stack {
        let at = self.row.unwrap_or(0);
        match (self.by_zones, self.data.zones.get(at)) {
            // The table of the plies says more.
            _ if self.by_solid => Stack::default(),
            (false, _) => self.data.stack(),
            (true, Some(_)) if self.by_table => self.data.laminate_of(at),
            (true, Some(z)) => {
                Stack::read_with(&z.laminate, 0, &self.data.stacks).unwrap_or_default()
            }
            (true, None) => Stack::default(),
        }
    }

    /// What ends at the borders of the zones, as last computed.
    fn ends(&self) -> &[Ends] {
        let laid = self.computed.as_ref().and_then(|c| c.laid.as_ref());
        laid.map_or(&[], |l| &l.ends)
    }

    /// Of the fields kept free and of the seams, once the plies are laid.
    fn tell(&mut self, cx: &Cx) {
        let laid = self.computed.as_ref().and_then(|c| c.laid.as_ref());
        let reading = cx.options.reading_format();
        self.told = Default::default();
        let Some(laid) = laid else {
            return;
        };
        if self.data.keep_free.is_some() {
            self.told[0] = wide::in_fields(laid, &reading, self.lang);
        }
        if let Some(rules) = &self.data.seams {
            self.told[1] = wide::seams(laid, rules.apart, &reading, self.lang);
        }
    }

    /// Plies over the whole surface in place of those that are there; the
    /// zones wait as they are.
    fn replace_plies(&mut self, stack: Stack) {
        self.data.plies.clear();
        for layer in stack.layers {
            self.data.add(layer.material, layer.angle);
        }
        self.choose_none();
    }

    fn choose_none(&mut self) {
        (self.row, self.advice) = (None, None);
        if matches!(self.active, Active::Contour | Active::Cut) {
            self.active = Active::Surface;
        }
    }

    /// Puts the typed numbers of layers into an order that keeps the rules:
    /// all plies, or the laminate of the chosen zone.
    fn find_order(&mut self) -> Result<(), Failure> {
        let text = match self.counts.is_empty() {
            true => numbers::written(&self.shown()),
            false => self.counts.clone(),
        };
        // The laminate of a zone is of the first material unless it says so.
        let material = if self.by_zones { 0 } else { self.material };
        let counts = numbers::read(&text, material)?;
        let stack = numbers::order(&counts, &self.data.materials, self.lang)?;
        self.counts.clear();
        match self.by_zones {
            true => {
                let at = self.row.unwrap_or(0);
                if let Some(zone) = self.data.zones.get_mut(at) {
                    zone.laminate = stack.written(0);
                }
            }
            false => self.replace_plies(stack),
        }
        Ok(())
    }

    /// Goes from plies to zones, from zones to their table, to those of a solid
    /// and back. Table and
    /// laminates are one laminate: what was changed last goes along.
    fn go_by(&mut self, way: usize) {
        let (zones, table, solid) = (way == 1 || way == 2, way == 2, way == 3);
        // What was written for plies is a good start for the order.
        if solid && self.out_of.laminate.is_empty() && !self.data.plies.is_empty() {
            self.out_of.laminate = self.data.stack().written(0);
        }
        if zones && self.data.zones.is_empty() {
            plies::add_zone(&mut self.data);
        }
        if table && !self.by_table {
            // A laminate that cannot be read leaves an empty table.
            let _ = self.data.fill_table();
        }
        if self.by_table && !table {
            self.data.table_into_zones();
        }
        if (zones, solid) != (self.by_zones, self.by_solid) {
            self.choose_none();
            let set = self.data.surface.is_some() && self.data.direction.is_some();
            if solid && set && self.out_of.solid.is_none() {
                self.active = Active::Solid;
            } else if !solid && self.active == Active::Solid {
                self.active = Active::Surface;
            }
        }
        self.by_solid = solid;
        self.counts.clear();
        (self.by_zones, self.by_table, self.ply) = (zones, table, None);
    }

    fn say(&mut self, cx: &Cx) {
        self.lang = cx.options.language;
        self.format = cx.options.number_format();
        self.library = materials::of_library(&cx.library);
        let stack = self.shown();
        self.said = match stack.layers.is_empty() {
            true => Default::default(),
            false => {
                let reading = cx.options.reading_format();
                words::both(&stack, &self.data.materials, &reading, self.lang)
            }
        };
    }

    /// The edges of the chosen ply and of its pieces, and the direction in the middle.
    fn drawn(&self) -> Overlay {
        let mut out = Overlay::default();
        let Some(laid) = self.computed.as_ref().and_then(|c| c.laid.as_ref()) else {
            return out;
        };
        let chosen = self.row.filter(|_| !self.by_zones);
        let pieces = chosen.and_then(|n| laid.pieces.get(n));
        let sides = pieces.into_iter().flatten().flat_map(|p| &p.loops);
        for side in sides.flat_map(|l| &l.sides) {
            out.curves
                .extend(side.points.windows(2).map(|w| [w[0], w[1]]));
        }
        // The fields that are kept free, and where the plies are divided.
        for field in &laid.kept {
            let points = field.loops.iter().flat_map(|l| &l.sides);
            let lines = points.flat_map(|s| s.points.windows(2).map(|w| [w[0], w[1]]));
            out.coloured.extend(lines.map(|l| (l, [214, 39, 40])));
        }
        if let Some((at, along)) = super::chosen::zero(laid) {
            out.lines.push([at, along]);
            out.labels.push((along, "0°".into()));
        }
        out
    }
}
