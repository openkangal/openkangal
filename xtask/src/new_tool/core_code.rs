// SPDX-License-Identifier: AGPL-3.0-or-later
//! The generated code of the model: the stored data, its links, its format
//! type and the function that builds it.

use super::names::*;
use super::spec::*;
use std::fmt::Write as _;

pub(super) fn data_struct(s: &Spec) -> String {
    let (id, kind) = (&s.id, &s.kind);
    let mut out = format!(
        "/// {name} (made by `cargo xtask new-tool`). TODO({id}): what the feature\n\
         /// does, in usual CAD words, and its design note (docs/design/{file}.md).\n\
         #[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]\n\
         pub struct {kind} {{\n",
        name = s.name,
        file = s.file
    );
    for p in &s.params {
        let unit = match p.unit {
            Unit::Length => "mm",
            Unit::Angle => "radians",
        };
        let _ = writeln!(
            out,
            "    /// TODO({id}): what it is ({unit}; parameter `{}`).\n    pub {}: f64,",
            camel(&p.field),
            p.field
        );
    }
    for b in &s.boxes {
        let (what, ty) = match b.kind {
            BoxKind::Faces => (
                "Faces, by name in the body before the feature, in the order they were selected",
                "Vec<FaceName>",
            ),
            BoxKind::Edges => (
                "Edges, by name in the body before the feature, in the order they were selected",
                "Vec<crate::naming::Meet>",
            ),
            BoxKind::Element => (
                "A plane, a face, an edge or a sketch element; `None` until one is picked",
                "Option<Reference>",
            ),
        };
        let _ = writeln!(
            out,
            "    /// {what}. TODO({id}): what it is for.\n    pub {}: {ty},",
            b.field
        );
    }
    out.push_str("}\n\n");
    let _ = write!(
        out,
        "impl {kind} {{\n    /// The values a new dialog starts with. TODO({id}): the usual defaults.\n    \
         pub fn new() -> {kind} {{\n        {kind} {{\n"
    );
    for p in &s.params {
        let v = match p.unit {
            Unit::Length => rust_f64(p.default),
            Unit::Angle => format!("{}_f64.to_radians()", rust_f64(p.default)),
        };
        let _ = writeln!(out, "            {}: {v},", p.field);
    }
    for b in &s.boxes {
        let v = if b.kind == BoxKind::Element {
            "None"
        } else {
            "Vec::new()"
        };
        let _ = writeln!(out, "            {}: {v},", b.field);
    }
    out.push_str("        }\n    }\n\n");
    out.push_str(
        "    /// Features whose faces, edges or elements it names.\n    \
         pub fn references(&self) -> impl Iterator<Item = FeatureId> + '_ {\n        std::iter::empty::<FeatureId>()",
    );
    for b in &s.boxes {
        let f = &b.field;
        let _ = match b.kind {
            BoxKind::Faces => write!(out, "\n            .chain(self.{f}.iter().map(|n| n.feature))"),
            BoxKind::Edges => write!(
                out,
                "\n            .chain(self.{f}.iter().flat_map(|m| m.faces.iter().map(|n| n.feature)))"
            ),
            BoxKind::Element => write!(out, "\n            .chain(self.{f}.iter().flat_map(|r| r.features()))"),
        };
    }
    let _ = write!(
        out,
        "\n    }}\n}}\n\nimpl Default for {kind} {{\n    fn default() -> Self {{\n        {kind}::new()\n    }}\n}}\n"
    );
    out
}

/// The tool's line in the walk over a feature's links.
pub(super) fn links_arm(s: &Spec) -> String {
    if s.boxes.is_empty() {
        format!("FeatureKind::{}(_) => {{}}", s.kind)
    } else {
        format!("FeatureKind::{}(x) => x.visit(v),", s.kind)
    }
}

/// The links of the tool's data, one loop per selection box.
pub(super) fn links_impl(s: &Spec) -> String {
    let mut out = format!(
        "impl Links for crate::doc::{} {{\n    fn visit(&mut self, v: &mut dyn LinkVisitor) {{\n",
        s.kind
    );
    for b in &s.boxes {
        let f = &b.field;
        let _ = match b.kind {
            BoxKind::Faces => writeln!(
                out,
                "        for face in &mut self.{f} {{\n            v.face(face);\n        }}"
            ),
            BoxKind::Edges => writeln!(
                out,
                "        for edge in &mut self.{f} {{\n            v.edge(edge);\n        }}"
            ),
            BoxKind::Element => writeln!(
                out,
                "        if let Some(r) = &mut self.{f} {{\n            v.reference(r);\n        }}"
            ),
        };
    }
    out.push_str("    }\n}\n\n");
    out
}

