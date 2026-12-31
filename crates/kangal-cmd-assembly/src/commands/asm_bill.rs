// SPDX-License-Identifier: AGPL-3.0-or-later
//! Bill of Material of a product (`asm_bill`, docs/design/
//! product-drawing-options.md): what the product, or a sub-product picked,
//! is made of, by level or in all, sorted, and saved as a table. The rows
//! are those of `bill::rows`; the workspace keeps the structure current.
//! Of a part (`part_bill`, docs/design/market-items.md): the items of
//! catalogues its graphs use.

use super::absent_rows::{AbsentRows, ABSENT};
use super::kept_rows;
use crate::absent::Why;
use crate::bill::{self, Kind, Node, Row, Sort};
use crate::command::{
    Command, Cx, Field, FieldValue, FileRequest, Flow, ListRow, Pick, Request, SelFilter, SelItem,
};
use crate::i18n::{tr, Lang};
use crate::params::costing::PartCost;
use crate::price::Sum;
use crate::product::{component_of, is_root_item, root_item, view_id, ComponentId};
use crate::units::Quantity;

const COST: &str = "f_bom_cost";
const MASS: &str = "f_bom_mass";
const HIDDEN: &str = "f_bom_hidden";
/// The rows kept from one run to the next.
const KEPT: &[&str] = &["f_bom_kind", "f_bom_sort"];
/// The titles and types of the table saved: a file for other programs, in
/// English whatever the language of the window.
const TITLES: [&str; 15] = [
    "Level",
    "Quantity",
    "Part number",
    "Type",
    "Description",
    "Nomenclature",
    "Revision",
    "Maker",
    "Mass of one",
    "Mass of all",
    "Cost of one",
    "Cost of all",
    "Money",
    "Number",
    "Material",
];
const TYPES: [&str; 3] = ["Part", "Assembly", "Bought"];

#[derive(Default)]
pub struct BillOfMaterial {
    /// It lists what is bought for a part.
    of_part: bool,
    /// The sub-product listed; `None`: the product itself.
    product: Option<ComponentId>,
    kind: Kind,
    sort: Sort,
    nodes: Vec<Node>,
    /// What the product itself weighs in all.
    weighed: Sum,
    /// The components whose documents are not open: their rows have only
    /// the part number, and what is below them is not listed.
    absent: AbsentRows,
}

impl BillOfMaterial {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn of_part() -> Self {
        Self {
            of_part: true,
            ..Self::default()
        }
    }

    /// What is below the product listed.
    fn listed(&self) -> &[Node] {
        match self.product {
            Some(c) => bill::find(&self.nodes, c).map_or(&[][..], |n| &n.below),
            None => &self.nodes,
        }
    }

    fn list(&self) -> Vec<Row> {
        bill::rows(self.listed(), self.kind, self.sort)
    }

    /// The mass of what is listed, those the list leaves out included.
    fn weight(&self) -> Sum {
        let Some(c) = self.product else {
            return match self.of_part {
                true => bill::mass(&self.list()),
                false => self.weighed.clone(),
            };
        };
        let mut out = Sum::default();
        if let Some(n) = bill::find(&self.nodes, c) {
            match n.mass {
                Some(_) => out.add(n.mass, 1.0),
                None => out = bill::mass(&bill::rows(&n.below, Kind::FirstLevel, Sort::Tree)),
            }
        }
        out
    }

    fn look(&mut self, cx: &Cx) {
        let of: Vec<_> = self.product.map(|c| view_id(c, 0)).into_iter().collect();
        // A part that is not loaded is listed by its card.
        let away = |w: &Why| w.is_document() && *w != Why::Unloaded(false);
        self.absent = AbsentRows::which(cx, &of, |a| away(&a.why));
    }

    fn take(&mut self, cx: &Cx, item: &SelItem) {
        let (SelItem::Feature(f) | SelItem::Sub { feature: f, .. }) = item else {
            return;
        };
        if is_root_item(*f) {
            self.product = None;
            return;
        }
        let Some(p) = cx.doc.product() else {
            return;
        };
        let c = component_of(*f);
        // A part stands for the product that holds it.
        self.product = match crate::product::takes_components(p, view_id(c, 0)) {
            Ok(()) => Some(c),
            Err(_) => p.parent_of(c),
        };
    }
}

/// `12.50 EUR`; of what is known only in part, the least.
fn money(cost: &PartCost, lang: Lang) -> String {
    let known = format!("{:.2} {}", cost.sum.known, cost.currency);
    match cost.sum.whole() {
        Some(_) => known.trim_end().to_owned(),
        None => tr(lang, "bom_at_least").replacen("{}", known.trim_end(), 1),
    }
}

/// `0.124 kg`; of what is known only in part, the least.
fn mass(sum: &Sum, lang: Lang) -> String {
    let known = format!("{:.3} kg", sum.known);
    match sum.whole() {
        Some(_) => known,
        None if sum.known > 0.0 => tr(lang, "bom_at_least").replacen("{}", &known, 1),
        None => tr(lang, "bom_not_known").to_owned(),
    }
}

