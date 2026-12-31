// SPDX-License-Identifier: AGPL-3.0-or-later
//! A drawing document for an agent (docs/design/drafting.md, "17. A drawing
//! by its things"): its tree, and its sheets with all that is on them, by the
//! ids a click takes. Places are millimetres of the sheet from its lower left
//! corner.

use super::*;
use kangal_core::drawing::{Drawing, DrawingSheet, ItemId, View, ViewKind};
use kangal_core::drawing_annot::{Annotation, SheetTable, TableContent, Target};
use kangal_core::drawing_dim::{Attach, Dimension, GdtNote, GeomRef};
use kangal_core::{drawing_true, DrawingRowKind};

/// A thing of a drawing that a click takes.
pub(crate) struct Thing {
    pub id: ItemId,
    /// `Sheet.1`, `Front view`, `40` (a dimension by what it says).
    pub name: String,
    /// `sheet`, `view`, `dimension`, `note`, `table` or `block`.
    pub what: &'static str,
    /// The sheet it is on, or is.
    pub sheet: ItemId,
    /// Where and how it is, in words.
    pub about: String,
}

/// All things of `d`, sheet by sheet.
pub(crate) fn things(d: &Drawing) -> Vec<Thing> {
    d.sheets.iter().flat_map(things_of).collect()
}

fn things_of(sheet: &DrawingSheet) -> Vec<Thing> {
    let thing = |what, id, name: String, about: String| Thing {
        id,
        name,
        what,
        sheet: sheet.id,
        about,
    };
    let at = |p: [f64; 2]| format!("at {}", fmt2(DVec2::from_array(p)));
    let note = |a: &Annotation| {
        let about = format!("{}, {}", variant(serde_json::to_value(&a.kind)), at(a.at));
        thing("note", a.id, a.label(), about)
    };
    let about = format!("{}, scale {}", sheet.paper_name(), fmt(sheet.scale));
    let mut out = vec![thing("sheet", sheet.id, sheet.name.clone(), about)];
    for v in &sheet.views {
        let place = at(v.position);
        let about = format!("{}, {place}, scale {}", v.kind.key(), fmt(v.scale));
        out.push(thing("view", v.id, v.name.clone(), about));
        for x in &v.dimensions {
            let kind = variant(serde_json::to_value(x.kind));
            let about = format!("{kind}, {} in the view", at(x.at));
            out.push(thing("dimension", x.id, x.label_with(v.words()), about));
        }
        for n in &v.gdt {
            let about = format!("{} in the view", at(n.at));
            out.push(thing("note", n.id, n.label(), about));
        }
        out.extend(v.annotations.iter().map(note));
    }
    out.extend(sheet.annotations.iter().map(note));
    for t in &sheet.tables {
        let about = format!("{}, {} rows", at(t.at), row_count(t));
        out.push(thing("table", t.id, t.label(), about));
    }
    for b in &sheet.blocks {
        out.push(thing("block", b.id, b.name.clone(), at(b.position)));
    }
    out
}

fn row_count(t: &SheetTable) -> usize {
    match &t.content {
        TableContent::Cells { rows, .. } => rows.len(),
        TableContent::Bom { rows, .. } => rows.len(),
        TableContent::Holes { rows, .. } => rows.len(),
        TableContent::Points { rows, .. } => rows.len(),
        TableContent::Bends { rows, .. } => rows.len(),
    }
}

/// The name of a stored variant: `DatumTarget { .. }` is `datum_target`.
fn variant(stored: serde_json::Result<Value>) -> String {
    let word = match stored {
        Ok(Value::String(word)) => word,
        Ok(Value::Object(fields)) => fields.keys().next().cloned().unwrap_or_default(),
        _ => String::new(),
    };
    let mut out = String::new();
    for c in word.chars() {
        if c.is_uppercase() && !out.is_empty() {
            out.push('_');
        }
        out.extend(c.to_lowercase());
    }
    out
}

/// The rows of the tree as the window shows them.
pub(super) fn drawing_rows(s: &Session) -> Vec<Value> {
    let row = |r: kangal_core::DrawingRow| {
        let kind = match r.kind {
            DrawingRowKind::Drawing => "drawing",
            DrawingRowKind::Sheet => "sheet",
            DrawingRowKind::View(kind) => kind,
        };
        let mut row = json!({"name": r.text, "kind": kind, "depth": r.depth});
        if r.kind != DrawingRowKind::Drawing {
            row["id"] = json!(r.item.0);
        }
        if r.active {
            row["active"] = json!(true);
        }
        if r.out_of_date {
            row["out_of_date"] = json!(true);
        }
        if let Some(problem) = r.problem {
            row["problem"] = json!(problem);
        }
        row
    };
    s.drawing_tree().into_iter().map(row).collect()
}

/// The sheets and what is on them; `None` in another document.
pub(super) fn drawing_json(s: &Session) -> Option<Value> {
    let d = s.cx.doc.drawing()?;
    let sheets: Vec<Value> = d.sheets.iter().map(|x| sheet_row(s, d, x)).collect();
    let mut out = json!({"sheets": sheets});
    if !d.changes.is_empty() {
        out["changes"] = json!(d.changes);
    }
    if let Some(style) = &d.style {
        out["style"] = json!(style);
    }
    Some(out)
}

type Boxes = BTreeMap<ItemId, (DVec2, DVec2)>;

fn boxed(mut row: Value, id: ItemId, boxes: &Boxes) -> Value {
    if let Some((min, max)) = boxes.get(&id) {
        row["box"] = json!({"min": v2(*min), "max": v2(*max)});
    }
    row
}

