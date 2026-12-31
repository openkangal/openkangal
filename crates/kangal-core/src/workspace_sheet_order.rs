// SPDX-License-Identifier: AGPL-3.0-or-later
//! Files for the Cutter (docs/design/sheet-order.md): the sheet metal of the
//! product or part in front, how many of each it takes, and a file for each.

use super::Workspace;
use crate::bill::Node;
use crate::command::FileRequest;
use crate::export::dxf::cut::write_cut;
use crate::export::names::{from_pattern, Names};
use crate::export::zip::write_stored;
use crate::i18n::{tr, Lang};
use crate::material::density_of;
use crate::sheet_metal::{
    body_sheet, cut_piece, not_in_flat, sheet_bodies, CutAsk, CutPiece, Forms,
};
use crate::sheet_order::{beside, table, Bridge, Order, Outcome, Piece, Since};
use crate::shop_notes::OrderedPiece;
use kangal_kernel::sheet::{BendRecord, FlatPattern};

/// How often each part is in what is in front.
struct Counted {
    key: String,
    name: String,
    number: String,
    count: usize,
}

/// Adds the parts below `nodes`, `times` of each.
fn count(nodes: &[Node], times: usize, out: &mut Vec<Counted>) {
    for n in nodes {
        let times = times * (1 + n.more);
        if n.product || !n.below.is_empty() {
            count(&n.below, times, out);
            continue;
        }
        match out.iter_mut().find(|c| c.key == n.key) {
            Some(c) => c.count += times,
            None => out.push(Counted {
                key: n.key.clone(),
                name: n.line.part_number.clone(),
                number: n.line.number.clone().unwrap_or_default(),
                count: times,
            }),
        }
    }
}

/// What the shop would make otherwise: the lines, the bends, the metal.
fn print_of(flat: &FlatPattern, drawn: &CutPiece, material: Option<&str>) -> String {
    let part = &flat.part;
    let bend = |b: &BendRecord| format!("{:.4} {:.4} {:?}", b.angle, b.radius, b.side);
    let mut bends: Vec<String> = part.bends.iter().map(bend).collect();
    if let Some(f) = &part.formed {
        let folds = f
            .lines
            .iter()
            .map(|l| format!("{:.4} {:.4}", l.turn, f.radius));
        bends.extend(folds);
    }
    let thick = part.params.thickness;
    let text = format!("{:.4?} {bends:?} {thick:.4} {material:?}", drawn.items);
    crate::drawing::fingerprint(&text)
}

impl Workspace {
    /// Lists the sheet metal for the dialog about to open.
    pub(super) fn feed_sheet_order(&mut self) {
        let mut out = Bridge::default();
        let mut parts = Vec::new();
        if let Some(i) = self.active {
            let doc = &self.docs[i].session.cx.doc;
            match self.structure_of(doc) {
                Some(nodes) => count(&nodes, 1, &mut parts),
                None => parts.push(Counted {
                    key: doc.meta.id.clone(),
                    name: doc.state.name.clone(),
                    number: String::new(),
                    count: 1,
                }),
            }
        }
        for part in &parts {
            self.add_sheets(part, &mut out);
        }
        let notes = &self.holder().cx.doc.state.shop;
        for p in &mut out.pieces {
            p.since = match notes.print_of(&p.part, p.body) {
                None => Since::New,
                Some(print) if print == p.print => Since::Same,
                Some(_) => Since::Changed,
            };
        }
        self.holder_mut().cx.sheet_order = out;
    }

    fn add_sheets(&self, of: &Counted, out: &mut Bridge) {
        let Some(k) = self.index_permanent(&of.key) else {
            out.left_out.push((of.name.clone(), "sho_not_open"));
            return;
        };
        let cx = &self.docs[k].session.cx;
        let sheets = sheet_bodies(&cx.doc, &cx.build);
        let solid = |b: &crate::doc::FeatureId| {
            let shape = cx.build.shape(*b);
            shape.is_some_and(|s| !s.solid.lumps.is_empty())
        };
        let bodies: Vec<_> = cx.doc.bodies().into_iter().filter(solid).collect();
        for body in bodies {
            let mut name = of.name.clone();
            if sheets.len() > 1 || !sheets.contains(&body) && !sheets.is_empty() {
                let own = cx.doc.feature(body).map_or("", |f| f.name.as_str());
                name = format!("{name} {own}");
            }
            if !sheets.contains(&body) {
                out.left_out.push((name, "sho_no_sheet"));
                continue;
            }
            let flat = body_sheet(&cx.doc, &cx.build, body).map(|s| s.part.flat_pattern());
            let Some(Ok(flat)) = flat else {
                out.left_out.push((name, "sho_no_flat"));
                continue;
            };
            let drawn = cut_piece(&flat, &CutAsk::default());
            let material = cx.doc.state.materials.of_body(body);
            let thickness = flat.part.params.thickness;
            let (density, own) = density_of(&cx.doc, body);
            out.pieces.push(Piece {
                part: of.key.clone(),
                body,
                name,
                number: of.number.clone(),
                revision: cx.doc.state.properties.revision.clone().unwrap_or_default(),
                material: material.map_or_else(String::new, |m| m.name.clone()),
                thickness,
                count: of.count,
                size: drawn.size.to_array(),
                area: drawn.area,
                mass: own.then_some(drawn.area * thickness * density),
                forms: Forms::of(&flat),
                print: print_of(&flat, &drawn, material.map(|m| m.name.as_str())),
                since: Since::New,
            });
        }
        if !cx.doc.is_part() {
            out.left_out.push((of.name.clone(), "sho_no_sheet"));
        }
    }

