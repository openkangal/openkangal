// SPDX-License-Identifier: AGPL-3.0-or-later
//! Values of the shop as a table: name, value, unit and where the value
//! comes from, of a price also from when it is and in what money. The windows
//! that show some of them share it.

use super::prices::{self, Of};
use crate::command::{Cell, Sheet, SheetRow};
use crate::i18n::{tr, Lang};
use crate::price::{Per, Price};
use crate::units::{NumberFormat, Quantity as Q};
use kangal_make::shop::{Area, Source};
use kangal_make::{Limit, Shop, Unit};
use std::collections::BTreeMap;

/// The columns after the name.
const VALUE: usize = 1;
const UNIT: usize = 2;
const SOURCE: usize = 3;
const DATE: usize = 4;
const MONEY: usize = 5;

/// What the rows of a table are grouped by.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Group {
    Area(Area),
    /// Prices of materials by their name.
    Materials,
    /// What other moneys are worth.
    Money,
}

/// A row of the table.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Line {
    Heading(Group),
    Value(Of),
}

/// The values a window shows.
#[derive(Clone, Debug, Default)]
pub struct Values {
    all: Vec<Of>,
    /// Under headings that fold; those that are open.
    grouped: Option<Vec<Group>>,
    pub chosen: Option<Of>,
    /// Values that a parameter of the part gives, by their key: its name.
    pub given: BTreeMap<String, String>,
}

/// How a value of `unit` is shown: a quantity in the user's unit, or a
/// number with the unit written beside it.
fn shown(unit: Unit) -> Result<Q, &'static str> {
    match unit {
        Unit::Length => Ok(Q::Length),
        Unit::Angle => Ok(Q::Angle),
        Unit::Volume => Ok(Q::Volume),
        Unit::Density => Ok(Q::Density),
        Unit::Pressure => Ok(Q::Pressure),
        Unit::Ratio => Err("×"),
        Unit::Count => Err(""),
        Unit::Percent => Err("%"),
        Unit::Minutes => Err("min"),
        Unit::Seconds => Err("s"),
        Unit::VolumeRate => Err("cm³/min"),
        Unit::SlowVolumeRate => Err("cm³/h"),
        Unit::AreaRate => Err("cm²/min"),
        Unit::Feed => Err("mm/min"),
        Unit::Rise => Err("mm/h"),
        Unit::Money => Err("¤"),
        Unit::MoneyPerHour => Err("¤/h"),
        Unit::MoneyPerKilogram => Err("¤/kg"),
        Unit::MoneyPerArea => Err("¤/m²"),
        Unit::Cooling => Err("s/mm²"),
    }
}

/// The table keeps angles in degrees, the formatter in radians.
fn held(unit: Unit, v: f64) -> f64 {
    match unit {
        Unit::Angle => v.to_radians(),
        _ => v,
    }
}

fn number(limit: Limit, v: f64, f: &NumberFormat) -> String {
    let unit = limit.about().unit;
    f.number(shown(unit).unwrap_or(Q::Real), held(unit, v))
}

/// The name of a value.
pub fn name(limit: Limit, lang: Lang) -> String {
    tr(lang, &format!("mk_{}", limit.about().key)).to_owned()
}

fn name_of(of: &Of, lang: Lang) -> String {
    match of {
        Of::Limit(l) => name(*l, lang),
        Of::Material(name) | Of::Money(name) => name.clone(),
    }
}

fn group_of(of: &Of) -> Group {
    match of {
        Of::Limit(l) => Group::Area(l.about().area),
        Of::Material(_) => Group::Materials,
        Of::Money(_) => Group::Money,
    }
}

/// The amount of a price; empty: it is not known.
fn amount(price: &Price) -> String {
    let known = price.amount.map(|a| crate::command::number_text(a, 6));
    known.unwrap_or_default()
}

/// The money of a price, that of the shop when it says none.
fn money_of<'a>(price: &'a Price, shop: &'a Shop) -> &'a str {
    match price.currency.as_str() {
        "" => &shop.currency,
        own => own,
    }
}

/// Its number with its unit.
pub fn text(shop: &Shop, limit: Limit, f: &NumberFormat, lang: Lang) -> String {
    if limit.is_price() {
        let price = shop.price(limit);
        if price.amount.is_none() {
            return tr(lang, "make_not_known").to_owned();
        }
        let of = [
            amount(&price),
            money_of(&price, shop).to_owned(),
            format!("/ {}", prices::per_text(price.per, lang)),
            price.date,
            price.source,
        ];
        let of: Vec<String> = of.into_iter().filter(|t| !t.is_empty()).collect();
        return of.join(" ");
    }
    format!("{} {}", number(limit, shop.get(limit), f), unit(limit, f))
        .trim_end()
        .to_owned()
}