fn sheet_row(s: &Session, d: &Drawing, sheet: &DrawingSheet) -> Value {
    let boxes: Boxes = s.drawing_boxes(sheet.id).into_iter().collect();
    let views = sheet.views.iter().map(|v| view_row(s, d, v, &boxes));
    let notes = sheet.annotations.iter().map(|a| note_row(None, a, &boxes));
    let tables = sheet.tables.iter().map(|t| {
        let row = json!({
            "id": t.id, "name": t.label(), "at": v2(t.at()),
            "rows": row_count(t), "view": t.content.view(),
        });
        boxed(row, t.id, &boxes)
    });
    let blocks = sheet.blocks.iter().map(|b| {
        let row = json!({"id": b.id, "name": b.name, "scale": num(b.scale)});
        boxed(row, b.id, &boxes)
    });
    let mut row = json!({
        "id": sheet.id,
        "name": sheet.name,
        "active": sheet.id == d.active_sheet,
        "paper": sheet.paper_name(),
        "size": v2(sheet.size()),
        "scale": num(sheet.scale),
        "views": views.collect::<Vec<_>>(),
        "notes": notes.collect::<Vec<_>>(),
        "tables": tables.collect::<Vec<_>>(),
        "blocks": blocks.collect::<Vec<_>>(),
    });
    let said = sheet.all_notes();
    if !said.is_empty() {
        row["block_notes"] = json!(said);
    }
    row
}

fn view_row(s: &Session, d: &Drawing, v: &View, boxes: &Boxes) -> Value {
    let slanted = drawing_true::slanted(d, v, s.drawing_sources());
    let dimensions = v.dimensions.iter().map(|x| {
        let mut row = dimension_row(v, x, boxes);
        if slanted && drawing_true::is_false(x) {
            row["not_true"] = json!(true);
        }
        row
    });
    let symbols = v.gdt.iter().map(|n| symbol_row(v, n, boxes));
    let notes = v.annotations.iter().map(|a| note_row(Some(v), a, boxes));
    let mut row = json!({
        "id": v.id,
        "name": v.name,
        "kind": v.kind.key(),
        "scale": num(v.scale),
        "at": v2(v.position()),
        "parent": v.kind.parent(),
        "shows": v.source.as_deref().and_then(|id| d.link(id)).map(|l| l.name.clone()),
        "hidden_lines": v.hidden_lines,
        "parts": {
            "edges": v.cache.edges.len(),
            "threads": v.cache.threads.len(),
            "axes": v.cache.marks.len(),
        },
        "dimensions": dimensions.collect::<Vec<_>>(),
        "notes": symbols.chain(notes).collect::<Vec<_>>(),
    });
    if slanted {
        row["slanted"] = json!(true);
    }
    // The cut line lies on the view it was cut from.
    if let ViewKind::Section {
        parent, from, to, ..
    } = &v.kind
    {
        if let Some((_, parent)) = d.view(*parent) {
            let ends = [from, to].map(|p| v2(parent.to_sheet(DVec2::from_array(*p))));
            row["cut_line"] = json!(ends);
        }
    }
    boxed(row, v.id, boxes)
}

/// The parts of `v` that `refs` hang on, by name.
fn names_of(v: &View, refs: &[&GeomRef]) -> Vec<Value> {
    let name = |r: &&GeomRef| v.part_of(r).map(|n| n.to_string());
    refs.iter().map(|r| json!(name(r))).collect()
}

fn dimension_row(v: &View, x: &Dimension, boxes: &Boxes) -> Value {
    let refs: Vec<&GeomRef> = x.refs.iter().collect();
    let mut row = json!({
        "id": x.id,
        "name": x.label_with(v.words()),
        "kind": variant(serde_json::to_value(x.kind)),
        "value": x.measured().map(num),
        "on": names_of(v, &refs),
    });
    if x.hides_measure(&v.words()) {
        // A typed text stands for another value than the one measured.
        row["typed"] = json!(x.value);
    }
    if let Some(was) = &x.was {
        row["was"] = json!(was);
    }
    if x.lost {
        row["lost"] = json!(true);
    }
    boxed(row, x.id, boxes)
}

/// A tolerance frame or a datum.
fn symbol_row(v: &View, n: &GdtNote, boxes: &Boxes) -> Value {
    let mut row = json!({
        "id": n.id,
        "name": n.label(),
        "kind": variant(serde_json::to_value(&n.kind)),
    });
    match &n.attach {
        Attach::Edge { edge, .. } => row["on"] = json!(names_of(v, &[edge])),
        Attach::Dimension(id) => row["on_dimension"] = json!(id),
        Attach::Part { note, .. } => row["note_of_part"] = json!(note),
    }
    if n.lost {
        row["lost"] = json!(true);
    }
    boxed(row, n.id, boxes)
}

/// A text, balloon, symbol or line of view `v`, or of the sheet itself.
fn note_row(v: Option<&View>, a: &Annotation, boxes: &Boxes) -> Value {
    let mut row = json!({
        "id": a.id,
        "name": a.label(),
        "kind": variant(serde_json::to_value(&a.kind)),
    });
    if let Some(text) = a.text() {
        row["text"] = json!(text);
    }
    if let Some(target) = a.target().map(Target::point) {
        row["points_at"] = v2(v.map_or(target, |v| v.to_sheet(target)));
    }
    let refs = a.refs();
    if let Some(v) = v.filter(|_| !refs.is_empty()) {
        row["on"] = json!(names_of(v, &refs));
    }
    if a.lost {
        row["lost"] = json!(true);
    }
    boxed(row, a.id, boxes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_stored_variant_is_named_in_small_letters() {
        assert_eq!(variant(Ok(json!("Angle"))), "angle");
        assert_eq!(
            variant(Ok(json!({"DatumTarget": {"label": "A1"}}))),
            "datum_target"
        );
    }
}
