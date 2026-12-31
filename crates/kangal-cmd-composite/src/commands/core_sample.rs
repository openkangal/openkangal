// SPDX-License-Identifier: AGPL-3.0-or-later
//! Core Sample: the layers met at a point of a layup, with their real
//! directions, and the plate they make there.

use super::section::{self, Section};
use super::{chosen, feature, words};
use crate::body::Failure;
use crate::command::{
    Chart, Command, Cx, Field, FieldValue, Flow, ListRow, Overlay, Pick, Request, SelFilter,
    SelItem,
};
use crate::doc::{FeatureId, Reference};
use crate::i18n::{tr, Lang};
use crate::table::{head, Cell, Table};
use crate::units::{NumberFormat, Quantity as Q};
use glam::DVec3;
use kangal_composite::Laminate;
use kangal_layup::Cloth;

const LAYUP: &str = "f_cmp_layup";
const POINT: &str = "f_cmp_point";
const DRAPED: &str = "f_cmp_draped";
const MESH: &str = "f_cmp_mesh";
const TABLE: &str = "f_cmp_layers";
const SIZE: &str = "f_layup_size";
const RULES: &str = "f_layup_rules";
const MODULI: &str = "f_cmp_moduli";
const LAPS: &str = "f_cmp_laps";
const LATER: &str = "f_cmp_later";
const WOVEN: &str = "f_cmp_woven";
const NOTE: &str = "f_cmp_note";
const SAVE: &str = "f_cmp_save";
const CURVE: &str = "f_cmp_section_curve";
const SECTION: &str = "f_cmp_section";
const TIMES: &str = "f_cmp_section_times";

pub struct CoreSample {
    layup: Option<FeatureId>,
    point: Option<Reference>,
    point_pick: Option<Pick>,
    picks_point: bool,
    /// Along which the plies are cut; `None`: no section.
    curve: Option<Reference>,
    curve_pick: Option<Pick>,
    picks_curve: bool,
    /// How many times larger the thickness is drawn on the part; 0: what suits.
    times: f64,
    section: Section,
    format: NumberFormat,
    lang: Lang,
    /// The directions are those of the draped cloth.
    draped: bool,
    mesh: f64,
    table: Table,
    at: Option<DVec3>,
    /// Size, rules, moduli.
    said: [String; 3],
    /// The plies that lie on themselves there; empty: none.
    laps: String,
    /// The features that cut the plies after they were laid; empty: none.
    later: String,
    /// Sheared cloths whose stiffness is taken as woven; empty: none.
    woven: String,
    failed: Option<Failure>,
    name: String,
}

impl Default for CoreSample {
    fn default() -> Self {
        CoreSample {
            layup: None,
            point: None,
            point_pick: None,
            picks_point: false,
            curve: None,
            curve_pick: None,
            picks_curve: false,
            times: 0.0,
            section: Section::default(),
            format: NumberFormat::default(),
            lang: Lang::default(),
            draped: false,
            mesh: 10.0,
            table: Table::default(),
            at: None,
            said: Default::default(),
            laps: String::new(),
            later: String::new(),
            woven: String::new(),
            failed: None,
            name: String::new(),
        }
    }
}

/// The moduli of an even plate that stretches as this laminate does.
pub(super) fn moduli(laminate: &Laminate, f: &NumberFormat) -> String {
    let Ok(c) = laminate.plane_constants() else {
        return String::new();
    };
    let e = |v| f.result(Q::Pressure, v);
    format!(
        "Ex {}, Ey {}, Gxy {}, \u{3bd}xy {:.3}",
        e(c.ex),
        e(c.ey),
        e(c.gxy),
        c.nuxy
    )
}

impl CoreSample {
    fn read(&mut self, cx: &Cx) {
        self.name.clone_from(&cx.doc.state.name);
        let pick = |r| crate::transformation::pick_of(cx, r);
        self.point_pick = self.point.as_ref().map(pick);
        self.curve_pick = self.curve.as_ref().map(pick);
        self.section = Section::default();
        self.format = cx.options.reading_format();
        self.lang = cx.options.language;
        self.table = Table::default();
        self.said = Default::default();
        self.laps = String::new();
        self.later = String::new();
        self.woven = String::new();
        self.at = None;
        self.failed = self.compute(cx).err();
    }

