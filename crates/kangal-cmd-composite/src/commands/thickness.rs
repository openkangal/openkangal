// SPDX-License-Identifier: AGPL-3.0-or-later
//! Thickness Map: where a layup has which plies, how thick it is there and how
//! its fibres are shared among the directions.

use super::{chosen, feature};
use crate::body::Failure;
use crate::command::{
    Command, Cx, Field, FieldValue, Flow, ListRow, Overlay, Pick, Request, SelFilter, SelItem,
};
use crate::doc::FeatureId;
use crate::i18n::{tr, Lang};
use crate::layup::{Laid, Layup};
use crate::table::{head, Cell, Table};
use crate::units::{NumberFormat, Quantity as Q};
use glam::DVec3;
use kangal_composite::rules::shares;
use kangal_composite::stack::same_direction;
use kangal_composite::{Laminate, Stack};
use kangal_layup::map::{patches, Patch};
use kangal_layup::LayupError;

const LAYUP: &str = "f_cmp_layup";
const TABLE: &str = "f_cmp_map";
const PLIES: &str = "f_cmp_map_plies";
const SAID: &str = "f_cmp_map_said";
const NOTE: &str = "f_cmp_note";
const SAVE: &str = "f_cmp_save";

/// Directions with a column of their own; 45 stands for both signs.
const SHOWN: [f64; 3] = [0.0, 45.0, 90.0];

#[derive(Default)]
pub struct ThicknessMap {
    layup: Option<FeatureId>,
    asked: Option<(Layup, Vec<kangal_layup::zones::LaidPly>)>,
    patches: Vec<Patch>,
    /// Of the fibres of each patch in the directions shown.
    shares: Vec<[f64; 3]>,
    /// The names of the plies, from the surface up.
    names: Vec<String>,
    row: Option<usize>,
    failed: Option<Failure>,
    name: String,
    lang: Lang,
    format: NumberFormat,
}

fn shares_of(laid: &Laid, patch: &Patch) -> Result<[f64; 3], LayupError> {
    let layers = patch.plies.iter().map(|n| laid.plies[*n].layer);
    let laminate = Laminate::new(&Stack::new(layers.collect()), &laid.materials)?;
    let all = shares(&laminate);
    let whole: f64 = all.iter().map(|s| s.1).sum();
    Ok(SHOWN.map(|at| {
        let own = all.iter().filter(|(a, _)| same_direction(a.abs(), at));
        own.map(|s| s.1).sum::<f64>() / whole.max(f64::MIN_POSITIVE)
    }))
}

impl ThicknessMap {
    fn read(&mut self, cx: &Cx) {
        self.lang = cx.options.language;
        self.format = cx.options.reading_format();
        self.name.clone_from(&cx.doc.state.name);
        self.failed = self.compute(cx).err();
        if self.failed.is_some() {
            self.asked = None;
            self.patches.clear();
        }
        self.row = self.row.filter(|r| *r < self.patches.len());
    }

    fn compute(&mut self, cx: &Cx) -> Result<(), Failure> {
        let Some((id, def)) = self.layup.and_then(|id| Some((id, chosen::layup(cx, id)?))) else {
            self.asked = None;
            self.patches.clear();
            return Ok(());
        };
        let laid = chosen::laid(cx, id)?;
        let asked = (def.clone(), laid.plies.clone());
        if self.asked.as_ref() == Some(&asked) {
            return Ok(());
        }
        let said = |e: LayupError| Failure {
            key: "err_layup",
            detail: Some(crate::body::Detail::raw(e.to_string())),
        };
        // Cores with their full height: a slant is no patch of its own.
        let mut upright = laid.with(&[]);
        upright.slant = 0.0;
        self.patches = patches(&upright).map_err(said)?;
        let own = self.patches.iter().map(|p| shares_of(&laid, p));
        self.shares = own.collect::<Result<_, _>>().map_err(said)?;
        self.names = laid.names;
        self.asked = Some(asked);
        Ok(())
    }

    fn table(&self) -> Table {
        let f = &self.format;
        let row = |(n, p): (usize, &Patch)| {
            let mut out = vec![
                Cell::text((n + 1).to_string()),
                Cell::text(p.plies.len().to_string()),
                Cell::of(f, Q::Length, p.thickness),
                Cell::of(f, Q::Area, p.area),
            ];
            out.extend(self.shares[n].map(Cell::percent));
            out
        };
        let word = |key| tr(self.lang, key);
        Table {
            heads: vec![
                word("cmp_col_number").to_owned(),
                word("cmp_col_plies").to_owned(),
                head(word("cmp_col_thickness"), f, Q::Length),
                head(word("cmp_col_area"), f, Q::Area),
                word("cmp_col_share_0").to_owned(),
                word("cmp_col_share_45").to_owned(),
                word("cmp_col_share_90").to_owned(),
            ],
            rows: self.patches.iter().enumerate().map(row).collect(),
        }
    }

