// SPDX-License-Identifier: AGPL-3.0-or-later
//! The Markdown field reference generated from a description, and its place in
//! the specification.

use super::types::TYPES;
use super::{Field, Payload, Shape, Ty, TypeDef};

// ---- Markdown reference -----------------------------------------------------------

/// Markers around the generated part of `docs/format/kpart.md`.
pub const BEGIN_MARK: &str = "<!-- BEGIN GENERATED FIELD REFERENCE -->";
pub const END_MARK: &str = "<!-- END GENERATED FIELD REFERENCE -->";

fn ty_text(ty: &Ty) -> String {
    match ty {
        Ty::Bool => "boolean".into(),
        Ty::Uint => "integer >= 0".into(),
        Ty::Int => "integer".into(),
        Ty::Num => "number".into(),
        Ty::Str => "string".into(),
        Ty::Any => "any JSON value".into(),
        Ty::Vec2 => "`[x, y]`".into(),
        Ty::Vec3 => "`[x, y, z]`".into(),
        Ty::Obj(name) => format!("[{name}](#{})", name.to_lowercase()),
        Ty::Arr(t) => format!("array of {}", ty_text(t)),
        Ty::Opt(t) => format!("{} or `null`", ty_text(t)),
        Ty::Map(t) => format!("object: string to {}", ty_text(t)),
        Ty::Either(ts) => ts.iter().map(ty_text).collect::<Vec<_>>().join(", or "),
    }
}

fn cell(text: &str) -> String {
    text.replace('|', "\\|")
}

fn fields_table(md: &mut String, fields: &[Field]) {
    md.push_str("| Key | Type | Unit | Required | Meaning |\n|---|---|---|---|---|\n");
    for field in fields {
        md.push_str(&format!(
            "| `{}` | {} | {} | {} | {} |\n",
            field.key,
            ty_text(&field.ty),
            field.unit,
            if field.required { "yes" } else { "no" },
            cell(field.doc),
        ));
    }
}

/// The field reference of the specification.
pub fn reference_markdown() -> String {
    reference_markdown_for(TYPES)
}

/// The field reference of a format described by `types`.
pub(crate) fn reference_markdown_for(types: &[TypeDef]) -> String {
    let mut md = String::new();
    for t in types {
        md.push_str(&format!("#### {}\n\n{}\n\n", t.name, t.doc));
        match &t.shape {
            Shape::Object(fields) => fields_table(&mut md, fields),
            Shape::Choice(variants) => {
                md.push_str("| Alternative | JSON form | Meaning |\n|---|---|---|\n");
                for v in *variants {
                    let form = match &v.payload {
                        Payload::Unit => format!("`\"{}\"`", v.name),
                        Payload::Value(ty) => {
                            format!("`{{\"{}\": ...}}`, value: {}", v.name, ty_text(ty))
                        }
                        Payload::Fields(_) => {
                            format!("`{{\"{}\": {{...}}}}`, members below", v.name)
                        }
                    };
                    md.push_str(&format!("| `{}` | {} | {} |\n", v.name, form, cell(v.doc)));
                }
                for v in *variants {
                    if let Payload::Fields(fields) = &v.payload {
                        md.push_str(&format!("\nMembers of `{}`:\n\n", v.name));
                        fields_table(&mut md, fields);
                    }
                }
            }
        }
        md.push('\n');
    }
    md
}

/// `text` with the generated block replaced by `reference_markdown()`; `None`
/// when the markers are missing.
pub fn splice_reference(text: &str) -> Option<String> {
    splice_reference_with(text, &reference_markdown())
}

/// `text` with the generated block replaced by `reference`.
pub(crate) fn splice_reference_with(text: &str, reference: &str) -> Option<String> {
    let begin = text.find(BEGIN_MARK)? + BEGIN_MARK.len();
    let end = text.find(END_MARK)?;
    if end < begin {
        return None;
    }
    let spliced = format!("{}\n\n{}{}", &text[..begin], reference, &text[end..]);
    Some(with_header_version(&spliced, reference))
}

/// `text` whose title line `**format version N**` names the version the
/// generated `reference` says it describes ("describes version N", which
/// comes from the format constant), so the header cannot drift from the code.
fn with_header_version(text: &str, reference: &str) -> String {
    const SAYS: &str = "describes version ";
    const OPEN: &str = "**format version ";
    let Some(at) = reference.find(SAYS) else {
        return text.to_owned();
    };
    let digits: String = reference[at + SAYS.len()..]
        .chars()
        .take_while(char::is_ascii_digit)
        .collect();
    let Some(start) = text.find(OPEN).map(|i| i + OPEN.len()) else {
        return text.to_owned();
    };
    let old = text[start..]
        .chars()
        .take_while(char::is_ascii_digit)
        .count();
    format!("{}{}{}", &text[..start], digits, &text[start + old..])
}