    fn compute(&mut self, cx: &Cx) -> Result<(), Failure> {
        let Some(id) = self.layup.filter(|id| chosen::layup(cx, *id).is_some()) else {
            return Ok(());
        };
        let laid = chosen::laid(cx, id)?;
        let at = chosen::point(cx, &laid, self.point.as_ref())?;
        self.at = Some(at);
        if let Some(curve) = &self.curve {
            self.section = section::read(cx, &laid, curve, self.times)?;
        }
        let said = |e: kangal_layup::LayupError| Failure {
            key: "err_layup",
            detail: Some(crate::body::Detail::raw(e.to_string())),
        };
        let mut cloths: Vec<Cloth> = Vec::new();
        if self.draped {
            // Laid from the middle, as the ply book does without a point.
            let seed = chosen::point(cx, &laid, None)?;
            let all = laid.drape_all(seed, self.mesh);
            for (ply, cloth) in laid.plies.iter().zip(all) {
                let cloth = cloth.map_err(said)?;
                // Directions of a cloth that cannot be laid are none.
                let places = cloth.places().map_err(said)?;
                if !places.is_empty() {
                    let locked = kangal_layup::LayupError::Locked { places };
                    return Err(said(laid.told(locked, &[&ply.area], self.mesh)));
                }
                cloths.push(cloth);
            }
        }
        let mut sample = laid.with(&cloths).sample(at).map_err(said)?;
        let solid = chosen::layup(cx, id).is_some_and(|l| l.makes_plies());
        if let Some(after) = crate::layup::after(&cx.doc, &cx.build, id, solid) {
            let count = sample.layers.len();
            after.thin(&mut sample).map_err(said)?;
            let gone = (count - sample.layers.len()).to_string();
            let text = tr(cx.options.language, "cmp_later_here").to_owned();
            let values = [after.names.join(", "), gone];
            self.later = values.iter().fold(text, |t, v| t.replacen("{}", v, 1));
        }
        let (lang, f) = (cx.options.language, cx.options.reading_format());
        let word = |key| tr(lang, key);
        self.table.heads = vec![
            word("cmp_col_layer").to_owned(),
            word("cmp_col_ply").to_owned(),
            word("cmp_col_material").to_owned(),
            word("cmp_col_angle").to_owned(),
            head(word("cmp_col_from"), &f, Q::Length),
            head(word("cmp_col_to"), &f, Q::Length),
        ];
        // The top layer first, as one looks at it.
        let layers = sample.layers.iter().enumerate().rev();
        self.table.rows = layers
            .map(|(n, l)| {
                let material = laid.plies[l.ply].layer.material;
                vec![
                    Cell::text((n + 1).to_string()),
                    Cell::text(&laid.names[l.ply]),
                    Cell::text(&laid.materials[material].name),
                    Cell::text(format!("{:.1}", l.angle)),
                    Cell::of(&f, Q::Length, l.z[0]),
                    Cell::of(&f, Q::Length, l.z[1]),
                ]
            })
            .collect();
        if sample.layers.is_empty() {
            return Err("err_cmp_no_ply_here".into());
        }
        let stack = sample.stack(&laid.plies);
        let [size, rules] = words::both(&stack, &laid.materials, &f, lang);
        let laminate = Laminate::new(&stack, &laid.materials).map_err(|e| said(e.into()))?;
        self.said = [size, rules, moduli(&laminate, &f)];
        let mut woven: Vec<&str> = (stack.layers.iter())
            .map(|l| (&laid.materials[l.material], l.shear))
            .filter(|(m, shear)| m.stays_woven(*shear))
            .map(|(m, _)| m.name.as_str())
            .collect();
        woven.sort_unstable();
        woven.dedup();
        if !woven.is_empty() {
            self.woven = word("cmp_woven").replacen("{}", &woven.join(", "), 1);
        }
        let doubled = laid.doubled(at).map_err(said)?;
        if !doubled.is_empty() {
            // The layers above have the ply once.
            let thick = |n: usize| {
                let own = sample.layers.iter().find(|l| l.ply == n);
                own.map_or(0.0, |l| l.z[1] - l.z[0])
            };
            let more = doubled.iter().map(|(n, k)| *k as f64 * thick(*n));
            let whole = sample.thickness() + more.sum::<f64>();
            let names = doubled
                .iter()
                .map(|(n, k)| format!("{} x{}", laid.names[*n], k + 1));
            let names: Vec<String> = names.collect();
            let values = [names.join(", "), f.result(Q::Length, whole)];
            self.laps = values
                .iter()
                .fold(word("cmp_laps").to_owned(), |t, v| t.replacen("{}", v, 1));
        }
        Ok(())
    }
}

