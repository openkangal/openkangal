// SPDX-License-Identifier: AGPL-3.0-or-later
//! The generated dialog of a tool, in the order of its file.

use super::names::*;
use super::spec::*;
use std::fmt::Write as _;

pub(super) fn command_rs(s: &Spec) -> String {
    let mut o = String::new();
    head(&mut o, s);
    inputs(&mut o, s);
    super::command_trait::dialog(&mut o, s);
    o
}

/// Its imports, keys and types, and its state.
fn head(o: &mut String, s: &Spec) {
    let (id, kind, cmd) = (&s.id, &s.kind, s.command());
    let boxes = !s.boxes.is_empty();
    let subs = s.has(BoxKind::Faces) || s.has(BoxKind::Edges);
    let _ = write!(
        o,
        "// SPDX-License-Identifier: AGPL-3.0-or-later
//! {name} (Part Design): the {title} dialog (made by `cargo xtask new-tool`).
//! TODO({id}): what the dialog does (docs/design/{file}.md).
",
        name = s.name,
        title = s.title,
        file = s.file
    );
    if boxes {
        o.push_str(
            "//!
//! A click in the view fills the active box; a second click on the same
//! object takes it out; a click on a box makes it active, a click on the
//! active box empties it. An empty box is never an error: OK says what is
//! missing.
",
        );
    }
    o.push('\n');
    // Imports.
    if boxes {
        if subs {
            o.push_str("use super::own_body::{body, not_in_consumed_body, on_own_body};\n");
        } else {
            o.push_str("use super::own_body::body;\n");
        }
    } else {
        o.push_str("use super::own_body::body;\n");
    }
    o.push_str("use super::feature::{self, Outcome};\n");
    o.push_str("use crate::body::{Body, Failure};\n");
    if boxes {
        o.push_str("use crate::command::{Command, Cx, Field, FieldValue, Flow, Pick, Request, SelFilter, SelItem};\n");
    } else {
        o.push_str("use crate::command::{Command, Cx, Field, FieldValue, Flow, Request};\n");
    }
    let _ = writeln!(o, "use crate::doc::{{FeatureId, FeatureKind, {kind}}};");
    o.push_str("use crate::i18n::Lang;\n");
    if subs {
        o.push_str("use crate::naming::SubName;\n");
    }
    o.push_str(
        "use kangal_kernel::geom::Mesh;\nuse kangal_kernel::tess::tessellate;\nuse std::sync::Arc;\n\n",
    );
    // Keys.
    for p in &s.params {
        let _ = writeln!(
            o,
            "const {}: &str = \"{}\";",
            const_name(&p.field),
            s.key(&p.field)
        );
    }
    for b in &s.boxes {
        let _ = writeln!(
            o,
            "const {}: &str = \"{}\";",
            const_name(&b.field),
            s.key(&b.field)
        );
    }
    let _ = writeln!(o, "const NOTE: &str = \"{}\";\n", s.key("state"));
    if boxes {
        o.push_str("/// The box the next pick fills.\n#[derive(Clone, Copy, Debug, PartialEq, Eq)]\nenum Active {\n");
        for b in &s.boxes {
            let _ = writeln!(o, "    {},", camel(&b.field));
        }
        o.push_str("}\n\n");
    }
    let _ = write!(
        o,
        "/// The inputs a result was computed from (see `DressUpCommand`).
struct Computed {{
    data: {kind},
    input: Option<Arc<Body>>,
    outcome: Outcome<Mesh>,
    solid: Option<kangal_kernel::brep::Solid>,
}}

/// The {title} dialog; also used to redefine one.
{derive}pub struct {cmd} {{
    editing: Option<FeatureId>,
    data: {kind},
",
        title = s.title,
        derive = if boxes { "" } else { "#[derive(Default)]\n" }
    );
    if boxes {
        let _ = write!(
            o,
            "    active: Active,
    /// What the boxes show, as of the last update.
    filled: [Option<Pick>; {n}],
    /// The last pick was refused: the note says why until the next change.
    refused: Option<Failure>,
",
            n = s.boxes.len()
        );
    }
    o.push_str("    computed: Option<Computed>,\n}\n\n");
    // Without boxes every field has its default (the data's is `new()`),
    // so the dialog derives it; with boxes the first box starts active.
    if boxes {
        let _ = write!(
            o,
            "impl Default for {cmd} {{
    fn default() -> Self {{
        {cmd} {{
            editing: None,
            data: {kind}::new(),
            active: Active::{},
            filled: [None; {}],
            refused: None,
            computed: None,
        }}
    }}
}}

",
            camel(&s.boxes[0].field),
            s.boxes.len()
        );
    }
    let _ = write!(
        o,
        "impl {cmd} {{
    pub fn edit(id: FeatureId, data: &{kind}) -> Self {{
        {cmd} {{
            editing: Some(id),
            data: data.clone(),
            ..{cmd}::default()
        }}
    }}

"
    );
    // show_selection
    if boxes {
        o.push_str(
            "    /// Selects what the boxes hold in the view (highlighted while the
    /// dialog is open), as far as it exists in the displayed solid.
    pub fn show_selection(&self, cx: &mut Cx) {
        let mut items = Vec::new();
",
        );
        if subs {
            o.push_str(
                "        if let Some(shape) = body(cx, self.editing).and_then(|b| cx.build.shape(b)) {
            for name in self.subs() {
                if shape.resolve(&name).is_ok() {
                    items.push(SelItem::Sub {
                        feature: shape.owner(&name),
                        name,
                    });
                }
            }
        }
",
            );
        }
        for b in s.boxes.iter().filter(|b| b.kind == BoxKind::Element) {
            let _ = writeln!(
                o,
                "        items.extend(self.data.{}.as_ref().and_then(crate::transformation::item_of));",
                b.field
            );
        }
        o.push_str("        cx.selection = items;\n    }\n\n");
        if subs {
            o.push_str("    /// The faces and edges the boxes hold, as names.\n    fn subs(&self) -> Vec<SubName> {\n        let mut names = Vec::new();\n");
            for b in &s.boxes {
                let _ = match b.kind {
                    BoxKind::Faces => writeln!(o, "        names.extend(self.data.{}.iter().map(|f| SubName::Face(*f)));", b.field),
                    BoxKind::Edges => writeln!(o, "        names.extend(self.data.{}.iter().map(|m| SubName::Edge(m.clone())));", b.field),
                    BoxKind::Element => Ok(()),
                };
            }
            o.push_str("        names\n    }\n\n");
        }
    } else {
        o.push_str(
            "    /// The dialog has no selection box: nothing is highlighted.
    pub fn show_selection(&self, cx: &mut Cx) {
        cx.selection.clear();
    }

",
        );
    }
    o.push_str(
        "    fn outcome(&self) -> &Outcome<Mesh> {
        const NONE: &Outcome<Mesh> = &Outcome::Missing(\"\");
        self.computed.as_ref().map_or(NONE, |c| &c.outcome)
    }

",
    );
    if boxes {
        o.push_str(
            "    fn note(&self) -> Option<&Failure> {
        self.refused.as_ref().or(self.outcome().failure())
    }

",
        );
    } else {
        o.push_str(
            "    fn note(&self) -> Option<&Failure> {
        self.outcome().failure()
    }

",
        );
    }
}

