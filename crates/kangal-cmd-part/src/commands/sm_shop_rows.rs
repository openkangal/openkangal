// SPDX-License-Identifier: AGPL-3.0-or-later
//! What Sheet Metal Parameters takes from the user's shop: a gauge in stock,
//! and the bends that were measured, copied into the part. A copy that is no
//! longer what the shop says is told with both flat sizes; the new rows come
//! in only when the button is pressed.

use crate::command::{Cx, Field, FieldValue};
use crate::doc::{Document, SheetMetalParameters, SmBendTable, SmOutside};
use crate::i18n::{tr, Lang};
use crate::intern;
use crate::workshop::{Between, Gauge};
use kangal_cmd_base::shop::SheetShop;

const GAUGE: &str = "f_sm_gauge";
const TABLE: &str = "f_sm_table";
const MATERIAL: &str = "f_sm_table_material";
const HELD: &str = "f_sm_table_held";
const CHANGED: &str = "f_sm_table_changed";
const TAKE: &str = "f_sm_table_take";
const BETWEEN: &str = "f_sm_table_between";
const BETWEENS: &[&str] = &[
    "sm_between_evenly",
    "sm_between_nearest",
    "sm_between_refuse",
];
const OUTSIDE: &str = "f_sm_table_outside";
const OUTSIDES: &[&str] = &["sm_outside_refuse", "sm_outside_part"];

/// The shop as this dialog reads it.
#[derive(Default)]
pub(super) struct ShopRows {
    /// Read when the dialog opens.
    shop: Option<SheetShop>,
    /// The bodies whose flat size the new rows of the shop change: name, size
    /// now, size with them.
    sizes: Vec<(String, [String; 2])>,
}

/// The flat size of each sheet body with the parameters `p`.
fn sizes(cx: &Cx, p: &SheetMetalParameters) -> Vec<(String, String)> {
    let mut doc: Document = cx.doc.clone();
    let Some((id, _)) = doc.sheet_parameters() else {
        return Vec::new();
    };
    if let Some(f) = doc.feature_mut(id) {
        f.kind = crate::doc::FeatureKind::SheetMetalParameters(p.clone());
    }
    let size = |body| {
        let sheet = crate::sheet_metal::body_sheet(&doc, &cx.build, body)?;
        let e = sheet.part.flat_pattern().ok()?.extent();
        Some(format!("{:.3} x {:.3} mm", e.x, e.y))
    };
    let bodies = crate::sheet_metal::sheet_bodies(&cx.doc, &cx.build);
    let named = bodies.into_iter().filter_map(|b| {
        let name = cx.doc.feature(b)?.name.clone();
        Some((name, size(b).unwrap_or_else(|| "-".to_owned())))
    });
    named.collect()
}

fn gauge_name(g: &Gauge) -> String {
    format!(
        "{} {} mm",
        g.material,
        crate::command::number_text(g.thickness, 3)
    )
    .trim_start()
    .to_owned()
}

impl ShopRows {
    /// Reads the shop once.
    pub(super) fn sync(&mut self, cx: &Cx, p: &SheetMetalParameters) {
        if self.shop.is_some() {
            return;
        }
        self.shop = Some(SheetShop::of(&cx.options));
        let Some(new) = self.newer(p) else {
            return;
        };
        let mut then = p.clone();
        then.bends = Some(new);
        let both = sizes(cx, p).into_iter().zip(sizes(cx, &then));
        self.sizes = both.map(|((name, a), (_, b))| (name, [a, b])).collect();
    }

    fn shop(&self) -> Option<&SheetShop> {
        self.shop.as_ref()
    }

    /// The table the part would hold if it took the shop's rows of today;
    /// `None`: it holds them, or the shop has none of this material.
    fn newer(&self, p: &SheetMetalParameters) -> Option<SmBendTable> {
        let held = p.bends.as_ref()?;
        let shop = self.shop()?;
        let rows = shop.bends_of(&held.material);
        (!rows.is_empty() && rows != held.rows).then(|| SmBendTable {
            shop: shop.name.clone(),
            rows,
            ..held.clone()
        })
    }

    /// The names of the materials to choose from, that of the part among them.
    fn materials(&self, p: &SheetMetalParameters) -> Vec<String> {
        let mut all = self.shop().map(SheetShop::bent).unwrap_or_default();
        if let Some(held) = &p.bends {
            if !all.contains(&held.material) {
                all.insert(0, held.material.clone());
            }
        }
        all
    }

    /// The row of the gauges in stock, where the shop names any.
    pub(super) fn gauge_row(&self, p: &SheetMetalParameters) -> Option<Field> {
        let gauges = &self.shop()?.gauges;
        if gauges.is_empty() {
            return None;
        }
        let names = gauges.iter().map(|g| intern::text(&gauge_name(g)));
        let is_it = |g: &Gauge| {
            let radius = |r: &f64| (r - p.bend_radius).abs() < 1e-9;
            (g.thickness - p.thickness).abs() < 1e-9
                && (g.radii.is_empty() || g.radii.iter().any(radius))
        };
        Some(Field {
            key: GAUGE,
            value: FieldValue::Choice {
                options: intern::list(std::iter::once("sm_gauge_none").chain(names).collect()),
                selected: gauges.iter().position(is_it).map_or(0, |i| i + 1),
            },
        })
    }

