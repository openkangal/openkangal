// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the bills of material and balloons of a drawing take from a product
//! (docs/design/component-state.md, "Lists"): its rows by the switches of its
//! components, their numbers, and the texts a column can show. The number is
//! the one the product holds; a drawing keeps no numbering of its own.

use super::Workspace;
use crate::component_state::State;
use crate::drawing_bom::{self, BomRow};
use crate::numbering::reference_key;
use crate::price::Sum;
use crate::product::{component_of, part_of, Component, ComponentId, LinkKind, Product, Source};
use crate::session::Session;
use crate::units::UnitSystem;
use std::collections::BTreeMap;

/// How deep sub-products are followed: one that holds itself ends here.
const DEEPEST: usize = 16;

/// What a drawing takes from product `j`. All empty for a part.
#[derive(Default)]
pub(super) struct Bill {
    /// What is just below the product, one row for each part or product.
    pub rows: Vec<BomRow>,
    /// The row of each solid of the product.
    pub solid_rows: Vec<Option<usize>>,
    /// The rows of all levels, those of a sub-product after its own.
    pub levels: Vec<BomRow>,
    /// Every part at any level with its total quantity.
    pub recap: Vec<BomRow>,
}

/// One row while its components are gathered.
struct Found<'a> {
    row: BomRow,
    weighs: Sum,
    /// What is below it: the product that holds the list, and the list.
    below: Option<(&'a Product, &'a [Component])>,
}

/// A component of a row: as the view tells it, and the way to it below that.
struct At {
    shown: ComponentId,
    path: Vec<ComponentId>,
    row: usize,
}

#[derive(Default)]
struct Rows<'a> {
    found: Vec<Found<'a>>,
    at: Vec<At>,
}

/// Where a list is gathered from.
#[derive(Clone, Default)]
struct Below {
    /// The component of the product at the top whose document it is in.
    shown: Option<ComponentId>,
    path: Vec<ComponentId>,
    depth: usize,
}

impl Workspace {
    pub(super) fn bill_of(&self, j: usize, units: Option<UnitSystem>) -> Bill {
        let s = &self.docs[j].session;
        let Some(p) = s.cx.doc.product() else {
            return Bill::default();
        };
        let top = self.gathered(p, &p.components, Below::default(), units);
        let mut levels = Vec::new();
        self.levels_into(&top, 0, units, &mut levels);
        let mut recap = Vec::new();
        self.recap_into(p, &p.components, 0, units, &mut recap);
        Bill {
            solid_rows: rows_of_solids(s, p, &top.at),
            rows: top.found.into_iter().map(Found::finished).collect(),
            levels,
            recap: recap.into_iter().map(Found::finished).collect(),
        }
    }

    /// The product component `c` shows, when it is one and open.
    fn open_product(&self, c: &Component) -> Option<&Product> {
        let j = self.index_shown(c)?;
        self.docs[j].session.cx.doc.product()
    }

