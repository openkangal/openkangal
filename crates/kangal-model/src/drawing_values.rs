// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the texts and the title block of a drawing say of a document.
//! Reached as `drawing_annot::link_values` and
//! `drawing_template::field_values`.

use crate::doc::Document;
use crate::drafting_symbols::Style;
use crate::drawing::{self, DrawingSheet};
use crate::drawing_generate::{DesignDim, DesignKind};
use crate::drawing_template::{FIELDS, RELEASED_ON};
use crate::params::ParamKind;
use crate::units::UnitSystem;
use std::collections::BTreeMap;

/// The values a drawing text can link to in document `doc` (attribute
/// links): its design dimensions (`Pad.1\FirstLimit`,
/// `Sketch.1\Length.3`), its user parameters by name, and its
/// properties (`PartNumber`, `Description`, `Material`, `Revision`,
/// `Nomenclature`). Lengths are written in the `units` of the drawing (none:
/// mm) without a sign, angles with a degree sign, as a dimension writes them.
pub fn link_values(
    doc: &Document,
    design: &[DesignDim],
    units: Option<UnitSystem>,
) -> BTreeMap<String, String> {
    let style = Style::default().written_in(units);
    let mut out = BTreeMap::new();
    for d in design {
        let text = match d.kind {
            DesignKind::Angle { .. } => format!("{}°", style.number(d.value, 0.01)),
            _ => style.length(d.value),
        };
        out.insert(d.name.clone(), text);
    }
    for p in &doc.state.parameters.user {
        let of = crate::params::ParamRef::User(p.id);
        let text = match p.kind {
            _ if doc.not_known(&of).is_some() => "-".to_owned(),
            ParamKind::Length => style.length(p.value),
            ParamKind::Angle => format!("{}°", style.number(p.value.to_degrees(), 0.01)),
            ParamKind::Integer => format!("{}", p.value.round() as i64),
            ParamKind::Real => style.number(p.value, 0.001),
            ParamKind::Truth => crate::params::value::truth_word(p.value != 0.0).to_owned(),
            ParamKind::Text | ParamKind::Choice => p.text.clone(),
            ParamKind::Area => format!("{} mm\u{b2}", style.number(p.value, 0.01)),
            ParamKind::Volume => format!("{} mm\u{b3}", style.number(p.value, 0.01)),
            ParamKind::Mass => format!("{} kg", style.number(p.value, 0.001)),
            ParamKind::Force => format!("{} N", style.number(p.value, 0.01)),
        };
        out.insert(p.name.clone(), text);
    }
    let props = &doc.state.properties;
    let part_number = props
        .part_number
        .clone()
        .unwrap_or_else(|| doc.state.name.clone());
    out.insert("PartNumber".into(), part_number);
    for (key, value) in [
        ("Description", &props.description),
        ("Material", &props.material),
        ("Revision", &props.revision),
        ("Nomenclature", &props.nomenclature),
    ] {
        if let Some(v) = value {
            out.insert(key.into(), v.clone());
        }
    }
    out
}