impl Command for CoreSample {
    fn id(&self) -> &'static str {
        "cmp_core_sample"
    }

    fn prompt(&self) -> &'static str {
        match (self.picks_curve, self.picks_point) {
            (true, _) => "prompt_cmp_section",
            (_, true) => "prompt_cmp_point",
            _ => "prompt_cmp_layup",
        }
    }

    fn request(&self) -> Request {
        Request {
            pick: Some(match (self.picks_curve, self.picks_point) {
                (true, _) => SelFilter::Wireframe,
                (_, true) => SelFilter::RefPoint,
                _ => SelFilter::TreeNode,
            }),
            point: false,
            dialog: true,
        }
    }

    fn begin(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        self.layup = chosen::first(cx);
        self.picks_point = self.layup.is_some();
        self.read(cx);
        Ok(Flow::Continue)
    }

    fn sync(&mut self, cx: &mut Cx) {
        self.read(cx);
    }

    fn fields(&self) -> Vec<Field> {
        let row = |key, value| Field { key, value };
        let slot = |filled, active| FieldValue::Slot { filled, active };
        let rows = self.table.rows.len();
        let mut out = vec![
            row(
                LAYUP,
                slot(
                    self.layup.map(Pick::Feature),
                    !self.picks_point && !self.picks_curve,
                ),
            ),
            row(POINT, slot(self.point_pick, self.picks_point)),
            row(CURVE, slot(self.curve_pick, self.picks_curve)),
            row(DRAPED, FieldValue::Bool(self.draped)),
        ];
        if self.draped {
            out.push(row(MESH, FieldValue::Length(self.mesh)));
        }
        if !self.section.is_empty() {
            out.push(row(SECTION, FieldValue::Chart));
            out.push(row(TIMES, FieldValue::Number(self.section.times)));
        }
        out.push(row(
            TABLE,
            FieldValue::List {
                rows,
                selected: None,
            },
        ));
        if !self.said[0].is_empty() {
            out.extend([SIZE, MODULI, RULES].map(|key| row(key, FieldValue::Text)));
        }
        if !self.laps.is_empty() {
            out.push(row(LAPS, FieldValue::Text));
        }
        if !self.later.is_empty() {
            out.push(row(LATER, FieldValue::Text));
        }
        if !self.woven.is_empty() {
            out.push(row(WOVEN, FieldValue::Text));
        }
        out.extend(feature::note_row(NOTE, self.failed.as_ref()));
        out.push(row(SAVE, FieldValue::Button { enabled: rows > 0 }));
        out
    }

    fn rows(&self, _key: &str) -> Vec<ListRow> {
        self.table.list()
    }

    fn list_columns(&self, _key: &str, _lang: Lang) -> Vec<String> {
        self.table.heads.clone()
    }

    fn chart(&self, _key: &str) -> Chart {
        self.section.chart(&self.format, self.lang)
    }

    fn text(&self, key: &str, lang: Lang) -> String {
        match key {
            SIZE => self.said[0].clone(),
            RULES => self.said[1].clone(),
            MODULI => self.said[2].clone(),
            LAPS => self.laps.clone(),
            LATER => self.later.clone(),
            WOVEN => self.woven.clone(),
            _ => feature::note_text(key, NOTE, self.failed.as_ref(), lang),
        }
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        match (key, value) {
            (LAYUP, FieldValue::Slot { filled, active }) => {
                if filled.is_none() {
                    self.layup = None;
                }
                self.picks_point = !active && !self.picks_curve;
                self.picks_curve &= !active;
            }
            (POINT, FieldValue::Slot { filled, active }) => {
                if filled.is_none() {
                    self.point = None;
                }
                self.picks_point = active;
                self.picks_curve &= !active;
            }
            (CURVE, FieldValue::Slot { filled, active }) => {
                if filled.is_none() {
                    self.curve = None;
                }
                self.picks_curve = active;
                self.picks_point &= !active;
            }
            (TIMES, FieldValue::Number(v)) if v >= 0.0 => self.times = v,
            (DRAPED, FieldValue::Bool(v)) => self.draped = v,
            (MESH, FieldValue::Length(v)) if v > 0.0 => self.mesh = v,
            _ => {}
        }
    }

    fn pick(&mut self, cx: &mut Cx, item: &SelItem) -> Flow {
        if self.picks_curve {
            self.curve = crate::cutting::whole(cx, item);
        } else if self.picks_point {
            self.point = crate::transformation::reference_of(item);
        } else if let Some(id) = chosen::picked(cx, item) {
            (self.layup, self.picks_point) = (Some(id), true);
        }
        self.read(cx);
        Flow::Continue
    }

    fn overlay(&self) -> Overlay {
        Overlay {
            points: self.at.into_iter().collect(),
            curves: self.section.lines(),
            ..Overlay::default()
        }
    }

    fn press(&mut self, cx: &mut Cx, key: &str) -> Result<Flow, &'static str> {
        if key == SAVE {
            let name = format!("{} core sample", self.name);
            cx.file_request = Some(self.table.save(&name));
        }
        Ok(Flow::Continue)
    }

    fn ok(&mut self, _cx: &mut Cx) -> Result<Flow, &'static str> {
        Ok(Flow::Finish)
    }
}
