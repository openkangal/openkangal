// SPDX-License-Identifier: AGPL-3.0-or-later
//! The user's shop among the preferences, for the commands of several
//! workbenches: the sheet metal tools take gauges and measured bends from it.
//! It is edited in the Shop Values window (`make_shop`).

use crate::command::number_text;
use crate::i18n::{tr, Lang};
use crate::options::table::PART;
use crate::options::{Options, Row, RowKind, RowValue};
use crate::sheet_metal::{SmBendK, SmKBy};
use crate::workshop::{BendRow, Gauge, Punch, StampForm};
use serde_json::Value;

/// The shop as its file's text; empty: the shop of a new installation.
pub static SHOP: Row = Row::new("o_make_shop", "make_shop", &PART, "og_make", RowKind::Text)
    .advanced()
    .shown(|_| false);

/// What a shop says of its sheets.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SheetShop {
    pub name: String,
    pub gauges: Vec<Gauge>,
    pub bends: Vec<BendRow>,
    pub punches: Vec<Punch>,
}

impl SheetShop {
    pub fn of(options: &Options) -> SheetShop {
        let RowValue::Text(text) = options.value(&SHOP) else {
            return SheetShop::default();
        };
        let all: Value = serde_json::from_str(&text).unwrap_or_default();
        let tables = &all["tables"];
        SheetShop {
            name: all["name"].as_str().unwrap_or_default().to_owned(),
            gauges: serde_json::from_value(tables["gauges"].clone()).unwrap_or_default(),
            bends: serde_json::from_value(tables["bends"].clone()).unwrap_or_default(),
            punches: serde_json::from_value(tables["punches"].clone()).unwrap_or_default(),
        }
    }

    /// The materials it has measured bends of, each once.
    pub fn bent(&self) -> Vec<String> {
        let mut all: Vec<String> = self.bends.iter().map(|b| b.material.clone()).collect();
        all.sort();
        all.dedup();
        all
    }

    /// The punches that make `form`.
    pub fn punches_for(&self, form: StampForm) -> Vec<Punch> {
        let own = self.punches.iter().filter(|p| p.form == form);
        own.cloned().collect()
    }

    pub fn bends_of(&self, material: &str) -> Vec<BendRow> {
        let own = self.bends.iter().filter(|b| b.material == material);
        own.cloned().collect()
    }
}

/// A K factor with who decided it, in words.
pub fn factor_words(of: &SmBendK, lang: Lang) -> String {
    let key = match &of.by {
        SmKBy::Bend => "sm_k_by_bend",
        SmKBy::Table(_) => "sm_k_by_table",
        SmKBy::Formula => "sm_k_by_formula",
        SmKBy::Part => "sm_k_by_part",
        SmKBy::Din => "sm_k_by_din",
        SmKBy::Unknown => return tr(lang, "sm_k_by_nobody").to_owned(),
    };
    let rows = match &of.by {
        SmKBy::Table(rows) => rows.join(", "),
        _ => String::new(),
    };
    let from = tr(lang, key).replacen("{}", &rows, 1);
    format!("K {}, {from}", number_text(of.k, 4))
}
