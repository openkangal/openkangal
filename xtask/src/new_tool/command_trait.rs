// SPDX-License-Identifier: AGPL-3.0-or-later
//! The generated `Command` implementation of a tool.

use super::names::*;
use super::spec::*;
use std::fmt::Write as _;

pub(super) fn dialog(o: &mut String, s: &Spec) {
    let (id, kind, cmd) = (&s.id, &s.kind, s.command());
    let boxes = !s.boxes.is_empty();
    let _ = write!(
        o,
        "impl Command for {cmd} {{
    fn id(&self) -> &'static str {{
        \"{id}\"
    }}

    fn prompt(&self) -> &'static str {{
"
    );
    if boxes {
        o.push_str("        match self.active {\n");
        for b in &s.boxes {
            let _ = writeln!(
                o,
                "            Active::{} => \"prompt_{id}_{}\",",
                camel(&b.field),
                b.field
            );
        }
        o.push_str("        }\n");
    } else {
        let _ = writeln!(o, "        \"prompt_{id}\"");
    }
    o.push_str(
        "    }

    fn editing(&self) -> Option<FeatureId> {
        self.editing
    }

    fn request(&self) -> Request {
        Request {
",
    );
    if boxes {
        o.push_str("            // TODO: narrow the filters to what each box takes.\n            pick: Some(match self.active {\n");
        for b in &s.boxes {
            let filter = match b.kind {
                BoxKind::Faces => "SelFilter::Face",
                BoxKind::Edges => "SelFilter::EdgeOrFace",
                // Planes, faces, edges and whole surfaces, curves and points:
                // `Geometry` would drop a surface or curve result silently.
                BoxKind::Element => "SelFilter::Wireframe",
            };
            let _ = writeln!(
                o,
                "                Active::{} => {filter},",
                camel(&b.field)
            );
        }
        o.push_str("            }),\n");
    } else {
        o.push_str("            pick: None,\n");
    }
    o.push_str(
        "            point: false,
            dialog: true,
        }
    }

    fn fields(&self) -> Vec<Field> {
        let mut rows = vec![
",
    );
    for p in &s.params {
        let v = match p.unit {
            Unit::Length => "Length",
            Unit::Angle => "Angle",
        };
        let _ = writeln!(
            o,
            "            Field {{\n                key: {},\n                value: FieldValue::{v}(self.data.{}),\n            }},",
            const_name(&p.field),
            p.field
        );
    }
    for (i, b) in s.boxes.iter().enumerate() {
        let _ = writeln!(
            o,
            "            Field {{\n                key: {},\n                value: FieldValue::Slot {{\n                    filled: self.filled[{i}],\n                    active: self.active == Active::{},\n                }},\n            }},",
            const_name(&b.field),
            camel(&b.field)
        );
    }
    o.push_str(
        "        ];
        rows.extend(feature::note_row(NOTE, self.note()));
        rows
    }

    fn text(&self, key: &str, lang: Lang) -> String {
        feature::note_text(key, NOTE, self.note(), lang)
    }

    fn sync(&mut self, cx: &mut Cx) {
",
    );
    if boxes {
        o.push_str("        self.filled = [\n");
        for b in &s.boxes {
            let f = &b.field;
            let _ = match b.kind {
                BoxKind::Faces => writeln!(
                    o,
                    "            filled(\n                cx,\n                self.editing,\n                &self.data.{f}.iter().map(|f| SubName::Face(*f)).collect::<Vec<_>>(),\n            ),"
                ),
                BoxKind::Edges => writeln!(
                    o,
                    "            filled(\n                cx,\n                self.editing,\n                &self.data.{f}.iter().map(|m| SubName::Edge(m.clone())).collect::<Vec<_>>(),\n            ),"
                ),
                BoxKind::Element => writeln!(
                    o,
                    "            self.data\n                .{f}\n                .as_ref()\n                .map(|r| crate::transformation::pick_of(cx, r)),"
                ),
            };
        }
        o.push_str("        ];\n");
    }
    o.push_str(
        "        self.update(cx);
    }

",
    );
    if s.params.len() + s.boxes.len() == 1 {
        // One row: the match keeps the shape the next row slots into.
        o.push_str("    #[allow(clippy::single_match)]\n");
    }
    o.push_str("    fn set_field(&mut self, key: &str, value: FieldValue) {\n");
    if boxes {
        o.push_str("        self.refused = None;\n");
    }
    o.push_str("        match (key, value) {\n");
    for p in &s.params {
        let v = match p.unit {
            Unit::Length => "Length",
            Unit::Angle => "Angle",
        };
        let _ = writeln!(
            o,
            "            ({}, FieldValue::{v}(v)) => self.data.{} = v,",
            const_name(&p.field),
            p.field
        );
    }
    for b in &s.boxes {
        let clear = if b.kind == BoxKind::Element {
            format!("self.data.{} = None", b.field)
        } else {
            format!("self.data.{}.clear()", b.field)
        };
        let _ = writeln!(
            o,
            "            ({}, FieldValue::Slot {{ filled, active }}) => {{
                if filled.is_none() {{
                    {clear};
                }}
                if active {{
                    self.active = Active::{};
                }}
            }}",
            const_name(&b.field),
            camel(&b.field)
        );
    }
    o.push_str("            _ => {}\n        }\n    }\n\n");
    if boxes {
        o.push_str(
            "    fn pick(&mut self, cx: &mut Cx, item: &SelItem) -> Flow {
        self.refused = self.pick_item(cx, item).err();
        self.show_selection(cx);
        Flow::Continue
    }

",
        );
    }
    o.push_str(
        "    fn preview(&self, _cx: &Cx) -> Option<Mesh> {
        self.outcome().made().cloned()
    }

    /// The preview is the whole changed body: it is drawn instead of it.
    fn preview_replaces(&self, cx: &Cx) -> Option<FeatureId> {
        body(cx, self.editing)
    }

    fn preview_solid(&self) -> Option<&kangal_kernel::brep::Solid> {
        self.computed.as_ref()?.solid.as_ref()
    }

    /// A solid feature: refused while a geometrical set is in work.
    fn needs_body(&self) -> bool {
        true
    }

",
    );
    if boxes {
        let held: Vec<String> = s
            .boxes
            .iter()
            .map(|b| {
                if b.kind == BoxKind::Element {
                    format!("self.data.{}.is_some()", b.field)
                } else {
                    format!("!self.data.{}.is_empty()", b.field)
                }
            })
            .collect();
        let _ = write!(
            o,
            "    /// The boxes are shown as the selection: Cancel takes them back.
    fn holds_pick(&self) -> bool {{
        {}
    }}

",
            held.join(" || ")
        );
    }
    let _ = write!(
        o,
        "    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {{
        self.update(cx);
        self.outcome().ready()?;
        feature::commit(
            cx,
            self.editing,
            \"{kind}\",
            FeatureKind::{kind}(self.data.clone()),
        );
        Ok(Flow::Finish)
    }}
}}
"
    );
}