fn unit(limit: Limit, f: &NumberFormat) -> String {
    match shown(limit.about().unit) {
        Ok(q) => f.suffix(q).trim().to_owned(),
        Err(sign) => sign.to_owned(),
    }
}

/// `https://a.page/that/was/read` as `a.page`.
fn host(page: &str) -> &str {
    let page = page.trim_start_matches("https://");
    page.split('/').next().unwrap_or(page)
}

/// Where the value comes from, in a word or two.
fn source(shop: &Shop, limit: Limit, lang: Lang) -> String {
    if shop.is_changed(limit) {
        return tr(lang, "make_source_own").to_owned();
    }
    match limit.about().source {
        Source::Read(page) => host(page).to_owned(),
        Source::ToCheck => tr(lang, "make_source_check").to_owned(),
        Source::Asked => String::new(),
    }
}

fn given_by(parameter: &str, lang: Lang) -> String {
    tr(lang, "make_source_given").replacen("{}", parameter, 1)
}

/// The row of a price.
fn price_cells(
    of: &Of,
    shop: &Shop,
    name: String,
    given: Option<&String>,
    lang: Lang,
) -> Vec<Cell> {
    let price = of.price(shop);
    let per = prices::per_text(price.per, lang);
    let per = match of.is_material() {
        true => {
            let usual = [Per::Kilogram, Per::Metre, Per::SquareMetre, Per::Piece];
            Cell::chosen(per, usual.map(|p| prices::per_text(p, lang)), true)
        }
        false => Cell::text(per),
    };
    let from = match given {
        Some(name) => Cell::text(given_by(name, lang)),
        None => Cell::typed(price.source.clone(), true),
    };
    vec![
        Cell::text(name),
        Cell::typed(amount(&price), given.is_none()),
        per,
        from,
        Cell::typed(price.date.clone(), true),
        Cell::typed(money_of(&price, shop), true),
    ]
}

impl Values {
    /// These values, one below the other.
    pub fn plain(limits: Vec<Limit>) -> Values {
        Values {
            all: limits.into_iter().map(Of::Limit).collect(),
            ..Values::default()
        }
    }

    /// The prices of the kind of `material` as that of the material itself,
    /// where `shop` has one: it is the one that counts.
    pub fn of_material(mut self, material: &str, shop: &Shop) -> Values {
        if shop.materials.contains_key(material) {
            let own = |of: &Of| matches!(of, Of::Limit(l) if l.is_from_stock());
            for of in self.all.iter_mut().filter(|of| own(of)) {
                *of = Of::Material(material.to_owned());
            }
            self.all.dedup();
        }
        self
    }

    /// Every value under the heading of its area; only the first is open.
    pub fn all() -> Values {
        Values {
            all: Limit::ALL.iter().copied().map(Of::Limit).collect(),
            grouped: Some(vec![Group::Area(Area::Machining)]),
            ..Values::default()
        }
    }

    /// Shows the materials and the moneys `shop` has prices of, too.
    pub fn follow(&mut self, shop: &Shop) {
        self.all.retain(|of| matches!(of, Of::Limit(_)));
        let materials = shop.materials.keys().cloned().map(Of::Material);
        self.all.extend(materials);
        self.all.extend(shop.rates.keys().cloned().map(Of::Money));
    }

    /// Chooses `of` and opens its group.
    pub fn show(&mut self, of: Of) {
        let group = group_of(&of);
        let open = self.grouped.get_or_insert_with(Vec::new);
        if !open.contains(&group) {
            open.push(group);
        }
        self.chosen = Some(of);
    }

    fn lines(&self) -> Vec<Line> {
        let mut out = Vec::new();
        let mut group = None;
        for of in &self.all {
            let own = group_of(of);
            if self.grouped.is_some() && group != Some(own) {
                group = Some(own);
                out.push(Line::Heading(own));
            }
            out.push(Line::Value(of.clone()));
        }
        out
    }

    pub fn rows(&self) -> usize {
        self.lines().len()
    }

    /// The row of the chosen value.
    pub fn selected(&self) -> Option<usize> {
        let chosen = Line::Value(self.chosen.clone()?);
        self.lines().iter().position(|l| *l == chosen)
    }

