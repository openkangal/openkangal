// SPDX-License-Identifier: AGPL-3.0-or-later
//! Mould Halves (docs/design/mould-halves.md): the dialog with the body to be
//! moulded, the pull, the shrinkage, the line and the block. The preview shows
//! both halves; OK makes a body of each, the part stays.

use super::feature::{self, Outcome};
use crate::body::{Body, Failure};
use crate::command::{
    more_heading, Command, Cx, Field, FieldValue, Flow, Pick, Request, SelFilter, SelItem,
};
use crate::doc::{FeatureId, FeatureKind, Reference};
use crate::i18n::{tr, Lang};
use crate::mould_halves::{halves, MouldHalves, Volumes, Walls};
use crate::units::{NumberFormat, Quantity};
use kangal_kernel::geom::Mesh;
use kangal_kernel::tess::preview_mesh;
use std::sync::Arc;

const BODY: &str = "f_mould_body";
const PULL: &str = "f_mould_pull";
const FLIP: &str = "f_mould_flip";
const EACH: &str = "f_mould_each";
const SHRINK: &str = "f_mould_shrink";
const SHRINKS: [&str; 3] = ["f_mould_shrink_x", "f_mould_shrink_y", "f_mould_shrink_z"];
const FACTOR: &str = "f_mould_factor";
const WALLS: &str = "f_mould_walls";
const HEIGHT: &str = "f_mould_height";
const SURFACE: &str = "f_mould_surface";
const BLOCK: &str = "f_mould_block";
const SIDE: &str = "f_mould_side";
const ABOVE: &str = "f_mould_above";
const BELOW: &str = "f_mould_below";
const VOLUMES: &str = "f_mould_volumes";
const NOTE: &str = "f_mould_state";

const FACTORS: &[&str] = &["mould_divide", "mould_times"];
const WALL_KINDS: &[&str] = &[
    "mould_walls_core",
    "mould_walls_cavity",
    "mould_walls_height",
];
const BLOCKS: &[&str] = &["mould_block_box", "mould_block_round"];

/// The box the next pick fills.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Active {
    #[default]
    Body,
    Pull,
    Surface,
}

struct Computed {
    data: MouldHalves,
    /// The bodies it was worked out from.
    from: Vec<Option<Arc<Body>>>,
    outcome: Outcome<(Mesh, Volumes)>,
}

/// The Mould Halves dialog; also used to change them.
#[derive(Default)]
pub struct MouldHalvesCommand {
    editing: Option<FeatureId>,
    data: MouldHalves,
    /// The shrinkage is typed for each direction.
    each: bool,
    active: Active,
    shown: [Option<Pick>; 2],
    refused: Option<&'static str>,
    computed: Option<Computed>,
    format: NumberFormat,
}

impl MouldHalvesCommand {
    pub fn edit(id: FeatureId, data: &MouldHalves) -> Self {
        let [x, y, z] = data.shrinkage;
        MouldHalvesCommand {
            editing: Some(id),
            each: x != y || y != z,
            data: data.clone(),
            ..Self::default()
        }
    }

    pub fn show_selection(&self, cx: &mut Cx) {
        cx.selection = self.items();
    }

    fn items(&self) -> Vec<SelItem> {
        let refs = self.data.pull.iter().chain(&self.data.surface);
        let body = self.data.body.map(SelItem::Feature);
        body.into_iter()
            .chain(refs.filter_map(crate::transformation::item_of))
            .collect()
    }

    fn outcome(&self) -> &Outcome<(Mesh, Volumes)> {
        const NONE: &Outcome<(Mesh, Volumes)> = &Outcome::Missing("");
        self.computed.as_ref().map_or(NONE, |c| &c.outcome)
    }

    fn note(&self) -> Option<Failure> {
        let refused = self.refused.map(Failure::from);
        refused.or_else(|| self.outcome().failure().cloned())
    }