    /// The rows of `list`, equal components in one, in the order they come.
    fn gathered<'a>(
        &'a self,
        p: &'a Product,
        list: &'a [Component],
        from: Below,
        units: Option<UnitSystem>,
    ) -> Rows<'a> {
        let mut out = Rows::default();
        self.gather(p, list, from, units, &mut out);
        out
    }

    fn gather<'a>(
        &'a self,
        p: &'a Product,
        list: &'a [Component],
        from: Below,
        units: Option<UnitSystem>,
        out: &mut Rows<'a>,
    ) {
        if from.depth > DEEPEST {
            return;
        }
        for c in list.iter().filter(|c| State::TOP.below(c).listed) {
            let mut here = from.clone();
            here.depth += 1;
            if here.shown.is_some() {
                here.path.push(c.id);
            }
            let below = match &c.source {
                Source::Component { components, .. } => Some((p, &components[..])),
                Source::Document(_) => (self.open_product(c)).map(|sub| (sub, &sub.components[..])),
            };
            if let Some((holder, list)) = below.filter(|(_, list)| c.lifted && !list.is_empty()) {
                if c.document().is_some() {
                    here.shown.get_or_insert(c.id);
                }
                self.gather(holder, list, here, units, out);
                continue;
            }
            let key = reference_key(c);
            let row = out.found.iter().position(|f| f.row.key == key);
            let row = row.unwrap_or_else(|| {
                // The numbers of another product are not of this list.
                let foreign = from.shown.is_some();
                out.found.push(Found {
                    row: self.row_of(p, c, key, foreign, units),
                    weighs: Sum::default(),
                    below,
                });
                out.found.len() - 1
            });
            out.found[row].count(self.weigh_component(c, from.depth), units);
            out.at.push(At {
                shown: here.shown.unwrap_or(c.id),
                path: here.path,
                row,
            });
        }
    }

    /// The row of `c` before anything is counted.
    fn row_of(
        &self,
        p: &Product,
        c: &Component,
        key: String,
        foreign: bool,
        units: Option<UnitSystem>,
    ) -> BomRow {
        BomRow {
            part_number: self.reference_of(p, c),
            product: match c.document() {
                Some(id) => p.link(id).is_some_and(|l| l.kind == LinkKind::Product),
                None => true,
            },
            number: c.number.clone().filter(|_| !foreign),
            texts: self.texts_of(c, units),
            key,
            ..BomRow::default()
        }
    }

    /// What a column can say of `c`: the properties of its document.
    fn texts_of(&self, c: &Component, units: Option<UnitSystem>) -> BTreeMap<String, String> {
        let mut out = BTreeMap::new();
        if let Some(j) = self.index_shown(c) {
            let of = &self.docs[j].session.cx.doc.state.properties;
            out = of.custom.clone();
            let own = [
                (drawing_bom::DESCRIPTION, of.description.clone()),
                (drawing_bom::NOMENCLATURE, of.nomenclature.clone()),
                (drawing_bom::REVISION, of.revision.clone()),
                (
                    drawing_bom::MATERIAL,
                    self.material_of(j).or_else(|| of.material.clone()),
                ),
            ];
            for (name, text) in own {
                if let Some(text) = text {
                    out.insert(name.to_owned(), text);
                }
            }
        }
        if let Some(card) = self.card_shown(c).filter(|_| self.index_shown(c).is_none()) {
            out = card.custom.clone();
            let own = [
                (drawing_bom::DESCRIPTION, &card.description),
                (drawing_bom::NOMENCLATURE, &card.nomenclature),
                (drawing_bom::REVISION, &card.revision),
                (drawing_bom::MATERIAL, &card.material),
            ];
            out.extend(own.map(|(name, text)| (name.to_owned(), text.clone())));
        }
        if let Some(kg) = self.weigh_component(c, 0).whole() {
            let text = crate::drawing_template::mass_text(kg, units);
            out.insert(drawing_bom::MASS.to_owned(), text);
        }
        out.retain(|_, text| !text.is_empty());
        out
    }

    fn levels_into(
        &self,
        rows: &Rows,
        level: usize,
        units: Option<UnitSystem>,
        out: &mut Vec<BomRow>,
    ) {
        for f in &rows.found {
            out.push(BomRow {
                level,
                ..f.row.clone()
            });
            let Some((p, list)) = f.below.filter(|_| level < DEEPEST) else {
                continue;
            };
            // Numbers a sub-product's document gave are its own.
            let from = Below {
                depth: level + 1,
                ..Below::default()
            };
            self.levels_into(&self.gathered(p, list, from, units), level + 1, units, out);
        }
    }

    /// Every part below `list` at any level. Products are gone through, not
    /// listed; one that is not open is listed as it is linked.
    fn recap_into<'a>(
        &'a self,
        p: &'a Product,
        list: &'a [Component],
        depth: usize,
        units: Option<UnitSystem>,
        out: &mut Vec<Found<'a>>,
    ) {
        if depth > DEEPEST {
            return;
        }
        for c in list.iter().filter(|c| State::TOP.below(c).listed) {
            let below = match &c.source {
                Source::Component { components, .. } => Some((p, &components[..])),
                Source::Document(_) => (self.open_product(c)).map(|sub| (sub, &sub.components[..])),
            };
            if let Some((holder, list)) = below {
                self.recap_into(holder, list, depth + 1, units, out);
                continue;
            }
            let key = reference_key(c);
            let known = out.iter().position(|f| f.row.key == key);
            let row = known.unwrap_or_else(|| {
                out.push(Found {
                    row: self.row_of(p, c, key, true, units),
                    weighs: Sum::default(),
                    below: None,
                });
                out.len() - 1
            });
            out[row].count(self.weigh_component(c, depth), units);
        }
    }
}

impl Found<'_> {
    fn count(&mut self, weighs: Sum, units: Option<UnitSystem>) {
        self.row.quantity += 1;
        self.weighs.known += weighs.known;
        self.weighs.unknown += weighs.unknown;
        let texts = &mut self.row.texts;
        match self.weighs.whole() {
            Some(kg) => {
                let text = crate::drawing_template::mass_text(kg, units);
                texts.insert(drawing_bom::MASS_OF_ALL.to_owned(), text);
            }
            None => {
                texts.remove(drawing_bom::MASS_OF_ALL);
            }
        }
    }

    fn finished(self) -> BomRow {
        self.row
    }
}

/// The row of each solid the view of product `p` holds: that of its
/// component, or of the nearest one above it that has a row.
fn rows_of_solids(s: &Session, p: &Product, at: &[At]) -> Vec<Option<usize>> {
    let row = |shape: &crate::build::Shape| {
        let path = (s.cx.constraints.paths).path(part_of(shape.feature));
        let mut c = Some(component_of(shape.feature));
        while let Some(shown) = c {
            let of = |a: &&At| a.shown == shown && path.starts_with(&a.path);
            if let Some(a) = at.iter().find(of) {
                return Some(a.row);
            }
            c = p.parent_of(shown);
        }
        None
    };
    s.cx.build.shapes.iter().map(row).collect()
}