    /// The volume of all plies.
    fn said(&self) -> String {
        let volume: f64 = self.patches.iter().map(|p| p.area * p.thickness).sum();
        self.format.result(Q::Volume, volume)
    }
}

impl Command for ThicknessMap {
    fn id(&self) -> &'static str {
        "cmp_thickness"
    }

    fn prompt(&self) -> &'static str {
        "prompt_cmp_layup"
    }

    fn request(&self) -> Request {
        Request {
            pick: Some(SelFilter::TreeNode),
            point: false,
            dialog: true,
        }
    }

    fn begin(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        self.layup = chosen::first(cx);
        self.read(cx);
        Ok(Flow::Continue)
    }

    fn sync(&mut self, cx: &mut Cx) {
        self.read(cx);
    }

    fn fields(&self) -> Vec<Field> {
        let row = |key, value| Field { key, value };
        let (rows, selected) = (self.patches.len(), self.row);
        let mut out = vec![
            row(
                LAYUP,
                FieldValue::Slot {
                    filled: self.layup.map(Pick::Feature),
                    active: true,
                },
            ),
            row(TABLE, FieldValue::List { rows, selected }),
        ];
        if selected.is_some() {
            out.push(row(PLIES, FieldValue::Text));
        }
        if rows > 0 {
            out.push(row(SAID, FieldValue::Text));
        }
        out.extend(feature::note_row(NOTE, self.failed.as_ref()));
        out.push(row(SAVE, FieldValue::Button { enabled: rows > 0 }));
        out
    }

    fn rows(&self, _key: &str) -> Vec<ListRow> {
        self.table().list()
    }

    fn list_columns(&self, _key: &str, _lang: Lang) -> Vec<String> {
        self.table().heads
    }

    fn select_row(&mut self, _cx: &mut Cx, _key: &str, row: Option<usize>) {
        self.row = row.filter(|r| *r < self.patches.len());
    }

    fn text(&self, key: &str, lang: Lang) -> String {
        match key {
            PLIES => {
                let own = self.row.and_then(|r| self.patches.get(r));
                let plies = own.map_or(&[][..], |p| &p.plies);
                let names: Vec<&str> = plies.iter().map(|n| self.names[*n].as_str()).collect();
                names.join(", ")
            }
            SAID => self.said(),
            _ => feature::note_text(key, NOTE, self.failed.as_ref(), lang),
        }
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        if let (LAYUP, FieldValue::Slot { filled: None, .. }) = (key, value) {
            self.layup = None;
        }
    }

    fn pick(&mut self, cx: &mut Cx, item: &SelItem) -> Flow {
        if let Some(id) = chosen::picked(cx, item) {
            self.layup = Some(id);
        }
        self.read(cx);
        Flow::Continue
    }

    /// The lines where the laminate changes, those of the chosen patch in
    /// another colour, and the thickness on each.
    fn overlay(&self) -> Overlay {
        let mut out = Overlay::default();
        for (n, p) in self.patches.iter().enumerate() {
            let lines = p.over.edges.iter().flat_map(|e| {
                let at = |k: usize| e.eval(e.t0 + (e.t1 - e.t0) * k as f64 / 8.0);
                let points: Vec<DVec3> = (0..=8).map(at).collect();
                let pairs: Vec<[DVec3; 2]> = points.windows(2).map(|w| [w[0], w[1]]).collect();
                pairs
            });
            match self.row == Some(n) {
                true => out.coloured.extend(lines.map(|l| (l, [230, 159, 0]))),
                false => out.curves.extend(lines),
            }
            let word = self.format.result(Q::Length, p.thickness);
            out.labels.push((p.at, word));
        }
        out
    }

    fn press(&mut self, cx: &mut Cx, key: &str) -> Result<Flow, &'static str> {
        if key == SAVE {
            let name = format!("{} thicknesses", self.name);
            cx.file_request = Some(self.table().save(&name));
        }
        Ok(Flow::Continue)
    }

    fn ok(&mut self, _cx: &mut Cx) -> Result<Flow, &'static str> {
        Ok(Flow::Finish)
    }
}