    /// Works the halves out again when something about them changed.
    fn update(&mut self, cx: &Cx) {
        let body_of = |f: FeatureId| cx.build.body(cx.build.home(f));
        let from: Vec<Option<Arc<Body>>> = self.data.references().map(body_of).collect();
        let same = |a: &Option<Arc<Body>>, b: &Option<Arc<Body>>| match (a, b) {
            (Some(a), Some(b)) => Arc::ptr_eq(a, b),
            (None, None) => true,
            _ => false,
        };
        let known = self.computed.as_ref().is_some_and(|c| {
            c.data == self.data
                && c.from.len() == from.len()
                && c.from.iter().zip(&from).all(|(a, b)| same(a, b))
        });
        if known || kangal_kernel::interrupt::stopped() {
            return;
        }
        let later = |me| self.data.references().any(|f| cx.doc.is_downstream(f, me));
        let outcome = if self.data.body.is_none() {
            Outcome::Missing("err_mould_no_body")
        } else if self.editing.is_some_and(later) {
            Outcome::Failed("err_ref_later".into())
        } else {
            let made = halves(&cx.doc, &cx.build, &self.data, self.editing, &body_of);
            Outcome::of(made).map(|h| {
                let mut mesh = preview_mesh(&h.core.solid);
                mesh.join(preview_mesh(&h.cavity.solid));
                (mesh, h.volumes)
            })
        };
        // Stopped: the last one stays until it is made again.
        if kangal_kernel::interrupt::stopped() {
            return;
        }
        self.computed = Some(Computed {
            data: self.data.clone(),
            from,
            outcome,
        });
    }

    fn take(&mut self, cx: &Cx, item: &SelItem) -> Result<(), &'static str> {
        // The same thing clicked again leaves its box.
        let toggle = |now: &mut Option<Reference>, r: Reference| {
            *now = (now.as_ref() != Some(&r)).then_some(r);
        };
        match self.active {
            Active::Body => {
                self.data.body = Some(cx.body_of_item(item).ok_or("err_mould_no_body")?);
            }
            Active::Pull => {
                let suits = crate::transformation::item_geometry(cx, item)
                    .is_some_and(|g| g.suits(SelFilter::Direction));
                let r = crate::transformation::reference_of(item).filter(|_| suits);
                toggle(&mut self.data.pull, r.ok_or("err_ref_not_direction")?);
            }
            Active::Surface => {
                let r = crate::cutting::whole(cx, item).ok_or("err_mould_surface_short")?;
                toggle(&mut self.data.surface, r);
            }
        }
        Ok(())
    }
}

fn row(key: &'static str, value: FieldValue) -> Field {
    Field { key, value }
}

