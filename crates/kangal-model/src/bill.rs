// SPDX-License-Identifier: AGPL-3.0-or-later
//! The bill of material of a product (docs/design/
//! product-drawing-options.md): its structure as the workspace finds it
//! through the open documents, and the rows a list makes of it.

use crate::item::Bought;
use crate::params::costing::PartCost;
use crate::product::ComponentId;
use kangal_base::price::Sum;
use kangal_base::sorting::{by_name, by_number};

/// One component and what is below it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Node {
    /// Its id, when it is a component of the product itself (not one
    /// inside the document of a sub-product).
    pub component: Option<ComponentId>,
    /// The same for every instance of one document, or of one component of
    /// the product's own by its name.
    pub key: String,
    pub line: Line,
    /// It is a product, even when nothing below it is known.
    pub product: bool,
    /// What one of it costs (docs/design/cost.md, "Part lists"): of a
    /// product, all below it; of a part, without what is bought with it.
    pub cost: PartCost,
    pub below: Vec<Node>,
    /// The items of catalogues a part uses (docs/design/market-items.md).
    pub with: Vec<Node>,
    /// It is such an item.
    pub bought: bool,
    /// So many more of it beside this one.
    pub more: usize,
    /// Of one, kg; none: not known.
    pub mass: Option<f64>,
    /// The view does not draw it; it is counted all the same.
    pub hidden: bool,
    /// Lists count what is below it in its place, where that is known.
    pub lifted: bool,
}

impl Node {
    /// What one of it costs with all that is bought with it.
    pub fn cost_in_all(&self) -> PartCost {
        let mut out = self.cost.clone();
        out.add(&cost(&self.with), 1.0);
        out
    }

    /// An item a part uses. What it costs is of one line.
    pub fn of_item(b: &Bought) -> Node {
        let cost = match b.cost() {
            Some(v) => PartCost::known(v, &b.price.currency),
            None => PartCost::unknown(),
        };
        let part_number = match b.order.is_empty() {
            true => b.name.clone(),
            false => b.order.clone(),
        };
        let description = [&b.name, &b.measure()]
            .into_iter()
            .filter(|t| !t.is_empty() && **t != part_number)
            .cloned()
            .collect::<Vec<_>>();
        Node {
            key: format!("item:{}:{}:{}", b.maker, b.order, b.name),
            line: Line {
                part_number,
                description: description.join(", "),
                nomenclature: b.kind.clone(),
                maker: b.maker.clone(),
                ..Line::default()
            },
            cost,
            bought: true,
            more: b.pieces().saturating_sub(1),
            // Of one sold by the metre the mass is that of a whole one.
            mass: b.mass.filter(|_| b.is_pieces()),
            ..Node::default()
        }
    }
}

/// What a row says of its part or product.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Line {
    pub part_number: String,
    pub description: String,
    pub nomenclature: String,
    pub revision: String,
    /// Who sells it; empty: not known, or made here.
    pub maker: String,
    /// The number Generate Numbering gave it (`Product::number_of`).
    pub number: Option<String>,
    /// What its bodies are made of.
    pub material: String,
}

/// What the list holds.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Kind {
    /// What is just below the product.
    #[default]
    FirstLevel,
    /// Every level, a sub-product's rows after its own, further in.
    AllLevels,
    /// Every part at any level with its total number.
    Totals,
}

impl Kind {
    pub const KEYS: &'static [&'static str] = &["bom_first_level", "bom_all_levels", "bom_totals"];

    pub fn index(self) -> usize {
        self as usize
    }

    pub fn from_index(i: usize) -> Self {
        [Kind::FirstLevel, Kind::AllLevels, Kind::Totals][i.min(2)]
    }
}

/// How the rows of one level are sorted.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Sort {
    /// As they come in the tree.
    #[default]
    Tree,
    PartNumber,
    /// The most first.
    Quantity,
    /// By the numbers Generate Numbering gave.
    Number,
}

impl Sort {
    pub const KEYS: &'static [&'static str] = &[
        "bom_sort_tree",
        "bom_sort_number",
        "bom_sort_quantity",
        "bom_sort_given",
    ];

    pub fn index(self) -> usize {
        self as usize
    }

    pub fn from_index(i: usize) -> Self {
        [Sort::Tree, Sort::PartNumber, Sort::Quantity, Sort::Number][i.min(3)]
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    /// 1 just below the product.
    pub level: usize,
    pub quantity: usize,
    pub product: bool,
    pub bought: bool,
    pub line: Line,
    /// Of one.
    pub cost: PartCost,
    /// Of one, kg; none: not known, or not the same for each.
    pub mass: Option<f64>,
    /// Of all of the row.
    pub weighs: Sum,
    /// So many of them the view does not draw.
    pub hidden: usize,
}