pub(super) fn format_type(s: &Spec) -> String {
    let id = &s.id;
    let mut out = format!(
        "TypeDef {{\n    name: \"{kind}\",\n    doc: \"{name} ({name}): TODO({id}) what it does.\",\n    shape: Shape::Object(&[\n",
        kind = s.kind,
        name = s.name
    );
    for p in &s.params {
        let unit = match p.unit {
            Unit::Length => "mm",
            Unit::Angle => "rad",
        };
        let _ = writeln!(
            out,
            "        f(\"{}\", Ty::Num, true, \"{unit}\", \"TODO({id}) (parameter `{}`).\"),",
            p.field,
            camel(&p.field)
        );
    }
    for b in &s.boxes {
        let _ = match b.kind {
            BoxKind::Faces => writeln!(
                out,
                "        req(\"{}\", Ty::Arr(&Ty::Obj(\"FaceName\")), \"TODO({id}): faces, by name in the body before the feature, in selection order.\"),",
                b.field
            ),
            BoxKind::Edges => writeln!(
                out,
                "        req(\"{}\", Ty::Arr(&super::MEET), \"TODO({id}): edges, by name in the body before the feature, in selection order.\"),",
                b.field
            ),
            BoxKind::Element => writeln!(
                out,
                "        opt(\"{}\", Ty::Opt(&Ty::Obj(\"Reference\")), \"TODO({id}): a plane, face, edge or sketch element. Default `null`.\"),",
                b.field
            ),
        };
    }
    out.push_str("    ]),\n},");
    out
}

pub(super) fn all_features(s: &Spec) -> String {
    let mut out = format!(
        "// {name}: every field with a value that is not the default.\ndoc.add(\n    \"{kind}\",\n    FeatureKind::{kind}(crate::doc::{kind} {{\n",
        name = s.name,
        kind = s.kind
    );
    for (i, p) in s.params.iter().enumerate() {
        let v = match p.unit {
            Unit::Length => 2.5 + i as f64,
            Unit::Angle => 0.25 + 0.125 * i as f64,
        };
        let _ = writeln!(out, "        {}: {},", p.field, rust_f64(v));
    }
    for b in &s.boxes {
        let v = match b.kind {
            BoxKind::Faces => "vec![on(Role::StartCap, 1)]",
            BoxKind::Edges => {
                "vec![crate::naming::Meet::new(vec![on(Role::StartCap, 1), on(Role::Side, 1)])]"
            }
            BoxKind::Element => "Some(crate::doc::Reference::Plane(xy))",
        };
        let _ = writeln!(out, "        {}: {v},", b.field);
    }
    out.push_str("    }),\n);");
    out
}

pub(super) fn build_rs(s: &Spec) -> String {
    format!(
        "// SPDX-License-Identifier: AGPL-3.0-or-later
//! The {name} feature (made by `cargo xtask new-tool`).
//!
//! TODO({id}): what it does to the body, which faces keep their names and
//! how new faces are named (docs/design/{file}.md, docs/patterns/core.md).

use crate::body::{{Body, Failure}};
use crate::doc::{{Document, FeatureId, {kind}}};

/// The body with the {lower} of `feature` applied to `input`. A feature
/// that cannot be made is a failure in words, never a broken solid.
pub fn {file}(
    doc: &Document,
    data: &{kind},
    feature: FeatureId,
    input: Option<&Body>,
) -> Result<Body, Failure> {{
    let _body = input.ok_or(\"err_{id}_no_body\")?;
    // TODO({id}): resolve the faces and edges by name (`Body::resolve_face`),
    // run the kernel operation (count it with
    // `crate::dress_up::count_kernel_run`), map its errors to `err_{id}_*`
    // keys with the faces in words (`thickness::failure` is the model) and
    // name the faces of the result.
    let _ = (doc, data, feature);
    Err(Failure::from(\"err_{id}_not_built\"))
}}
",
        name = s.name,
        lower = s.name.to_lowercase(),
        id = s.id,
        file = s.file,
        kind = s.kind,
    )
}
