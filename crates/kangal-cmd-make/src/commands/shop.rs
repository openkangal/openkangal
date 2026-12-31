// SPDX-License-Identifier: AGPL-3.0-or-later
//! Shop Values: what the user's workshop can do and asks for it. Every value
//! says where it comes from, and a price from when it is. Its sheets, bends,
//! dies and cutters are tables beside them (`shop_tables`).

use super::prices::Of;
use super::shop_tables::{self, ShownTable};
use super::values::Values;
use crate::command::{
    more_heading, Command, Cx, Field, FieldValue, FileRequest, Flow, Request, Sheet,
};
use crate::i18n::Lang;
use crate::price::{Per, Price};
use crate::settings;
use crate::units::NumberFormat;
use kangal_make::shop::TableKind;
use kangal_make::Shop;

const NAME: &str = "f_make_shop_name";
const CURRENCY: &str = "f_make_currency";
const MATERIAL: &str = "f_make_add_material";
const MONEY: &str = "f_make_add_money";
const WHICH: &str = "f_make_which";
const WHICHES: &[&str] = &[
    "mkt_values",
    "mkt_gauges",
    "mkt_bends",
    "mkt_dies",
    "mkt_tube_dies",
    "mkt_cutters",
    "mkt_punches",
    "mkt_press_punches",
];
const VALUES: &str = "f_make_values";
const ORIGIN: &str = "f_make_origin";
const USUAL: &str = "f_make_usual";
const FORGET: &str = "f_make_forget";
const ALL_USUAL: &str = "f_make_all_usual";
const OPEN: &str = "f_make_shop_open";
const SAVE: &str = "f_make_shop_save";
/// The text of an opened file arrives under this name.
const FILE: &str = "f_make_shop_file";
/// That of a spreadsheet for the table shown, under this one.
const TABLE_FILE: &str = "f_make_table_file";

const EXTENSION: &str = kangal_core::name::ending::SHOP;

pub struct ShopValues {
    shop: Shop,
    values: Values,
    /// The table shown in place of the single values.
    table: Option<ShownTable>,
    lang: Lang,
    typing: NumberFormat,
}

impl Default for ShopValues {
    fn default() -> Self {
        ShopValues {
            shop: Shop::default(),
            values: Values::all(),
            table: None,
            lang: Lang::default(),
            typing: NumberFormat::default(),
        }
    }
}