impl Row {
    /// Of all of the row.
    pub fn cost_of_all(&self) -> PartCost {
        let mut out = PartCost::default();
        out.add(&self.cost, self.quantity as f64);
        out
    }
}

/// What `nodes` cost together. One whose cost is not known makes it the
/// least they cost.
pub fn cost(nodes: &[Node]) -> PartCost {
    let mut out = PartCost::default();
    for n in nodes {
        out.add(&n.cost_in_all(), 1.0 + n.more as f64);
    }
    out
}

/// What `rows` weigh together, kg, as far as it is known.
pub fn mass(rows: &[Row]) -> Sum {
    let mut out = Sum::default();
    for r in rows.iter().filter(|r| r.level == 1) {
        out.known += r.weighs.known;
        out.unknown += r.weighs.unknown;
    }
    out
}

/// The node of component `c` of the product itself.
pub fn find(nodes: &[Node], c: ComponentId) -> Option<&Node> {
    nodes.iter().find_map(|n| {
        if n.component == Some(c) {
            Some(n)
        } else {
            find(&n.below, c)
        }
    })
}

/// The rows of a list of `nodes`: equal ones of one level are one row.
pub fn rows(nodes: &[Node], kind: Kind, sort: Sort) -> Vec<Row> {
    let mut out = Vec::new();
    if kind == Kind::Totals {
        let mut parts = Vec::new();
        leaves(nodes, &mut parts);
        level(&parts, kind, sort, 1, &mut out);
    } else {
        level(&counted(nodes), kind, sort, 1, &mut out);
    }
    out
}

/// The nodes a list of `nodes` has rows for: what is below a lifted one in
/// its place.
fn counted(nodes: &[Node]) -> Vec<&Node> {
    let mut out = Vec::new();
    for n in nodes {
        match n.lifted && !n.below.is_empty() {
            true => out.extend(counted(&n.below)),
            false => out.push(n),
        }
    }
    out
}

/// The parts below `nodes`; a product nothing is known of counts as one.
fn leaves<'a>(nodes: &'a [Node], out: &mut Vec<&'a Node>) {
    for n in counted(nodes) {
        if n.below.is_empty() {
            out.push(n);
            leaves(&n.with, out);
        } else {
            leaves(&n.below, out);
        }
    }
}

/// The nodes of one row.
struct Group<'a> {
    node: &'a Node,
    quantity: usize,
    weighs: Sum,
    /// Each weighs as much as the first.
    same: bool,
    hidden: usize,
}