    /// A click on a row: a value is chosen, a heading opens or closes.
    pub fn select(&mut self, row: Option<usize>) {
        match row.and_then(|r| self.lines().get(r).cloned()) {
            Some(Line::Value(of)) => self.chosen = Some(of),
            Some(Line::Heading(group)) => {
                let open = self.grouped.get_or_insert_with(Vec::new);
                match open.iter().position(|a| *a == group) {
                    Some(at) => drop(open.remove(at)),
                    None => open.push(group),
                }
            }
            None => self.chosen = None,
        }
    }

    pub fn sheet(&self, shop: &Shop, f: &NumberFormat, lang: Lang) -> Sheet {
        let open = |g: Group| self.grouped.as_ref().is_none_or(|o| o.contains(&g));
        let heading = |group: Group| {
            let name = match group {
                Group::Area(area) => area.key(),
                Group::Materials => "materials",
                Group::Money => "money",
            };
            let name = tr(lang, &format!("ma_{name}")).to_owned();
            SheetRow::folding(name, open(group))
        };
        let cells = |of: &Of| match of {
            Of::Limit(l) if !l.is_price() => {
                let given = self.given.get(l.about().key);
                let from = given.map(|name| given_by(name, lang));
                vec![
                    Cell::text(name(*l, lang)),
                    Cell::typed(number(*l, shop.get(*l), f), given.is_none()),
                    Cell::text(unit(*l, f)),
                    Cell::text(from.unwrap_or_else(|| source(shop, *l, lang))),
                ]
            }
            of => {
                let given = match of {
                    Of::Limit(l) => self.given.get(l.about().key),
                    _ => None,
                };
                price_cells(of, shop, name_of(of, lang), given, lang)
            }
        };
        let row = |line: &Line| match line {
            Line::Heading(group) => heading(*group),
            Line::Value(of) => SheetRow {
                hidden: !open(group_of(of)),
                ..SheetRow::of(cells(of))
            },
        };
        let heads = [
            "make_col_value_name",
            "make_col_value",
            "make_col_unit",
            "make_col_source",
            "make_col_date",
            "make_col_currency",
        ];
        Sheet {
            columns: heads.map(|k| tr(lang, k).to_owned()).to_vec(),
            rows: self.lines().iter().map(row).collect(),
        }
    }