/// The values of the fields on `sheet`, the `number.0`-th of `number.1`,
/// which shows a document with the properties `shown`
/// (`drawing_annot::link_values`).
pub fn field_values(
    doc: &Document,
    sheet: &DrawingSheet,
    number: (usize, usize),
    shown: Option<&BTreeMap<String, String>>,
) -> BTreeMap<String, String> {
    let props = &doc.state.properties;
    let mut out: BTreeMap<String, String> = FIELDS
        .iter()
        .map(|k| ((*k).to_owned(), String::new()))
        .collect();
    out.extend(
        shown
            .into_iter()
            .flatten()
            .map(|(k, v)| (k.clone(), v.clone())),
    );
    out.extend(sheet.all_notes());
    out.extend(props.custom.iter().map(|(k, v)| (k.clone(), v.clone())));
    let of = |key: &str| -> String {
        let v = shown.and_then(|m| m.get(key)).cloned();
        v.filter(|t| !t.trim().is_empty()).unwrap_or_default()
    };
    let name = &doc.state.name;
    let own = |v: &Option<String>| {
        v.clone()
            .filter(|t| !t.trim().is_empty() && t != name)
            .unwrap_or_default()
    };
    let first = |given: &[String]| {
        let found = given.iter().find(|t| !t.is_empty());
        found.cloned().unwrap_or_else(|| name.clone())
    };
    let part = of("PartNumber");
    let drawn = props.custom.get("Revision").cloned().unwrap_or_default();
    let created = doc.meta.created.as_deref().unwrap_or_default();
    let day = props
        .custom
        .get(RELEASED_ON)
        .map_or(created, |d| d.as_str());
    let set = [
        (
            "Title",
            first(&[own(&props.description), of("Description"), part.clone()]),
        ),
        (
            "DrawingNumber",
            first(&[own(&props.part_number), part.clone()]),
        ),
        ("PartNumber", part),
        ("PartRevision", of("Revision")),
        (
            "Revision",
            if drawn.trim().is_empty() {
                of("Revision")
            } else {
                drawn
            },
        ),
        ("Scale", drawing::scale_text(sheet.scale)),
        ("Sheet", number.0.to_string()),
        ("Sheets", number.1.to_string()),
        ("Format", sheet.paper_name()),
        ("Date", day.chars().take(10).collect()),
        ("Document", name.clone()),
    ];
    out.extend(set.map(|(k, v)| (k.to_owned(), v)));
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::drafting_symbols::{line, text};
    use crate::drawing_pens::MARGIN;
    use crate::drawing_template::SheetTemplate;
    use glam::DVec2;
    use kangal_exchange::export::dxf_import::DxfDrawing;
    use kangal_kernel::draw2d::{Anchor, Pen, Prim};

    fn company_block() -> DxfDrawing {
        let pen = Pen::default();
        let at = |x: f64, y: f64| DVec2::new(x, y);
        let write = |p: DVec2, t: &str| text(p, 3.5, 0.0, Anchor::BottomLeft, t, pen);
        DxfDrawing {
            strokes: vec![
                line(at(500.0, 0.0), at(620.0, 0.0), pen),
                line(at(500.0, 40.0), at(620.0, 40.0), pen),
                write(at(502.0, 30.0), "<PartNumber> rev. <Revision>"),
                write(at(502.0, 20.0), "<Material>, <Mass>"),
                write(at(502.0, 10.0), "Scale <Scale>  <Sheet>/<Sheets>"),
                write(at(502.0, 2.0), "<Approved by>|<Wall>"),
            ],
            min: at(500.0, 0.0),
            max: at(620.0, 40.0),
            skipped: Vec::new(),
        }
    }

    #[test]
    fn fields_of_a_title_block_are_written_with_their_values() {
        let doc = Document::new_drawing("Drawing1".into());
        let mut sheet = doc.drawing().unwrap().active().clone();
        sheet.paper = crate::drawing::Paper::A3;
        sheet.scale = 0.5;
        let t = SheetTemplate::of_dxf("C:\\frames\\block.dxf", &company_block(), &sheet);
        assert_eq!((t.name.as_str(), t.whole), ("block.dxf", false));
        let shown: BTreeMap<String, String> = [
            ("PartNumber", "SHF-120"),
            ("Revision", "C"),
            ("Material", "Steel"),
            ("Mass", "1.25 kg"),
            ("Wall", "4"),
        ]
        .map(|(k, v)| (k.to_owned(), v.to_owned()))
        .into();
        let values = field_values(&doc, &sheet, (2, 3), Some(&shown));
        let strokes = t.strokes_on(sheet.size(), &values);
        let said: Vec<&str> = strokes
            .iter()
            .filter_map(|s| match &s.prim {
                Prim::Text { text, .. } => Some(text.as_str()),
                _ => None,
            })
            .collect();
        // A field nobody filled is empty, not its name.
        let want = ["SHF-120 rev. C", "Steel, 1.25 kg", "Scale 1:2  2/3", "|4"];
        assert_eq!(said, want);
        // In the lower right corner of the frame.
        let Prim::Line { b, .. } = strokes[0].prim else {
            panic!("a line")
        };
        assert_eq!(b, DVec2::new(sheet.size().x - MARGIN, MARGIN));
    }
}
