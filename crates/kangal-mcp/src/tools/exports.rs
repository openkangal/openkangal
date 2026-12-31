// SPDX-License-Identifier: AGPL-3.0-or-later
//! `export_file`: the active document as a file, in the formats its kind has
//! (docs/design/mcp.md, "Files out"). Every format runs the command a person
//! at the window runs, so there is one writer for both.

use super::*;

/// How the file of a format is made.
#[derive(Clone, Copy)]
enum Way {
    /// File > Export of a part or a product.
    Model(Format),
    /// A command that asks nothing.
    Run(&'static str),
    /// A command whose dialog is taken as it opens, a body picked in it.
    Dialog(&'static str),
    /// A button of a command's dialog, which is closed again.
    Button(&'static str, &'static str),
}

/// The formats of document kinds besides those of File > Export.
const DOCUMENTS: &[(DocumentKind, &str, Way)] = &[
    (DocumentKind::Part, "dxf", Way::Dialog("sm_flat_dxf")),
    (
        DocumentKind::Part,
        "csv",
        Way::Button("part_bill", "f_bom_save"),
    ),
    (
        DocumentKind::Product,
        "csv",
        Way::Button("asm_bill", "f_bom_save"),
    ),
    (DocumentKind::Drawing, "pdf", Way::Run("drawing_export_pdf")),
    (DocumentKind::Drawing, "svg", Way::Run("drawing_export_svg")),
    (DocumentKind::Drawing, "dxf", Way::Run("drawing_export_dxf")),
    (DocumentKind::Analysis, "html", Way::Dialog("ana_report")),
    (DocumentKind::Analysis, "fmu", Way::Dialog("ana_give_out")),
];

pub(super) fn definition() -> Value {
    let mut formats: Vec<&str> = Format::ALL.iter().map(|f| f.id()).collect();
    for (_, id, _) in DOCUMENTS {
        if !formats.contains(id) {
            formats.push(id);
        }
    }
    tool(
        "export_file",
        "File > Export of the active document (or 'document'), without a dialog. A part, or one body of it: \
         STL, OBJ or 3MF meshes (solids, surfaces and meshes; not curves and points), IGES (exact B-rep: trimmed surfaces, or solids as B-rep objects with \
         iges_brep; sheets and wires too, no meshes) or STEP AP214 / AP242 (exact B-rep with colours, part number and \
         description; meshes as faceted B-rep); dxf is the selected flat face or sketch, or the sketch being drawn, true size (layers OUTLINE, HOLES, OPEN), \
         and without one the flat pattern of a sheet metal body; csv lists the catalogue items its graphs use. A product: the \
         whole assembly with its placements as STEP, as a light copy to look at (glb: glTF 2.0 with tree, names, places and colours, metres and Y up; or page: the same as one \
         .html that turns in a browser without a network; parts too), as 3MF with its tree, as STL or OBJ with every body in place (each_part: a mesh file for each part instead, \
         with a list of counts beside), or its bill of material as csv. What is hidden stays out unless hidden is true. A drawing: pdf (every \
         sheet, a page each), svg or dxf (the active sheet). An analysis: its report as html, with the \
         title, notes and sections kept in it, or fmu: the Fast Warmth study it stands on, or its first one, as a model \
         other programs run (FMI 2.0; for 3.0, a name or terms open ana_give_out). The format comes from 'format' or from the path's ending (.stl \
         is binary STL); one that does not fit the document is refused with those that do. Any other table \
         (results along a path, clashes, a ply book) is saved from its own dialog: set_field on its save \
         button with a 'path'. What the file is without, and why, is in status_text (hidden bodies too). Without a path the file comes back as base64 in the notes. Units are mm; the \
         tolerances set how fine curved geometry is meshed (the finer, the more triangles).",
        schema(
            json!({
                "path": {"type": "string", "description": "Where to write the file (relative to the server's working directory); omit to get base64"},
                "overwrite": overwrite_prop(),
                "format": {"type": "string", "enum": formats, "description": "File format (default: from the path's ending; .igs and .iges are iges, .stp and .step are step, AP214)"},
                "body": feature_prop("Parts only: the one body to export (default: every visible body)"),
                "each_part": {"type": "boolean", "description": "Products and mesh formats only: a file for each part in its own axes and a list of how many there are; 'path' names the first, the others go beside it"},
                "hidden": {"type": "boolean", "description": "Hidden bodies and components too (default false)"},
                "linear_tolerance": {"type": "number", "description": "Models only: largest distance between the true surface and the mesh, mm (default 0.01)"},
                "angular_tolerance": {"type": "number", "description": "Models only: largest angle one segment of a curve may turn, degrees (default 10)"},
            }),
            &[],
        ),
    )
}

/// The formats a document of this kind has, by name.
fn formats_of(kind: DocumentKind) -> Vec<&'static str> {
    let own = DOCUMENTS.iter().filter(|r| r.0 == kind).map(|r| r.1);
    match kind {
        DocumentKind::Part => Format::ALL.iter().map(|f| f.id()).chain(own).collect(),
        // IGES has no places for parts.
        DocumentKind::Product => Format::ALL
            .iter()
            .filter(|f| !f.is_brep() || f.step_schema().is_some())
            .map(|f| f.id())
            .chain(own)
            .collect(),
        _ => own.collect(),
    }
}

/// "a part", "an analysis".
fn with_article(kind: DocumentKind) -> String {
    let name = kind.key();
    let article = match name.starts_with(['a', 'e', 'i', 'o', 'u']) {
        true => "an",
        false => "a",
    };
    format!("{article} {name}")
}

fn way_of(kind: DocumentKind, id: &str) -> Option<Way> {
    if !formats_of(kind).contains(&id) {
        return None;
    }
    let own = DOCUMENTS.iter().find(|r| r.0 == kind && r.1 == id);
    own.map(|r| r.2)
        .or_else(|| Format::from_id(id).map(Way::Model))
}

/// The format a path's ending stands for in a document of `kind`, by name.
fn named_by(kind: DocumentKind, path: &str) -> Option<String> {
    let ending = path.rsplit_once('.')?.1.to_ascii_lowercase();
    if DOCUMENTS.iter().any(|r| r.0 == kind && r.1 == ending) {
        return Some(ending);
    }
    if let Some(format) = Format::from_path(path) {
        return Some(format.id().to_owned());
    }
    let known = DOCUMENTS.iter().any(|r| r.1 == ending);
    known.then_some(ending)
}

fn kind_of(s: &Workspace) -> Option<DocumentKind> {
    let id = s.active_document()?;
    s.documents().iter().find(|d| d.id == id).map(|d| d.kind)
}

pub(super) fn export(
    h: &mut Handler,
    s: &mut Workspace,
    args: &Args,
) -> Result<Vec<String>, String> {
    let kind = kind_of(s).ok_or("no document is open")?;
    let takes = formats_of(kind).join(", ");
    if takes.is_empty() {
        return Err(format!(
            "{} document has no export format; save_file writes the document itself",
            with_article(kind)
        ));
    }
    let path = opt_string(args, "path")?;
    let id = match (opt_string(args, "format")?, path) {
        (Some(id), _) => id.to_owned(),
        (None, Some(path)) => named_by(kind, path).ok_or_else(|| {
            format!("cannot tell the format from the path: give 'format' ({takes})")
        })?,
        (None, None) => {
            return Err(format!(
                "give 'format' or a 'path' with its ending ({takes})"
            ))
        }
    };
    let way = way_of(kind, &id).ok_or_else(|| {
        format!(
            "{} is not exported as '{id}'; it takes {takes}",
            with_article(kind)
        )
    })?;
    let body = match args.get("body") {
        None | Some(Value::Null) => None,
        Some(_) if kind != DocumentKind::Part => return Err("'body' is for a part".into()),
        value => Some(feature(s, value)?),
    };
    h.files_go_to(path);
    match way {
        Way::Model(format) => model(s, args, format, body)?,
        Way::Run(command) => start(s, command)?,
        // A flat face or a sketch that is selected is what is meant.
        Way::Dialog("sm_flat_dxf") if body.is_none() && s.has_outline_selected() => {
            start(s, "outline_dxf")?;
            finish(s)?;
        }
        Way::Dialog(command) => {
            start(s, command)?;
            if let Some(body) = body {
                s.click(body, false);
            }
            finish(s)?;
        }
        Way::Button(command, key) => {
            start(s, command)?;
            // The workspace fills the dialog of a product between events.
            s.sync_products();
            s.set_field(key, FieldValue::Button { enabled: true });
            let refused = s.error;
            let empty = s.cx.file_request.is_none();
            s.cancel();
            if let Some(key) = refused {
                return Err(tr(s.lang, key).to_owned());
            }
            if empty {
                return Err("there is nothing to list in the document yet".into());
            }
        }
    }
    Ok(vec![])
}

fn start(s: &mut Workspace, command: &str) -> Result<(), String> {
    match s.run(command) {
        true => Ok(()),
        false => Err(state::refusal(s, command)),
    }
}

/// OK of the dialog; one that refuses is closed.
fn finish(s: &mut Workspace) -> Result<(), String> {
    s.ok();
    let Some(key) = s.error else {
        return Ok(());
    };
    let why = refused_text(s, key);
    s.cancel();
    Err(why)
}

/// File > Export with these values, not those of the user's last export.
fn model(
    s: &mut Workspace,
    args: &Args,
    format: Format,
    body: Option<FeatureId>,
) -> Result<(), String> {
    let choice = |selected| FieldValue::Choice {
        selected,
        options: &[],
    };
    let linear = opt_number(args, "linear_tolerance", -1.0)?;
    let angular = opt_number(args, "angular_tolerance", -1.0)?;
    let flag = |name: &str| args.get(name).and_then(Value::as_bool).unwrap_or(false);
    let part = kind_of(s) != Some(DocumentKind::Product);
    if flag("each_part") && (part || format.is_brep() || format.is_light()) {
        return Err("'each_part' is for a product and a mesh format (stl, obj, 3mf)".into());
    }
    start(s, "export")?;
    let index = Format::ALL.iter().position(|f| *f == format).unwrap_or(0);
    for (key, value) in [
        ("f_format", choice(index)),
        ("f_export_scale", FieldValue::Number(1.0)),
        ("f_export_grounded", FieldValue::Bool(false)),
        ("f_export_y_up", FieldValue::Bool(false)),
        ("f_export_hidden", FieldValue::Bool(flag("hidden"))),
        ("f_export_files", choice(usize::from(flag("each_part")))),
        ("f_export_quality", choice(1)),
        ("f_export_unit", choice(0)),
    ] {
        s.set_field(key, value);
    }
    // Whatever is selected, the default is the whole part.
    s.set_field(
        "f_export_body",
        FieldValue::Slot {
            filled: None,
            active: true,
        },
    );
    if let Some(id) = body {
        s.click(id, false);
        let taken = s.dialog().is_some_and(|fields| {
            fields.iter().any(|f| {
                f.key == "f_export_body"
                    && matches!(
                        f.value,
                        FieldValue::Slot {
                            filled: Some(_),
                            ..
                        }
                    )
            })
        });
        if !taken {
            s.cancel();
            return Err(format!("{} is not a body", state::feature_name(s, id)));
        }
    }
    if linear > 0.0 {
        s.set_field("f_linear_tolerance", FieldValue::Length(linear));
    }
    if angular > 0.0 {
        s.set_field(
            "f_angular_tolerance",
            FieldValue::Angle(angular.to_radians()),
        );
    }
    finish(s)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_kind_of_document_finds_its_own_format_by_the_ending() {
        let way = |kind, path: &str| way_of(kind, &named_by(kind, path).unwrap());
        assert!(matches!(
            way(DocumentKind::Drawing, "a/b.PDF"),
            Some(Way::Run("drawing_export_pdf"))
        ));
        assert!(matches!(
            way(DocumentKind::Part, "b.dxf"),
            Some(Way::Dialog("sm_flat_dxf"))
        ));
        assert!(matches!(
            way(DocumentKind::Product, "b.stp"),
            Some(Way::Model(Format::Step))
        ));
        assert!(matches!(
            way(DocumentKind::Product, "b.glb"),
            Some(Way::Model(Format::Glb))
        ));
        assert!(matches!(
            way(DocumentKind::Product, "b.stl"),
            Some(Way::Model(Format::StlBinary))
        ));
        assert!(matches!(
            way(DocumentKind::Product, "b.html"),
            Some(Way::Model(Format::Page))
        ));
        assert!(matches!(
            way(DocumentKind::Analysis, "b.html"),
            Some(Way::Dialog("ana_report"))
        ));
        assert!(matches!(
            way(DocumentKind::Analysis, "b.fmu"),
            Some(Way::Dialog("ana_give_out"))
        ));
        assert!(way(DocumentKind::Drawing, "b.stp").is_none());
        assert!(way(DocumentKind::Product, "b.igs").is_none());
        assert!(named_by(DocumentKind::Part, "b.dwg").is_none());
        assert!(formats_of(DocumentKind::Graph).is_empty());
    }
}