    /// The user typed into a cell.
    pub fn set(
        &mut self,
        shop: &mut Shop,
        (row, column): (usize, usize),
        text: &str,
        f: &NumberFormat,
    ) -> Result<(), &'static str> {
        let Some(Line::Value(of)) = self.lines().get(row).cloned() else {
            return Err("err_make_cell");
        };
        let limit = match &of {
            Of::Limit(limit) if !of.is_price() => *limit,
            _ => return self.set_price(shop, of, column, text, f),
        };
        if column != VALUE || self.given.contains_key(limit.about().key) {
            return Err("err_make_cell");
        }
        self.chosen = Some(of);
        let unit = limit.about().unit;
        let old = held(unit, shop.get(limit));
        let q = shown(unit).unwrap_or(Q::Real);
        let new = f.parse_quantity_over(q, text, old);
        let new = new.map_err(|_| "err_make_number")?;
        if new == old {
            return Ok(());
        }
        let new = match unit {
            // A whole number of degrees stays one.
            Unit::Angle => (new.to_degrees() * 1e9).round() / 1e9,
            _ => new,
        };
        shop.set(limit, new).map_err(|_| "err_make_range")
    }

    /// The user typed into the row of a price.
    fn set_price(
        &mut self,
        shop: &mut Shop,
        of: Of,
        column: usize,
        text: &str,
        f: &NumberFormat,
    ) -> Result<(), &'static str> {
        let text = text.trim();
        let mut price = of.price(shop);
        let given = matches!(&of, Of::Limit(l) if self.given.contains_key(l.about().key));
        match column {
            VALUE if !given => {
                let amount = match text {
                    "" => None,
                    text => {
                        let old = price.amount.unwrap_or(0.0);
                        let new = f.parse_quantity_over(Q::Real, text, old);
                        Some(new.map_err(|_| "err_make_number")?)
                    }
                };
                let taken = of.set_amount(shop, amount);
                self.chosen = Some(of);
                return taken.then_some(()).ok_or("err_make_range");
            }
            UNIT if of.is_material() => {
                price.per = prices::per_of(text, Lang::default()).ok_or("err_make_per")?;
            }
            SOURCE if !given => price.source = text.to_owned(),
            DATE => price.date = text.to_owned(),
            MONEY => {
                let own = text == shop.currency;
                price.currency = if own { String::new() } else { text.to_owned() };
            }
            _ => return Err("err_make_cell"),
        }
        let taken = of.set_price(shop, price);
        self.chosen = Some(of);
        taken.then_some(()).ok_or("err_make_per")
    }

    /// Everything known of where the chosen value comes from; empty when
    /// none is chosen.
    pub fn origin(&self, shop: &Shop, f: &NumberFormat, lang: Lang) -> String {
        let limit = match &self.chosen {
            Some(Of::Limit(l)) if !l.is_price() => *l,
            Some(of) => {
                let key = match (of, of.is_material()) {
                    (Of::Money(_), _) => "make_origin_money",
                    (_, true) => "make_origin_material",
                    _ => "make_origin_price",
                };
                let values = [name_of(of, lang), shop.currency.clone()];
                return super::words::filled(tr(lang, key), &values);
            }
            None => return String::new(),
        };
        let about = limit.about();
        let from = match about.source {
            Source::Read(page) => page,
            Source::ToCheck => tr(lang, "make_source_check_long"),
            Source::Asked => "",
        };
        let usual = number(limit, about.default, f);
        let key = match shop.is_changed(limit) {
            true => "make_origin_own",
            false => "make_origin",
        };
        super::words::filled(
            tr(lang, key),
            &[name(limit, lang), usual, unit(limit, f), from.to_owned()],
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_value_is_typed_in_the_unit_shown_and_kept_in_that_of_the_shop() {
        let f = NumberFormat::default();
        let mut shop = Shop::default();
        let mut values = Values::plain(vec![Limit::MouldingDraft, Limit::MillSmallest]);
        values.set(&mut shop, (0, 1), "2", &f).unwrap();
        assert_eq!(shop.get(Limit::MouldingDraft), 2.0);
        values.set(&mut shop, (1, 1), "6 mm", &f).unwrap();
        assert_eq!(shop.get(Limit::MillSmallest), 6.0);
        assert_eq!(values.selected(), Some(1));
        let wrong = values.set(&mut shop, (1, 1), "-1", &f);
        assert_eq!(wrong, Err("err_make_range"));
        assert_eq!(values.set(&mut shop, (1, 0), "x", &f), Err("err_make_cell"));
    }

    #[test]
    fn a_price_is_typed_with_what_it_is_for_its_money_and_its_date() {
        // No program here: every text is its key.
        crate::i18n::set_texts(|_| None);
        let f = NumberFormat::default();
        let mut shop = Shop::default();
        let mut values = Values::plain(vec![Limit::PriceLight, Limit::MillRate]);
        let cell = |v: &Values, s: &Shop, at: (usize, usize)| {
            v.sheet(s, &f, Lang::En).rows[at.0].cells[at.1].text.clone()
        };
        assert_eq!(cell(&values, &shop, (0, VALUE)), "", "not known, not 0");
        values.set(&mut shop, (0, VALUE), "4.5", &f).unwrap();
        values
            .set(&mut shop, (0, UNIT), "3000 x 50 x 10", &f)
            .unwrap();
        values.set(&mut shop, (0, SOURCE), "an offer", &f).unwrap();
        values.set(&mut shop, (0, DATE), "2026-12-01", &f).unwrap();
        values.set(&mut shop, (0, MONEY), "USD", &f).unwrap();
        let price = shop.price(Limit::PriceLight);
        assert_eq!(price.per, Per::Stock([3000.0, 50.0, 10.0]));
        assert_eq!((price.amount, price.currency.as_str()), (Some(4.5), "USD"));
        assert_eq!(cell(&values, &shop, (0, DATE)), "2026-12-01");
        // A machine is paid by the hour.
        let hour = values.set(&mut shop, (1, UNIT), "kg", &f);
        assert_eq!(hour, Err("err_make_cell"));
        values.set(&mut shop, (0, VALUE), "", &f).unwrap();
        assert_eq!(shop.price(Limit::PriceLight).amount, None);
        // What a parameter gives is changed there.
        let given = ("mill_rate".to_owned(), "Rate".to_owned());
        values.given = [given].into();
        assert!(values.set(&mut shop, (1, VALUE), "60", &f).is_err());
    }

    #[test]
    fn headings_fold_their_values() {
        // No program here: every text is its key.
        crate::i18n::set_texts(|_| None);
        let mut values = Values::all();
        let (f, shop) = (NumberFormat::default(), Shop::default());
        let sheet = |v: &Values| v.sheet(&shop, &f, Lang::En);
        let before = sheet(&values);
        assert!(before.rows[0].heading && !before.rows[1].hidden);
        values.select(Some(0));
        let after = sheet(&values);
        assert!(after.rows[1].hidden);
        assert_eq!(after.rows.len(), before.rows.len());
        assert_eq!(host("https://a.page/b/c"), "a.page");
    }
}