impl Command for MouldHalvesCommand {
    fn id(&self) -> &'static str {
        "mould_halves"
    }

    fn prompt(&self) -> &'static str {
        match self.active {
            Active::Body => "prompt_mould_halves",
            Active::Pull => "prompt_mould_pull",
            Active::Surface => "prompt_mould_surface",
        }
    }

    fn editing(&self) -> Option<FeatureId> {
        self.editing
    }

    fn request(&self) -> Request {
        Request {
            pick: Some(match self.active {
                Active::Body => SelFilter::BodyNode,
                Active::Pull => SelFilter::Direction,
                Active::Surface => SelFilter::Wireframe,
            }),
            point: false,
            dialog: true,
        }
    }

    fn held(&self) -> Vec<SelItem> {
        self.items()
    }

    fn begin(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        if self.editing.is_none() {
            let picked = cx.selection.iter().find_map(|i| cx.body_of_item(i));
            // The only body there is needs no click.
            let made = |b: &FeatureId| cx.build.shape(*b).is_some();
            let bodies: Vec<FeatureId> = cx.doc.bodies().into_iter().filter(made).collect();
            let only = match bodies.as_slice() {
                [one] => Some(*one),
                _ => None,
            };
            self.data.body = picked.or(only);
        }
        self.sync(cx);
        Ok(Flow::Continue)
    }

    fn sync(&mut self, cx: &mut Cx) {
        if self.data.body.is_some_and(|id| !cx.doc.is_body(id)) {
            self.data.body = None;
        }
        self.format = cx.options.reading_format();
        let shown = |r: &Option<Reference>| {
            let r = r.as_ref();
            r.map(|r| crate::transformation::pick_of(cx, r))
        };
        self.shown = [shown(&self.data.pull), shown(&self.data.surface)];
        self.update(cx);
    }

    fn fields(&self) -> Vec<Field> {
        let x = &self.data;
        let slot = |filled, active| FieldValue::Slot {
            filled,
            active: self.active == active,
        };
        let choice = |options, selected| FieldValue::Choice { options, selected };
        let mut rows = vec![
            row(BODY, slot(x.body.map(Pick::Feature), Active::Body)),
            row(PULL, slot(self.shown[0], Active::Pull)),
            row(FLIP, FieldValue::Bool(x.reversed)),
        ];
        if self.each {
            let all = SHRINKS.iter().zip(x.shrinkage);
            rows.extend(all.map(|(key, v)| row(key, FieldValue::Number(v))));
        } else {
            rows.push(row(SHRINK, FieldValue::Number(x.shrinkage[0])));
        }
        rows.push(row(EACH, FieldValue::Bool(self.each)));
        if x.surface.is_none() {
            rows.push(row(WALLS, choice(WALL_KINDS, x.walls as usize)));
            if x.walls == Walls::Height {
                rows.push(row(HEIGHT, FieldValue::Length(x.height)));
            }
        }
        rows.push(row(SURFACE, slot(self.shown[1], Active::Surface)));
        rows.extend([
            row(BLOCK, choice(BLOCKS, usize::from(x.round))),
            row(SIDE, FieldValue::Length(x.side)),
            row(ABOVE, FieldValue::Length(x.above)),
            row(BELOW, FieldValue::Length(x.below)),
        ]);
        if self.outcome().made().is_some() {
            rows.push(row(VOLUMES, FieldValue::Text));
        }
        rows.extend(feature::note_row(NOTE, self.note().as_ref()));
        rows.push(more_heading());
        rows.push(row(FACTOR, choice(FACTORS, usize::from(x.times))));
        rows
    }

    /// Is the row under More in use?
    fn refined(&self) -> bool {
        self.data.times
    }

    fn text(&self, key: &str, lang: Lang) -> String {
        if key != VOLUMES {
            return feature::note_text(key, NOTE, self.note().as_ref(), lang);
        }
        let Some((_, v)) = self.outcome().made() else {
            return String::new();
        };
        let block = v.part + v.cavity + v.core;
        let mut text = tr(lang, "mould_volumes").to_owned();
        for v in [v.cavity, v.core, v.part, block] {
            let v = self.format.number(Quantity::Volume, v);
            text = text.replacen("{}", &v, 1);
        }
        text
    }

    fn row_help(&self, key: &str, lang: Lang) -> String {
        let help = match key {
            SHRINK | EACH => "f_mould_shrink_help",
            WALLS => "f_mould_walls_help",
            SURFACE => "f_mould_surface_help",
            FACTOR => "f_mould_factor_help",
            _ => return String::new(),
        };
        tr(lang, help).to_owned()
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        self.refused = None;
        let x = &mut self.data;
        match (key, value) {
            (BODY | PULL | SURFACE, FieldValue::Slot { filled, active }) => {
                let slot = match key {
                    BODY => Active::Body,
                    PULL => Active::Pull,
                    _ => Active::Surface,
                };
                match slot {
                    _ if filled.is_some() => {}
                    Active::Body => x.body = None,
                    Active::Pull => x.pull = None,
                    Active::Surface => x.surface = None,
                }
                if active {
                    self.active = slot;
                }
            }
            (FLIP, FieldValue::Bool(v)) => x.reversed = v,
            (EACH, FieldValue::Bool(v)) => {
                self.each = v;
                if !v {
                    x.shrinkage = [x.shrinkage[0]; 3];
                }
            }
            (SHRINK, FieldValue::Number(v)) => x.shrinkage = [v; 3],
            (WALLS, FieldValue::Choice { selected, .. }) => {
                x.walls = Walls::ALL.get(selected).copied().unwrap_or_default();
            }
            (HEIGHT, FieldValue::Length(v)) => x.height = v,
            (BLOCK, FieldValue::Choice { selected, .. }) => x.round = selected == 1,
            (SIDE, FieldValue::Length(v)) => x.side = v,
            (ABOVE, FieldValue::Length(v)) => x.above = v,
            (BELOW, FieldValue::Length(v)) => x.below = v,
            (FACTOR, FieldValue::Choice { selected, .. }) => x.times = selected == 1,
            (key, FieldValue::Number(v)) => {
                if let Some(i) = SHRINKS.iter().position(|k| *k == key) {
                    x.shrinkage[i] = v;
                }
            }
            _ => {}
        }
    }

    fn pick(&mut self, cx: &mut Cx, item: &SelItem) -> Flow {
        self.refused = self.take(cx, item).err();
        Flow::Continue
    }

    fn preview(&self, _cx: &Cx) -> Option<Mesh> {
        self.outcome().made().map(|m| m.0.clone())
    }

    fn ok_ready(&self) -> Option<Result<(), &'static str>> {
        match self.outcome() {
            Outcome::Missing("") => None,
            outcome => Some(outcome.ready().map(|_| ())),
        }
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        self.update(cx);
        self.outcome().ready()?;
        let data = self.data.clone();
        if self.editing.is_some() {
            let kind = FeatureKind::MouldHalves(data);
            feature::commit(cx, self.editing, "MouldHalves", kind);
        } else {
            cx.doc.checkpoint();
            let id = cx.doc.add_mould(data);
            cx.select_only(id);
            cx.committed = Some(id);
        }
        Ok(Flow::Finish)
    }
}
