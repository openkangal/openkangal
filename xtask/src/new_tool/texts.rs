// SPDX-License-Identifier: AGPL-3.0-or-later
//! The generated tests, registration, texts, help, icon and tree rows.

use super::names::*;
use super::spec::*;
use super::TODO_TR;
use std::fmt::Write as _;

pub(super) fn session_tests(s: &Spec) -> String {
    let id = &s.id;
    let mut keys: Vec<String> = s
        .params
        .iter()
        .map(|p| s.key(&p.field))
        .chain(s.boxes.iter().map(|b| s.key(&b.field)))
        .map(|k| {
            format!(
                "    assert!(rows.contains(&\"{k}\"), \"no row {k}\");
"
            )
        })
        .collect();
    keys.dedup();
    let first_missing = s.boxes.first().map_or(format!("err_{id}_not_built"), |b| {
        format!("err_{id}_no_{}", b.field)
    });
    format!(
        "// SPDX-License-Identifier: AGPL-3.0-or-later
//! {name}, driven through the session like a user (made by `cargo xtask
//! new-tool`). TODO({id}): the behaviour tests: both flows, the refusals in
//! words, parameters, undo / redo, save / open, redefine, an upstream edit
//! (session_thickness_tests.rs is a model).

use crate::command::FieldValue;
use crate::session::Session;
use crate::sketch::SketchEntity;
use glam::DVec2;

/// A 40 x 20 x 10 block padded from a sketch on the xy plane.
fn block() -> Session {{
    let mut s = Session::new();
    assert!(s.run(\"sketch\"));
    let xy = s.cx.doc.state.features[0].id;
    s.click(xy, false);
    let sketch = s.cx.active_sketch.expect(\"the plane was accepted\");
    let p = [
        DVec2::new(0.0, 0.0),
        DVec2::new(40.0, 0.0),
        DVec2::new(40.0, 20.0),
        DVec2::new(0.0, 20.0),
    ];
    let sk = s.cx.doc.sketch_mut(sketch).unwrap();
    for i in 0..4 {{
        sk.add(SketchEntity::Line {{
            a: p[i],
            b: p[(i + 1) % 4],
        }});
    }}
    assert!(s.run(\"exit_sketch\"));
    assert!(s.run(\"pad\"));
    s.set_field(\"f_length\", FieldValue::Length(10.0));
    s.ok();
    assert_eq!(s.error, None);
    s
}}

#[test]
fn the_dialog_opens_with_its_rows_and_waits_for_input() {{
    let mut s = block();
    s.click_empty();
    assert!(s.run(\"{id}\"));
    let rows: Vec<&str> = s
        .dialog()
        .expect(\"the dialog is open\")
        .iter()
        .map(|f| f.key)
        .collect();
{keys}    // OK says what is missing (or, until the geometry is written, that it
    // is not built) and keeps the dialog open.
    s.ok();
    assert_eq!(s.error, Some(\"{first_missing}\"));
    assert!(s.dialog().is_some());
}}
",
        name = s.name,
        keys = keys.concat()
    )
}

pub(super) fn registration(s: &Spec, order: u64, item: u64) -> String {
    format!(
        "    // {name} (made by `cargo xtask new-tool`).
    r.command(
        Cmd::new(\"{id}\")
            .on(PD)
            .create(|_| Box::new(crate::commands::{cmd}::default()))
            .order({order}),
    );
    r.item(\"{group}\", {item}, \"{id}\");
    r.feature(crate::registry::FeatureHooks {{
        kind: \"{kind}\",
        command: Some(\"{id}\"),
        tree_icon: \"{id}\",
    }});
",
        name = s.name,
        id = s.id,
        cmd = s.command(),
        group = s.group,
        kind = s.kind
    )
}

pub(super) fn text_rows(s: &Spec) -> String {
    let id = &s.id;
    let lower = s.name.to_lowercase();
    let mut rows: Vec<(String, String)> = vec![
        (id.clone(), s.name.clone()),
        (format!("{id}_title"), s.title.clone()),
    ];
    if s.boxes.is_empty() {
        rows.push((format!("prompt_{id}"), "Set the values; then OK".into()));
    }
    for b in &s.boxes {
        let what = label(&b.field).to_lowercase();
        rows.push((
            format!("prompt_{id}_{}", b.field),
            format!("Select the {what}; then OK"),
        ));
    }
    for p in &s.params {
        rows.push((s.key(&p.field), label(&p.field)));
    }
    for b in &s.boxes {
        rows.push((s.key(&b.field), label(&b.field)));
    }
    rows.push((s.key("state"), "Note".into()));
    for b in &s.boxes {
        rows.push((
            format!("err_{id}_no_{}", b.field),
            format!("Select the {}", label(&b.field).to_lowercase()),
        ));
    }
    rows.push((
        format!("err_{id}_no_body"),
        format!("There is no solid to apply the {lower} to: pad or shaft something first"),
    ));
    rows.push((
        format!("err_{id}_not_built"),
        format!("The {lower} cannot be built yet"),
    ));
    let mut out = format!(
        "    // {name} (made by `cargo xtask new-tool`): TODO({id}) the Turkish column.\n",
        name = s.name
    );
    for (k, en) in rows {
        let _ = writeln!(out, "    (\"{k}\", \"{en}\", \"{TODO_TR}\"),");
    }
    out
}

pub(super) fn help_entry(s: &Spec, en: &str, dev: &str) -> String {
    let (id, file, kind) = (&s.id, &s.file, &s.kind);
    let (krate, tests) = (&s.krate, s.area());
    let mut inputs = String::new();
    for p in &s.params {
        let _ = writeln!(
            inputs,
            "            {en}(\"{}: TODO({id}).\"),",
            label(&p.field)
        );
    }
    for b in &s.boxes {
        let _ = writeln!(
            inputs,
            "            {en}(\"{}: TODO({id}).\"),",
            label(&b.field)
        );
    }
    let mut events = String::from("run; ");
    if !s.boxes.is_empty() {
        events.push_str("click_sub / click (fills the active box); ");
    }
    let rows: Vec<String> = s
        .params
        .iter()
        .map(|p| s.key(&p.field))
        .chain(s.boxes.iter().map(|b| s.key(&b.field)))
        .collect();
    let _ = write!(
        events,
        "set_field {}; ok / cancel; activate to redefine",
        rows.join(" / ")
    );
    format!(
        "    ToolHelp {{
        id: \"{id}\",
        summary: {en}(\"TODO({id}): what it does, in one line.\"),
        when: {en}(\"TODO({id}): when to use it.\"),
        steps: &[
            {en}(\"Command first: click {name}; the dialog opens at once with its boxes empty.\"),
            {en}(\"TODO({id}): fill the boxes and set the values.\"),
            {en}(\"The preview shows the changed body. Press OK (Enter) or Cancel (Esc).\"),
        ],
        inputs: &[
{inputs}        ],
        creates: {en}(\"A {kind} feature under the body, changing its solid. TODO({id}): face names, parameters. One undo step.\"),
        shortcuts: {en}(\"Double-click it in the tree to change it.\"),
        tips: {en}(\"TODO({id}): what is refused, and why.\"),
        dev: {dev} {{
            code: \"commands::{file} ({cmd}); {file}::{file}\",
            files: &[
                \"crates/{krate}/src/commands/{file}.rs\",
                \"crates/kangal-model/src/{file}.rs\",
                \"crates/kangal-model/src/doc/solid_edit.rs\",
            ],
            events: \"{events}\",
            data: \"FeatureKind::{kind}({kind})\",
            kernel: \"TODO({id})\",
            tests: &[\"crates/kangal-commands/tests/{tests}/session_{file}_tests.rs::the_dialog_opens_with_its_rows_and_waits_for_input\"],
            notes: &[],
        }},
    }},
",
        name = s.name,
        cmd = s.command()
    )
}

pub(super) fn icon_fn(s: &Spec) -> String {
    format!(
        "
fn {id}(pen: &Pen) {{
    let (fg, accent) = (pen.fg, pen.accent);
    // TODO({id}): an original drawing of the tool. Until then a block with
    // an accent bar, so the button is not empty.
    pen.closed(&[(0.12, 0.34), (0.88, 0.34), (0.88, 0.86), (0.12, 0.86)], fg);
    pen.line(&[(0.12, 0.16), (0.88, 0.16)], accent);
}}
",
        id = s.id
    )
}

pub(super) fn tree_json(s: &Spec) -> String {
    let mut out = format!("FeatureKind::{}(x) => {{\n", s.kind);
    for p in &s.params {
        let v = match p.unit {
            Unit::Length => format!("x.{}", p.field),
            Unit::Angle => format!("x.{}.to_degrees()", p.field),
        };
        let _ = writeln!(out, "    row[\"{}\"] = num({v});", p.field);
    }
    for b in &s.boxes {
        let f = &b.field;
        let _ = match b.kind {
            BoxKind::Faces => writeln!(
                out,
                "    row[\"{f}\"] = json!(x\n        .{f}\n        .iter()\n        .map(|n| sub_text(s, f.id, &SubName::Face(*n)))\n        .collect::<Vec<_>>());"
            ),
            BoxKind::Edges => writeln!(
                out,
                "    row[\"{f}\"] = json!(x\n        .{f}\n        .iter()\n        .map(|m| sub_text(s, f.id, &SubName::Edge(m.clone())))\n        .collect::<Vec<_>>());"
            ),
            BoxKind::Element => writeln!(
                out,
                "    row[\"{f}\"] = json!(x.{f}.as_ref().map(|r| reference_text(s, r)));"
            ),
        };
    }
    out.push('}');
    out
}