/// What it takes from the document and the picks.
fn inputs(o: &mut String, s: &Spec) {
    let id = &s.id;
    let boxes = !s.boxes.is_empty();
    let subs = s.has(BoxKind::Faces) || s.has(BoxKind::Edges);
    let _ = write!(
        o,
        "    /// What is missing before the kernel can run: the i18n key. An empty
    /// box is only \"missing\". TODO({id}): refuse values that cannot make
    /// any {lower} (return them as `Outcome::Failed` in `update`).
    fn check(&self) -> Result<(), &'static str> {{
",
        lower = s.name.to_lowercase()
    );
    for b in &s.boxes {
        let empty = if b.kind == BoxKind::Element {
            "is_none()"
        } else {
            "is_empty()"
        };
        let _ = writeln!(
            o,
            "        if self.data.{}.{empty} {{\n            return Err(\"err_{id}_no_{}\");\n        }}",
            b.field, b.field
        );
    }
    let _ = write!(
        o,
        "        Ok(())
    }}

    /// Brings the result up to date; the kernel runs only when the data or
    /// the body before the feature changed.
    fn update(&mut self, cx: &Cx) {{
        let input = cx.build.input(&cx.doc, self.editing);
        let same = self.computed.as_ref().is_some_and(|c| {{
            c.data == self.data
                && match (&c.input, &input) {{
                    (Some(a), Some(b)) => Arc::ptr_eq(a, b),
                    (None, None) => true,
                    _ => false,
                }}
        }});
        if same {{
            return;
        }}
        let mut solid = None;
        let outcome = match self.check() {{
            Err(key) => Outcome::Missing(key),
            Ok(()) => {{
                let feature = self.editing.unwrap_or(FeatureId(0));
                Outcome::of(crate::{file}::{file}(
                    &cx.doc,
                    &self.data,
                    feature,
                    input.as_deref(),
                ))
                .map(|body| {{
                    let mesh = tessellate(&body.solid);
                    solid = Some(body.solid);
                    mesh
                }})
            }}
        }};
        self.computed = Some(Computed {{
            data: self.data.clone(),
            input,
            outcome,
            solid,
        }});
    }}
