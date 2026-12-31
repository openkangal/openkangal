// SPDX-License-Identifier: AGPL-3.0-or-later
//! Which rows of the specification tree are listed and in what order
//! (docs/design/interface-customize.md, "Tree"). The front end builds all
//! the rows as ever and draws the ones this returns, so the standard tree
//! is what comes out when nothing is chosen.

use super::{Interface, TreeAction};
use crate::i18n::tr;
use crate::session::Session;
use std::collections::BTreeMap;

/// What a row is, as far as listing it goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RowClass {
    /// Always listed, never moved (the part itself, a group's heading).
    Fixed,
    Feature,
    /// An origin plane.
    Plane,
    /// An axis or plane of an axis system.
    AxisPart,
    /// The Parameters node or a row below it.
    Parameters,
    Relations,
    /// The axis or an element of a sketch.
    SketchGeometry,
    SketchConstraint,
    Material,
}

/// One row of the tree before it is arranged.
#[derive(Clone, Debug)]
pub struct TreeRow {
    pub depth: usize,
    pub class: RowClass,
    pub name: String,
    /// Features of one kind have one word.
    pub kind: &'static str,
}

impl Session {
    /// Opens the tree's filter, and the tree when it was hidden; closes it
    /// again, which shows every row.
    pub(crate) fn toggle_tree_filter(&mut self) {
        let open = self.interface.tree_filter.is_none();
        self.interface.set_tree_filter(open.then(String::new));
        self.cx.display.tree |= open;
    }
}

impl Interface {
    fn lists(&self, class: RowClass) -> bool {
        match class {
            RowClass::Fixed | RowClass::Feature => true,
            RowClass::Plane => self.flag("tree_planes"),
            RowClass::AxisPart => self.flag("tree_axis_parts"),
            RowClass::Parameters => self.flag("tree_parameters"),
            RowClass::Relations => self.flag("tree_relations"),
            RowClass::SketchGeometry => self.flag("tree_sketch_geometry"),
            RowClass::SketchConstraint => self.flag("tree_sketch_constraints"),
            RowClass::Material => self.flag("tree_materials"),
        }
    }

    /// Does the tree show every row in the order it is built?
    pub fn standard_tree(&self) -> bool {
        self.choice("tree_order") == "history"
            && super::rows::ROWS
                .iter()
                .filter(|r| r.group == "if_g_lists")
                .all(|r| self.value(r) == r.default())
    }

    /// The rows to draw, as indices into `rows`: without what the user does
    /// not want listed, features in the chosen order among their siblings.
    pub fn tree_rows(&self, rows: &[TreeRow]) -> Vec<usize> {
        let kept: Vec<usize> = (0..rows.len())
            .filter(|&i| self.lists(rows[i].class))
            .collect();
        match self.choice("tree_order") {
            "name" => sorted(rows, &kept, &|r| (String::new(), natural(&r.name))),
            "kind" => sorted(rows, &kept, &|r| (r.kind.to_owned(), natural(&r.name))),
            _ => kept,
        }
    }
}

/// A name for sorting: lower case, numbers by value (`Pad.2` before
/// `Pad.10`).
fn natural(name: &str) -> String {
    let mut out = String::new();
    let mut digits = String::new();
    for c in name.to_lowercase().chars().chain(['\0']) {
        if c.is_ascii_digit() {
            digits.push(c);
            continue;
        }
        if !digits.is_empty() {
            out.push_str(&format!("{digits:0>12}"));
            digits.clear();
        }
        out.push(c);
    }
    out
}

type SortKey<'a> = &'a dyn Fn(&TreeRow) -> (String, String);

/// `kept` with the features among each parent's children sorted by `key`,
/// each taking its own rows along. Other rows stay at their place.
fn sorted(rows: &[TreeRow], kept: &[usize], key: SortKey) -> Vec<usize> {
    let mut out = Vec::with_capacity(kept.len());
    let mut at = 0;
    while at < kept.len() {
        let end = subtree(rows, kept, at);
        out.push(kept[at]);
        out.extend(children(rows, &kept[at + 1..end], key));
        at = end;
    }
    out
}

/// The end of the rows below the one at `at`.
fn subtree(rows: &[TreeRow], kept: &[usize], at: usize) -> usize {
    let depth = rows[kept[at]].depth;
    let below = kept[at + 1..]
        .iter()
        .take_while(|&&i| rows[i].depth > depth);
    at + 1 + below.count()
}