    /// The rows of the bend table; none while there is none anywhere.
    pub(super) fn rows(&self, p: &SheetMetalParameters) -> Vec<Field> {
        let row = |key, value| Field { key, value };
        let materials = self.materials(p);
        if materials.is_empty() {
            return Vec::new();
        }
        let mut out = vec![row(TABLE, FieldValue::Bool(p.bends.is_some()))];
        let Some(held) = &p.bends else {
            return out;
        };
        let name = |m: &String| match m.as_str() {
            "" => "sm_material_any",
            m => intern::text(m),
        };
        let selected = materials.iter().position(|m| *m == held.material);
        out.push(row(
            MATERIAL,
            FieldValue::Choice {
                options: intern::list(materials.iter().map(name).collect()),
                selected: selected.unwrap_or(0),
            },
        ));
        out.push(row(HELD, FieldValue::Text));
        if self.newer(p).is_some() {
            out.push(row(CHANGED, FieldValue::Text));
            out.push(row(TAKE, FieldValue::Button { enabled: true }));
        }
        out
    }

    /// The rows under More.
    pub(super) fn more_rows(&self, p: &SheetMetalParameters) -> Vec<Field> {
        let Some(held) = &p.bends else {
            return Vec::new();
        };
        let choice = |key, options, selected| Field {
            key,
            value: FieldValue::Choice { options, selected },
        };
        vec![
            choice(BETWEEN, BETWEENS, held.between as usize),
            choice(OUTSIDE, OUTSIDES, held.outside as usize),
        ]
    }

    pub(super) fn text(&self, p: &SheetMetalParameters, key: &str, lang: Lang) -> Option<String> {
        let held = p.bends.as_ref()?;
        match key {
            HELD => {
                let shop = match held.shop.as_str() {
                    "" => "-",
                    name => name,
                };
                let said = tr(lang, "sm_table_held");
                let said = said.replacen("{}", &held.rows.len().to_string(), 1);
                Some(said.replacen("{}", shop, 1))
            }
            CHANGED => {
                let mut lines = vec![tr(lang, "sm_table_changed").to_owned()];
                let sizes = self.sizes.iter();
                lines.extend(sizes.map(|(name, [a, b])| format!("{name}: {a} -> {b}")));
                Some(lines.join("\n"))
            }
            _ => None,
        }
    }

    /// Takes a value of one of the rows above.
    pub(super) fn set(&self, p: &mut SheetMetalParameters, key: &str, value: &FieldValue) {
        match (key, value) {
            (GAUGE, FieldValue::Choice { selected, .. }) => {
                let gauges = self.shop().map_or(&[][..], |s| s.gauges.as_slice());
                let Some(g) = selected.checked_sub(1).and_then(|i| gauges.get(i)) else {
                    return;
                };
                p.thickness = g.thickness;
                if let Some(radius) = g.radii.first() {
                    p.bend_radius = *radius;
                }
            }
            (TABLE, FieldValue::Bool(false)) => p.bends = None,
            (TABLE, FieldValue::Bool(true)) if p.bends.is_none() => {
                if let Some(material) = self.materials(p).first() {
                    p.bends = Some(self.table_of(material, SmBendTable::default()));
                }
            }
            (MATERIAL, FieldValue::Choice { selected, .. }) => {
                let materials = self.materials(p);
                let (Some(held), Some(material)) = (&p.bends, materials.get(*selected)) else {
                    return;
                };
                if *material != held.material {
                    p.bends = Some(self.table_of(material, held.clone()));
                }
            }
            (BETWEEN, FieldValue::Choice { selected, .. }) => {
                if let Some(held) = &mut p.bends {
                    held.between = match selected {
                        1 => Between::Nearest,
                        2 => Between::Refuse,
                        _ => Between::Evenly,
                    };
                }
            }
            (OUTSIDE, FieldValue::Choice { selected, .. }) => {
                if let Some(held) = &mut p.bends {
                    held.outside = match selected {
                        1 => SmOutside::Part,
                        _ => SmOutside::Refuse,
                    };
                }
            }
            _ => {}
        }
    }

    fn table_of(&self, material: &str, settings: SmBendTable) -> SmBendTable {
        let shop = self.shop();
        SmBendTable {
            shop: shop.map(|s| s.name.clone()).unwrap_or_default(),
            material: material.to_owned(),
            rows: shop.map(|s| s.bends_of(material)).unwrap_or_default(),
            ..settings
        }
    }

    /// The button: the shop's rows of today.
    pub(super) fn press(&self, p: &mut SheetMetalParameters, key: &str) {
        if key == TAKE {
            if let Some(new) = self.newer(p) {
                p.bends = Some(new);
            }
        }
    }
}