impl Command for ShopValues {
    fn id(&self) -> &'static str {
        "make_shop"
    }

    fn prompt(&self) -> &'static str {
        "prompt_make_shop"
    }

    fn request(&self) -> Request {
        Request {
            pick: None,
            point: false,
            dialog: true,
        }
    }

    fn begin(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        self.shop = settings::shop(cx);
        self.values.follow(&self.shop);
        self.sync(cx);
        Ok(Flow::Continue)
    }

    fn sync(&mut self, cx: &mut Cx) {
        self.lang = cx.options.language;
        self.typing = cx.options.number_format();
    }

    fn fields(&self) -> Vec<Field> {
        let row = |key, value| Field { key, value };
        let button = |key, enabled| row(key, FieldValue::Button { enabled });
        let (rows, selected) = (self.values.rows(), self.values.selected());
        let mut out = vec![
            row(NAME, FieldValue::Edit),
            row(CURRENCY, FieldValue::Edit),
            row(
                WHICH,
                FieldValue::Choice {
                    options: WHICHES,
                    selected: self.table.as_ref().map_or(0, |t| {
                        let at = TableKind::ALL.iter().position(|k| *k == t.kind);
                        at.map_or(0, |i| i + 1)
                    }),
                },
            ),
        ];
        if let Some(table) = &self.table {
            let [own, more] = table.fields(&self.shop.tables);
            out.extend(own);
            out.push(button(OPEN, true));
            out.push(button(SAVE, true));
            if !more.is_empty() {
                out.push(more_heading());
                out.extend(more);
            }
            return out;
        }
        out.push(row(VALUES, FieldValue::Table { rows, selected }));
        if let Some(of) = &self.values.chosen {
            out.push(row(ORIGIN, FieldValue::Text));
            if of.is_price() {
                out.push(button(FORGET, true));
            } else if let Of::Limit(limit) = of {
                out.push(button(USUAL, self.shop.is_changed(*limit)));
            }
        }
        out.push(row(MATERIAL, FieldValue::Edit));
        out.push(row(MONEY, FieldValue::Edit));
        out.push(button(ALL_USUAL, self.shop.is_any_changed()));
        out.push(button(OPEN, true));
        out.push(button(SAVE, true));
        out
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        match (key, &value) {
            (WHICH, FieldValue::Choice { selected, .. }) => {
                let kind = selected.checked_sub(1).and_then(|i| TableKind::ALL.get(i));
                self.table = kind.map(|k| ShownTable::new(*k));
            }
            _ => {
                if let Some(table) = &mut self.table {
                    table.set_field(key, &value);
                }
            }
        }
    }

    fn sheet(&self, key: &str) -> Sheet {
        if let (shop_tables::ROWS, Some(table)) = (key, &self.table) {
            return table.sheet(&self.shop.tables, &self.typing, self.lang);
        }
        self.values.sheet(&self.shop, &self.typing, self.lang)
    }

    fn set_cell(
        &mut self,
        _cx: &mut Cx,
        key: &str,
        cell: (usize, usize),
        text: &str,
    ) -> Result<(), &'static str> {
        if let (shop_tables::ROWS, Some(table)) = (key, &mut self.table) {
            return table.set_cell(&mut self.shop.tables, cell, text, &self.typing, self.lang);
        }
        self.values.set(&mut self.shop, cell, text, &self.typing)
    }

    fn select_row(&mut self, _cx: &mut Cx, key: &str, row: Option<usize>) {
        match (key, &mut self.table) {
            (shop_tables::ROWS, Some(table)) => table.select(row),
            _ => self.values.select(row),
        }
    }

    fn text(&self, key: &str, lang: Lang) -> String {
        match key {
            NAME => self.shop.name.clone(),
            CURRENCY => self.shop.currency.clone(),
            ORIGIN => self.values.origin(&self.shop, &self.typing, lang),
            _ => self.table.as_ref().map_or_else(String::new, |t| {
                t.text(&self.shop.tables, key, &self.typing, lang)
            }),
        }
    }

    fn set_text(&mut self, _cx: &mut Cx, key: &str, text: &str) -> Result<(), &'static str> {
        match key {
            NAME => self.shop.name = text.trim().to_owned(),
            CURRENCY => self.shop.currency = text.trim().to_owned(),
            MATERIAL | MONEY if text.trim().is_empty() => {}
            MATERIAL => {
                let name = text.trim().to_owned();
                self.shop.materials.entry(name.clone()).or_default();
                self.values.follow(&self.shop);
                self.values.show(Of::Material(name));
            }
            MONEY => {
                let code = text.trim().to_owned();
                let one = Price {
                    per: Per::Piece,
                    ..Price::default()
                };
                self.shop.rates.entry(code.clone()).or_insert(one);
                self.values.follow(&self.shop);
                self.values.show(Of::Money(code));
            }
            FILE => {
                self.shop = Shop::from_text(text).map_err(shop_tables::file_fault)?;
                self.values.follow(&self.shop);
            }
            TABLE_FILE => {
                if let Some(table) = &mut self.table {
                    table.take(&mut self.shop.tables, text);
                }
            }
            _ => {}
        }
        Ok(())
    }

    fn press(&mut self, cx: &mut Cx, key: &str) -> Result<Flow, &'static str> {
        match key {
            USUAL => {
                if let Some(Of::Limit(limit)) = &self.values.chosen {
                    self.shop.forget(*limit);
                }
            }
            FORGET => {
                match self.values.chosen.take() {
                    Some(Of::Limit(limit)) => self.shop.forget(limit),
                    Some(Of::Material(name)) => drop(self.shop.materials.remove(&name)),
                    Some(Of::Money(code)) => drop(self.shop.rates.remove(&code)),
                    None => {}
                }
                self.values.follow(&self.shop);
            }
            ALL_USUAL => self.shop.reset(),
            OPEN => {
                cx.file_request = Some(FileRequest::Text {
                    field: FILE,
                    extensions: &[EXTENSION],
                });
            }
            shop_tables::READ => {
                cx.file_request = Some(FileRequest::Text {
                    field: TABLE_FILE,
                    extensions: &["csv", "txt"],
                });
            }
            SAVE => {
                shop_tables::check(&self.shop.tables)?;
                let name = match self.shop.name.as_str() {
                    "" => "shop".to_owned(),
                    name => name.to_owned(),
                };
                cx.file_request = Some(FileRequest::Export {
                    name,
                    extension: EXTENSION,
                    bytes: self.shop.to_text().into_bytes(),
                });
            }
            _ => {
                if let Some(table) = &mut self.table {
                    table.press(&mut self.shop.tables, key);
                }
            }
        }
        Ok(Flow::Continue)
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        shop_tables::check(&self.shop.tables)?;
        settings::keep(cx, &self.shop)?;
        Ok(Flow::Finish)
    }
}