impl Command for BillOfMaterial {
    fn id(&self) -> &'static str {
        match self.of_part {
            true => "part_bill",
            false => "asm_bill",
        }
    }

    fn prompt(&self) -> &'static str {
        match self.of_part {
            true => "prompt_part_bill",
            false => "prompt_asm_bill",
        }
    }

    fn request(&self) -> Request {
        Request {
            pick: (!self.of_part).then_some(SelFilter::Component),
            point: false,
            dialog: true,
        }
    }

    fn begin(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        if !self.of_part {
            cx.doc.product().ok_or("err_asm_not_product")?;
        }
        kept_rows::recall(cx, self, KEPT);
        // The workspace fills it once the dialog is open.
        cx.constraints.structure.clear();
        if let Some(item) = cx.selection.first().cloned() {
            self.take(cx, &item);
        }
        self.look(cx);
        Ok(Flow::Continue)
    }

    fn sync(&mut self, cx: &mut Cx) {
        self.nodes = cx.constraints.structure.clone();
        self.weighed = cx.constraints.weighed.clone();
        self.look(cx);
    }

    fn fields(&self) -> Vec<Field> {
        let row = |key, value| Field { key, value };
        let list = self.list();
        let shown = self.product.map_or(root_item(), |c| view_id(c, 0));
        let mut out = vec![
            row(
                "f_component",
                FieldValue::Slot {
                    filled: Some(Pick::Feature(shown)),
                    active: true,
                },
            ),
            row(
                "f_bom_kind",
                FieldValue::Choice {
                    options: Kind::KEYS,
                    selected: self.kind.index(),
                },
            ),
            row(
                "f_bom_sort",
                FieldValue::Choice {
                    options: Sort::KEYS,
                    selected: self.sort.index(),
                },
            ),
            row(
                "f_bom_rows",
                FieldValue::List {
                    rows: list.len(),
                    selected: None,
                },
            ),
            row("f_bom_different", FieldValue::Count(list.len())),
        ];
        if self.kind != Kind::AllLevels {
            let total = list.iter().map(|r| r.quantity).sum();
            out.push(row("f_bom_total", FieldValue::Count(total)));
        }
        if !list.is_empty() {
            out.push(row(MASS, FieldValue::Text));
        }
        let hidden = list.iter().filter(|r| r.hidden > 0).count();
        if hidden > 0 {
            out.push(row(HIDDEN, FieldValue::Count(hidden)));
        }
        if bill::cost(self.listed()).sum.known > 0.0 || (self.of_part && !list.is_empty()) {
            out.push(row(COST, FieldValue::Text));
        }
        out.extend(self.absent.field());
        out.push(row(
            "f_bom_save",
            FieldValue::Button {
                enabled: !list.is_empty(),
            },
        ));
        if self.of_part {
            out.retain(|f| !matches!(f.key, "f_component" | "f_bom_kind"));
        }
        out
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        match (key, value) {
            ("f_component", FieldValue::Slot { filled: None, .. }) => self.product = None,
            ("f_bom_kind", FieldValue::Choice { selected, .. }) => {
                self.kind = Kind::from_index(selected)
            }
            ("f_bom_sort", FieldValue::Choice { selected, .. }) => {
                self.sort = Sort::from_index(selected)
            }
            _ => {}
        }
    }

    fn pick(&mut self, cx: &mut Cx, item: &SelItem) -> Flow {
        self.take(cx, item);
        self.look(cx);
        Flow::Continue
    }

    fn rows(&self, key: &str) -> Vec<ListRow> {
        if key == ABSENT {
            return self.absent.rows();
        }
        if key != "f_bom_rows" {
            return Vec::new();
        }
        self.list()
            .into_iter()
            .map(|r| {
                let mut text = "    ".repeat(r.level - 1);
                if let Some(number) = &r.line.number {
                    text += &format!("[{number}] ");
                }
                text += &format!("{} x {}", r.quantity, r.line.part_number);
                let line = &r.line;
                for more in [
                    &line.description,
                    &line.maker,
                    &line.revision,
                    &line.material,
                ] {
                    if !more.is_empty() {
                        text += &format!(", {more}");
                    }
                }
                let cost = r.cost_of_all();
                if cost.sum.known > 0.0 {
                    text += &format!(", {}", money(&cost, Lang::En));
                } else if r.bought {
                    text += &format!(", {}", tr(Lang::En, "bom_no_price"));
                }
                ListRow {
                    key: "",
                    items: Vec::new(),
                    text: Some(text),
                }
            })
            .collect()
    }

    fn text(&self, key: &str, lang: Lang) -> String {
        match key {
            COST => {
                let cost = bill::cost(self.listed());
                match cost.sum.known > 0.0 {
                    true => money(&cost, lang),
                    false => tr(lang, "bom_not_known").to_owned(),
                }
            }
            MASS => mass(&self.weight(), lang),
            _ => String::new(),
        }
    }

    fn row_help(&self, key: &str, lang: Lang) -> String {
        match key {
            COST if self.of_part => tr(lang, "f_bom_items_cost_help").to_owned(),
            COST => tr(lang, "f_bom_cost_help").to_owned(),
            _ => String::new(),
        }
    }

    fn press(&mut self, cx: &mut Cx, key: &str) -> Result<Flow, &'static str> {
        let list = self.list();
        if key == "f_bom_save" && !list.is_empty() {
            let name = match self.product.and_then(|c| bill::find(&self.nodes, c)) {
                Some(n) => n.line.part_number.clone(),
                None => cx.doc.state.name.clone(),
            };
            let mass = cx.options.reading_format().column(Quantity::Mass);
            cx.file_request = Some(FileRequest::Export {
                name: format!("{name} parts"),
                extension: "csv",
                bytes: bill::table(&list, &bill::cost(self.listed()), TITLES, TYPES, mass)
                    .into_bytes(),
            });
            cx.note = self.absent.note();
        }
        Ok(Flow::Continue)
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        kept_rows::remember(cx, self, KEPT);
        Ok(Flow::Finish)
    }
}