fn children(rows: &[TreeRow], below: &[usize], key: SortKey) -> Vec<usize> {
    let mut blocks: Vec<&[usize]> = Vec::new();
    let mut at = 0;
    while at < below.len() {
        let end = subtree(rows, below, at);
        blocks.push(&below[at..end]);
        at = end;
    }
    let is_feature = |b: &[usize]| rows[b[0]].class == RowClass::Feature;
    let mut features: Vec<&[usize]> = blocks.iter().copied().filter(|b| is_feature(b)).collect();
    features.sort_by_cached_key(|b| key(&rows[b[0]]));
    let mut features = features.into_iter();
    let mut out = Vec::with_capacity(below.len());
    for block in blocks {
        let block = if is_feature(block) {
            features.next().unwrap_or(block)
        } else {
            block
        };
        out.push(block[0]);
        out.extend(children(rows, &block[1..], key));
    }
    out
}

impl TreeAction {
    /// The word of the row `tree_depth`; `None` leaves the branches as a new
    /// document has them.
    pub fn of_depth(word: &str) -> Option<TreeAction> {
        word.parse().ok().map(TreeAction::Expand)
    }

    /// Is a branch at `depth` (0: the document) open after the action?
    pub fn opens(self, depth: usize) -> bool {
        match self {
            TreeAction::CollapseAll => depth == 0,
            TreeAction::Expand(levels) => depth < levels,
            TreeAction::ExpandAll => true,
        }
    }
}

impl Session {
    /// The feature names used more than once, in tree order, each once.
    pub fn duplicate_names(&self) -> Vec<String> {
        let mut count: BTreeMap<&str, usize> = BTreeMap::new();
        let features = &self.cx.doc.state.features;
        for f in features {
            *count.entry(&f.name).or_default() += 1;
        }
        let mut out: Vec<String> = Vec::new();
        for f in features {
            if count.get(f.name.as_str()).is_some_and(|n| *n > 1) && !out.contains(&f.name) {
                out.push(f.name.clone());
            }
        }
        out
    }

    /// Says in the status line which names are used more than once, and
    /// selects those features when no command is running.
    pub(crate) fn check_names(&mut self) {
        let double = self.duplicate_names();
        let lang = self.lang;
        if double.is_empty() {
            self.status_text = Some(tr(lang, "tree_names_unique").to_owned());
            return;
        }
        if self.active_id().is_none() {
            let features = &self.cx.doc.state.features;
            let of = features.iter().filter(|f| double.contains(&f.name));
            let items = of.map(|f| crate::command::SelItem::Feature(f.id)).collect();
            self.cx.selection = items;
            self.refresh();
        }
        let text = tr(lang, "tree_names_double").replace("{}", &double.join(", "));
        self.status_text = Some(text);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn row(depth: usize, class: RowClass, name: &str, kind: &'static str) -> TreeRow {
        TreeRow {
            depth,
            class,
            name: name.into(),
            kind,
        }
    }

    fn part() -> Vec<TreeRow> {
        use RowClass::*;
        vec![
            row(0, Fixed, "Part1", ""),
            row(1, Plane, "xy plane", "plane"),
            row(1, Parameters, "Parameters", ""),
            row(2, Parameters, "width", ""),
            row(1, Feature, "PartBody", "body"),
            row(2, Feature, "Pad.10", "pad"),
            row(3, Feature, "Sketch.2", "sketch"),
            row(4, SketchGeometry, "Line.1", ""),
            row(4, SketchConstraint, "Length.1", ""),
            row(2, Feature, "Hole.1", "hole"),
            row(2, Feature, "Pad.2", "pad"),
        ]
    }

    fn names(i: &Interface) -> Vec<String> {
        let rows = part();
        let order = i.tree_rows(&rows);
        order.into_iter().map(|k| rows[k].name.clone()).collect()
    }

    #[test]
    fn the_standard_tree_lists_every_row_in_its_order() {
        let i = Interface::default();
        assert!(i.standard_tree());
        assert_eq!(i.tree_rows(&part()), (0..part().len()).collect::<Vec<_>>());
    }

    #[test]
    fn rows_can_be_left_out_and_features_sorted_with_what_is_below_them() {
        let mut i = Interface::default();
        for key in ["tree_planes", "tree_parameters", "tree_sketch_constraints"] {
            assert!(i.set(key, &json!(false)));
        }
        assert!(!i.standard_tree());
        i.set("tree_order", &json!("name"));
        assert_eq!(
            names(&i),
            ["Part1", "PartBody", "Hole.1", "Pad.2", "Pad.10", "Sketch.2", "Line.1"]
        );
        i.set("tree_order", &json!("kind"));
        assert_eq!(names(&i)[2..5], ["Hole.1", "Pad.2", "Pad.10"]);
    }

    #[test]
    fn a_depth_opens_the_levels_above_it() {
        let a = TreeAction::of_depth("2").unwrap();
        assert!(a.opens(0) && a.opens(1) && !a.opens(2));
        assert_eq!(TreeAction::of_depth("all"), None);
        assert!(TreeAction::ExpandAll.opens(9));
        assert!(!TreeAction::CollapseAll.opens(1));
    }
}