    /// Writes what a dialog chose and hands it out.
    pub(super) fn apply_sheet_order(&mut self) {
        let orders = self.docs.iter_mut();
        let mut orders = orders.filter_map(|e| e.session.cx.sheet_order.order.take());
        let Some(order) = orders.next() else {
            return;
        };
        let bridge = self.holder().cx.sheet_order.clone();
        let (mut files, rows) = self.write_sheets(&bridge, &order);
        let whole = self.holder().cx.doc.state.name.clone();
        let holder = self.holder_mut();
        if !files.is_empty() {
            let list = table(&bridge.pieces, &rows, order.products).into_bytes();
            let written = rows.iter().filter(|r| !r.file.is_empty());
            let written = written.filter_map(|r| bridge.pieces.get(r.piece?));
            let mut notes = holder.cx.doc.state.shop.clone();
            for p in written {
                notes.put_ordered(OrderedPiece {
                    part: p.part.clone(),
                    body: p.body,
                    print: p.print.clone(),
                });
            }
            if notes != holder.cx.doc.state.shop {
                holder.cx.doc.checkpoint();
                holder.cx.doc.state.shop = notes;
            }
            files.push(("Pieces.csv".to_owned(), list));
            holder.cx.file_request = Some(match order.packed {
                true => {
                    let all: Vec<(&str, &[u8])> = (files.iter())
                        .map(|(name, bytes)| (name.as_str(), bytes.as_slice()))
                        .collect();
                    FileRequest::Export {
                        name: format!("{whole} sheets"),
                        extension: "zip",
                        bytes: write_stored(&all),
                    }
                }
                false => FileRequest::ExportFiles { files },
            });
        }
        holder.cx.sheet_order.result = Some(rows);
        holder.sync_active();
    }

    #[allow(clippy::type_complexity)]
    fn write_sheets(
        &self,
        bridge: &Bridge,
        order: &Order,
    ) -> (Vec<(String, Vec<u8>)>, Vec<Outcome>) {
        let mut names = Names::default();
        // The list is there whatever the pieces are called.
        names.free("Pieces", "csv");
        let (mut files, mut rows) = (Vec::new(), Vec::new());
        for &i in &order.pieces {
            let Some(piece) = bridge.pieces.get(i) else {
                continue;
            };
            let mut row = Outcome {
                piece: Some(i),
                ..Outcome::default()
            };
            let made = self.index_permanent(&piece.part).and_then(|k| {
                let cx = &self.docs[k].session.cx;
                let sheet = body_sheet(&cx.doc, &cx.build, piece.body)?;
                let flat = sheet.part.flat_pattern().ok()?;
                let lacks = !not_in_flat(&cx.doc, &cx.build, piece.body).is_empty();
                Some((flat, lacks))
            });
            let Some((flat, lacks)) = made else {
                row.note = tr(Lang::En, "sho_no_flat").to_owned();
                rows.push(row);
                continue;
            };
            let values = piece.values(order.products);
            let ask = CutAsk {
                text: match order.cut.text.trim() {
                    "" => String::new(),
                    text => from_pattern(text, &values),
                },
                ..order.cut.clone()
            };
            let drawn = cut_piece(&flat, &ask);
            let mut notes = beside(&Forms::of(&flat), ask.turned, Lang::En);
            if lacks {
                notes.push(tr(Lang::En, "sho_lacks").to_owned());
            }
            if drawn.text_left_out {
                notes.push(tr(Lang::En, "sho_no_room").to_owned());
            }
            row.note = notes.join("; ");
            row.file = names.free(&from_pattern(&order.name, &values), "dxf");
            let text = write_cut(&drawn.items, drawn.size, &order.layers, order.inches);
            files.push((row.file.clone(), text.into_bytes()));
            rows.push(row);
        }
        (files, rows)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn part(name: &str) -> Node {
        Node {
            key: name.to_owned(),
            ..Node::default()
        }
    }

    /// A twice, three groups of C twice, D, E four times and A, and B: 27
    /// pieces of five parts.
    #[test]
    fn counts_are_multiplied_down_the_product() {
        let mut below = vec![part("C"), part("C"), part("D"), part("A")];
        below.extend((0..4).map(|_| part("E")));
        let group = Node {
            product: true,
            below,
            ..part("group")
        };
        let mut top = vec![part("A"), part("A"), part("B")];
        top.extend((0..3).map(|_| group.clone()));
        let mut out = Vec::new();
        count(&top, 1, &mut out);
        let mut said: Vec<(&str, usize)> = out.iter().map(|c| (c.key.as_str(), c.count)).collect();
        said.sort_unstable();
        assert_eq!(said, [("A", 5), ("B", 1), ("C", 6), ("D", 3), ("E", 12)]);
        assert_eq!(said.iter().map(|s| s.1).sum::<usize>(), 27);
    }
}