impl<'a> Group<'a> {
    fn of(node: &'a Node) -> Group<'a> {
        Group {
            node,
            quantity: 0,
            weighs: Sum::default(),
            same: true,
            hidden: 0,
        }
    }

    fn take(&mut self, n: &Node) {
        let many = 1 + n.more;
        self.quantity += many;
        self.weighs.add(n.mass, many as f64);
        self.same &= n.mass == self.node.mass;
        if n.hidden {
            self.hidden += many;
        }
    }
}

fn level(nodes: &[&Node], kind: Kind, sort: Sort, depth: usize, out: &mut Vec<Row>) {
    let mut groups: Vec<Group> = Vec::new();
    for &n in nodes {
        let i = groups.iter().position(|g| g.node.key == n.key);
        let i = i.unwrap_or_else(|| {
            groups.push(Group::of(n));
            groups.len() - 1
        });
        groups[i].take(n);
    }
    match sort {
        Sort::Tree => {}
        Sort::PartNumber => {
            groups.sort_by(|a, b| by_name(&a.node.line.part_number, &b.node.line.part_number))
        }
        Sort::Quantity => groups.sort_by_key(|g| std::cmp::Reverse(g.quantity)),
        Sort::Number => groups.sort_by(|a, b| {
            let of = |g: &Group| g.node.line.number.clone();
            by_number(of(a).as_deref(), of(b).as_deref())
        }),
    }
    for Group {
        node: n,
        quantity,
        weighs,
        same,
        hidden,
    } in groups
    {
        out.push(Row {
            level: depth,
            quantity,
            product: n.product,
            bought: n.bought,
            line: n.line.clone(),
            // In a list of all parts what is bought with one has its own row.
            cost: match kind {
                Kind::Totals => n.cost.clone(),
                _ => n.cost_in_all(),
            },
            mass: n.mass.filter(|_| same),
            weighs,
            hidden,
        });
        if kind == Kind::AllLevels {
            let below: Vec<&Node> = counted(&n.below).into_iter().chain(&n.with).collect();
            level(&below, kind, sort, depth + 1, out);
        }
    }
}

/// `12.50`, `at least 12.50`, or nothing.
fn money(cost: &PartCost) -> String {
    match cost.sum.whole() {
        Some(whole) => format!("{whole:.2}"),
        None if cost.sum.known > 0.0 => format!("at least {:.2}", cost.sum.known),
        None => String::new(),
    }
}

/// A mass of a unit of `one` kg, to a thousandth of it, or nothing.
fn mass_in(one: f64, mass: Option<f64>) -> String {
    mass.map_or_else(String::new, |v| format!("{:.3}", v / one))
}

/// The rows as comma separated values under `titles` (level, quantity,
/// part number, type, description, nomenclature, revision, maker, mass of one
/// and of all, cost of one and of all, money, number, material) and the names of a part, a
/// product and a bought item. A cost that is only known in part is written as
/// the least it is; `total` ends the list where anything is known of it.
/// Masses are in the unit `mass`: its sign, which goes into their heads, and
/// the kilograms in it.
pub fn table(
    rows: &[Row],
    total: &PartCost,
    titles: [&str; 15],
    types: [&str; 3],
    mass: (&str, f64),
) -> String {
    let cell = |t: &str| {
        if t.contains([',', '"', '\n', ';']) {
            format!("\"{}\"", t.replace('"', "\"\""))
        } else {
            t.to_owned()
        }
    };
    let mut heads = titles.map(cell);
    for head in &mut heads[8..10] {
        *head += &format!(" ({})", mass.0);
    }
    let mut out = heads.join(",") + "\n";
    for r in rows {
        let ty = match (r.bought, r.product) {
            (true, _) => types[2],
            (_, true) => types[1],
            _ => types[0],
        };
        let cells = [
            r.level.to_string(),
            r.quantity.to_string(),
            cell(&r.line.part_number),
            cell(ty),
            cell(&r.line.description),
            cell(&r.line.nomenclature),
            cell(&r.line.revision),
            cell(&r.line.maker),
            mass_in(mass.1, r.mass),
            mass_in(mass.1, r.weighs.whole()),
            money(&r.cost),
            money(&r.cost_of_all()),
            cell(&r.cost.currency),
            cell(r.line.number.as_deref().unwrap_or_default()),
            cell(&r.line.material),
        ];
        out += &(cells.join(",") + "\n");
    }
    if total.sum.known > 0.0 {
        // Up to the money, which the number and the material come after.
        let empty = ",".repeat(titles.len() - 5);
        let money = [money(total), cell(&total.currency)];
        out += &format!("Total{empty},{},,\n", money.join(","));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn part(key: &str) -> Node {
        Node {
            key: key.into(),
            line: Line {
                part_number: key.into(),
                ..Line::default()
            },
            ..Node::default()
        }
    }

    /// A gearbox: a housing, two bearing units of a ring and eight balls,
    /// and four screws, one of them in each unit too.
    #[test]
    fn a_gearbox_is_listed_by_level_and_in_all() {
        let unit = Node {
            product: true,
            below: std::iter::once(part("Ring"))
                .chain((0..8).map(|_| part("Ball")))
                .chain([part("Screw M6")])
                .collect(),
            ..part("Bearing unit")
        };
        let mut nodes = vec![part("Housing"), unit.clone(), unit];
        nodes.extend((0..4).map(|_| part("Screw M6")));
        let short = |rows: Vec<Row>| -> Vec<(usize, usize, String)> {
            rows.into_iter()
                .map(|r| (r.level, r.quantity, r.line.part_number))
                .collect()
        };
        let first = short(rows(&nodes, Kind::FirstLevel, Sort::Tree));
        assert_eq!(first.len(), 3);
        assert_eq!(first[1], (1, 2, "Bearing unit".into()));
        let all = short(rows(&nodes, Kind::AllLevels, Sort::Tree));
        assert_eq!(all[2], (2, 1, "Ring".into()));
        assert_eq!(all[3], (2, 8, "Ball".into()), "in one unit");
        let total = short(rows(&nodes, Kind::Totals, Sort::Quantity));
        assert_eq!(total[0], (1, 16, "Ball".into()));
        assert_eq!(total[1], (1, 6, "Screw M6".into()));
        let text = table(
            &rows(&nodes, Kind::FirstLevel, Sort::PartNumber),
            &cost(&nodes),
            [
                "Level",
                "Quantity",
                "Part number",
                "Type",
                "a",
                "b",
                "c",
                "Maker",
                "Mass",
                "Mass of all",
                "One",
                "All",
                "Money",
                "Number",
                "Material",
            ],
            ["Part", "Assembly", "Bought"],
            ("lb", 0.453_592_37),
        );
        let heads = text.lines().next().unwrap();
        assert!(heads.contains("Mass (lb),Mass of all (lb),One"), "{heads}");
        assert!(
            text.contains("\n1,2,Bearing unit,Assembly,,,,,,,"),
            "{text}"
        );
    }

    /// A housing at 20, two units of eight balls at 0.25 and a ring at 3,
    /// four screws nobody has a price of.
    #[test]
    fn one_part_without_a_price_makes_the_sum_the_least_it_costs() {
        let at = |key: &str, price: Option<f64>| {
            let mut out = part(key);
            out.cost.currency = "EUR".into();
            out.cost.sum.add(price, 1.0);
            out
        };
        let mut below = vec![at("Ring", Some(3.0))];
        below.extend((0..8).map(|_| at("Ball", Some(0.25))));
        let unit = Node {
            product: true,
            cost: cost(&below),
            below,
            ..part("Bearing unit")
        };
        assert_eq!(unit.cost.sum.whole(), Some(5.0));
        let mut nodes = vec![at("Housing", Some(20.0)), unit.clone(), unit];
        assert_eq!(cost(&nodes).sum.whole(), Some(30.0));
        nodes.extend((0..4).map(|_| at("Screw M6", None)));
        let all = cost(&nodes);
        assert_eq!((all.sum.whole(), all.sum.known), (None, 30.0));
        let rows = rows(&nodes, Kind::FirstLevel, Sort::Tree);
        assert_eq!(rows[1].cost_of_all().sum.whole(), Some(10.0));
        assert_eq!(rows[2].cost_of_all().sum.whole(), None);
        let heads = [
            "", "", "", "", "", "", "", "", "", "", "One", "All", "Money", "", "",
        ];
        let text = table(
            &rows,
            &all,
            heads,
            ["Part", "Assembly", "Bought"],
            ("kg", 1.0),
        );
        assert!(text.contains(",5.00,10.00,EUR,,\n"), "{text}");
        assert!(text.contains("Screw M6,Part,,,,,,,,,"), "{text}");
        assert!(
            text.ends_with("Total,,,,,,,,,,,at least 30.00,EUR,,\n"),
            "{text}"
        );
        // Another money is not added up.
        let mut other = at("Bolt", Some(1.0));
        other.cost.currency = "USD".into();
        let two = cost(&[at("Housing", Some(20.0)), other]);
        assert_eq!((two.sum.whole(), two.sum.known), (None, 20.0));
    }

    /// A frame of two brackets, each with four screws at 0.1 and 2.4 m of a
    /// tube at 8 a metre.
    #[test]
    fn what_a_part_uses_is_bought_with_it() {
        use kangal_base::price::{Per, Price};
        let item = |name: &str, count: f64, amount: f64, per: Per| Bought {
            name: name.into(),
            order: format!("{name}-1"),
            maker: "X".into(),
            count,
            mass: Some(0.01),
            price: Price {
                currency: "EUR".into(),
                ..Price::new(amount, per)
            },
            ..Bought::default()
        };
        let screw = Node::of_item(&item("M6x20", 4.0, 0.1, Per::Piece));
        let tube = Node::of_item(&item("T20", 2.4, 8.0, Per::Metre));
        assert_eq!(tube.line.description, "T20, 2.4 m");
        let mut bracket = part("Bracket");
        bracket.cost.currency = "EUR".into();
        bracket.cost.sum.add(Some(10.0), 1.0);
        bracket.with = vec![screw, tube];
        let nodes = vec![bracket.clone(), bracket];
        let whole = |v: Option<f64>| (v.unwrap() * 1e6).round() / 1e6;
        assert_eq!(whole(cost(&nodes).sum.whole()), 59.2);
        let first = rows(&nodes, Kind::FirstLevel, Sort::Tree);
        assert_eq!(first.len(), 1);
        assert_eq!(whole(first[0].cost_of_all().sum.whole()), 59.2);
        let levels = rows(&nodes, Kind::AllLevels, Sort::Tree);
        assert_eq!((levels[1].level, levels[1].quantity), (2, 4));
        let all = rows(&nodes, Kind::Totals, Sort::Tree);
        let short: Vec<(usize, &str)> = (all.iter())
            .map(|r| (r.quantity, r.line.part_number.as_str()))
            .collect();
        assert_eq!(short, [(2, "Bracket"), (8, "M6x20-1"), (2, "T20-1")]);
        assert_eq!(whole(all[0].cost_of_all().sum.whole()), 20.0);
        let sum = mass(&all);
        assert_eq!((whole(Some(sum.known)), sum.unknown), (0.08, 4));
    }

    /// Of the frame, two gearboxes, each of a case at 3 kg, four bolts at
    /// 0.02 and a kit of two seals at 0.01 and four bolts, the kit lifted.
    fn frame() -> Vec<Node> {
        let at = |key: &str, mass: f64| Node {
            mass: Some(mass),
            ..part(key)
        };
        let times = |n: Node, k: usize| std::iter::repeat_n(n, k);
        let kit = Node {
            product: true,
            lifted: true,
            below: times(at("Seal", 0.01), 2)
                .chain(times(at("Bolt", 0.02), 4))
                .collect(),
            ..at("Kit", 0.1)
        };
        let gearbox = Node {
            product: true,
            below: std::iter::once(at("Case", 3.0))
                .chain(times(at("Bolt", 0.02), 4))
                .chain([kit])
                .collect(),
            ..at("Gearbox", 3.18)
        };
        std::iter::once(at("Frame", 5.2))
            .chain(times(gearbox, 2))
            .collect()
    }

    fn short(rows: &[Row]) -> Vec<(&str, usize)> {
        let rows = rows.iter();
        rows.map(|r| (r.line.part_number.as_str(), r.quantity))
            .collect()
    }

    #[test]
    fn a_lifted_kit_counts_in_what_holds_it() {
        let nodes = frame();
        let first = rows(&nodes, Kind::FirstLevel, Sort::Tree);
        assert_eq!(short(&first), [("Frame", 1), ("Gearbox", 2)]);
        assert!((mass(&first).whole().unwrap() - 11.56).abs() < 1e-9);
        let within = rows(&nodes[1].below, Kind::FirstLevel, Sort::Tree);
        assert_eq!(short(&within), [("Case", 1), ("Bolt", 8), ("Seal", 2)]);
        let all = rows(&nodes, Kind::Totals, Sort::Tree);
        let want = [("Frame", 1), ("Case", 2), ("Bolt", 16), ("Seal", 4)];
        assert_eq!(short(&all), want);
        assert!((mass(&all).whole().unwrap() - 11.56).abs() < 1e-9);
        // Six bolts beside them.
        let mut more = nodes;
        let bolt = more[1].below[1].clone();
        more.extend(std::iter::repeat_n(bolt, 6));
        let all = rows(&more, Kind::Totals, Sort::Tree);
        assert_eq!(short(&all)[2], ("Bolt", 22));
        assert!((mass(&all).whole().unwrap() - 11.68).abs() < 1e-9);
    }

    #[test]
    fn rows_go_by_their_numbers_and_tell_of_hidden_ones() {
        let numbered = |key: &str, number: Option<&str>| {
            let mut out = part(key);
            out.line.number = number.map(str::to_owned);
            out
        };
        let mut nodes = vec![
            numbered("Cap", None),
            numbered("Bolt", Some("P-10")),
            numbered("Case", Some("P-9")),
            numbered("Bolt", Some("P-10")),
        ];
        nodes[3].hidden = true;
        nodes[3].mass = Some(0.02);
        let list = rows(&nodes, Kind::FirstLevel, Sort::Number);
        assert_eq!(short(&list), [("Case", 1), ("Bolt", 2), ("Cap", 1)]);
        assert_eq!((list[0].hidden, list[1].hidden), (0, 1));
        // One of the two bolts has no mass.
        assert_eq!((list[1].mass, list[1].weighs.whole()), (None, None));
        assert_eq!(list[1].weighs.known, 0.02);
    }
}