",
        file = s.file
    );
    if boxes {
        o.push_str(
            "
    /// An object picked while the dialog is open: into the active box, out
    /// of it when it is there already.
    fn pick_item(&mut self, cx: &mut Cx, item: &SelItem) -> Result<(), Failure> {
        match self.active {
",
        );
        for b in &s.boxes {
            let (v, f) = (camel(&b.field), &b.field);
            let _ = match b.kind {
                BoxKind::Faces => writeln!(
                    o,
                    "            Active::{v} => {{
                if let Some(SubName::Face(face)) = self.input_sub(cx, item)? {{
                    toggle(&mut self.data.{f}, face);
                }}
            }}"
                ),
                BoxKind::Edges => writeln!(
                    o,
                    "            Active::{v} => {{
                if let Some(SubName::Edge(edge)) = self.input_sub(cx, item)? {{
                    toggle(&mut self.data.{f}, edge);
                }}
            }}"
                ),
                BoxKind::Element => writeln!(
                    o,
                    "            Active::{v} => {{
                if let Some(r) = crate::transformation::reference_of(item) {{
                    self.data.{f} = if self.data.{f}.as_ref() == Some(&r) {{
                        None
                    }} else {{
                        Some(r)
                    }};
                }}
            }}"
                ),
            };
        }
        let singles: Vec<&PickBox> = s
            .boxes
            .iter()
            .filter(|b| b.kind == BoxKind::Element)
            .collect();
        if singles.len() < 2 {
            o.push_str("        }\n        Ok(())\n    }\n");
        } else {
            // Several one-object boxes: a filled box hands over to the next
            // empty one, or the second pick would replace the first.
            o.push_str("        }\n        self.advance();\n        Ok(())\n    }\n");
            let order: Vec<String> = singles
                .iter()
                .map(|b| format!("Active::{}", camel(&b.field)))
                .collect();
            let _ = write!(
                o,
                "
    /// After a pick fills a one-object box, the next empty one becomes
    /// active (wrapping round), the usual way dialogs move on; a list box
    /// stays active, and with every box full the active one stays.
    fn advance(&mut self) {{
        let order = [{order}];
        let empty = |a: Active, s: &Self| match a {{
",
                order = order.join(", ")
            );
            for b in &singles {
                let _ = writeln!(
                    o,
                    "            Active::{} => s.data.{}.is_none(),",
                    camel(&b.field),
                    b.field
                );
            }
            if singles.len() < s.boxes.len() {
                o.push_str("            _ => false,\n");
            }
            o.push_str(
                "        };
        let Some(at) = order.iter().position(|a| *a == self.active) else {
            return;
        };
        if empty(self.active, self) {
            return;
        }
        if let Some(next) = order[at + 1..]
            .iter()
            .chain(&order[..at])
            .copied()
            .find(|a| empty(*a, self))
        {
            self.active = next;
        }
    }
",
            );
        }
        if subs {
            let _ = write!(
                o,
                "
    /// The face or edge of the body before the feature that a picked one
    /// stands for; `None` for other picks and for objects of later
    /// features. TODO({id}): when the result renames faces, map a picked
    /// face of this feature back to its input face (`shell.rs` does).
    fn input_sub(&self, cx: &Cx, item: &SelItem) -> Result<Option<SubName>, Failure> {{
        let SelItem::Sub {{ name, feature }} = item else {{
            return Ok(None);
        }};
        if !on_own_body(cx, self.editing, *feature) {{
            return Err(\"err_other_body\".into());
        }}
        if let Some(failure) = not_in_consumed_body(cx, self.editing, name) {{
            return Err(failure);
        }}
        let earlier = |f: FeatureId| self.editing.is_none_or(|me| cx.doc.precedes(f, me));
        let ok = match name {{
            SubName::Face(face) => earlier(face.feature),
            SubName::Edge(m) | SubName::Vertex(m) => m.faces.iter().all(|f| earlier(f.feature)),
        }};
        Ok(ok.then(|| name.clone()))
    }}
"
            );
        }
    }
    o.push_str("}\n\n");
    if subs {
        o.push_str(
            "/// Adds `x` to the list, or takes it out when it is there.
fn toggle<T: PartialEq>(list: &mut Vec<T>, x: T) {
    match list.iter().position(|y| *y == x) {
        Some(i) => {
            list.remove(i);
        }
        None => list.push(x),
    }
}

/// What a box of faces or edges shows: the object, or `N elements`.
fn filled(cx: &Cx, editing: Option<FeatureId>, names: &[SubName]) -> Option<Pick> {
    match names {
        [] => None,
        [name] => body(cx, editing)
            .and_then(|b| cx.build.shape(b))
            .and_then(|shape| {
                let sub = shape.resolve(name).ok()?;
                Some(Pick::Sub(shape.owner(name), sub))
            })
            .or(Some(Pick::Several(1))),
        names => Some(Pick::Several(names.len())),
    }
}

",
        );
    }
    // The Command impl.
}
