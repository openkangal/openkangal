// SPDX-License-Identifier: AGPL-3.0-or-later

use super::*;
use crate::artisan::ArtisanEdit;
use crate::doc::Document;
use crate::params::{ParamId, ParamRef};
use kangal_artisan::{NodeId, PortRef, Value};
use kangal_loop::{Blocks, REPEAT, VARIABLE};

struct Known;

impl Names for Known {
    fn dimension(&self, text: &str) -> Result<String, String> {
        let of = DimensionRef {
            document: "part-1".into(),
            parameter: ParamRef::User(ParamId(3)),
        };
        match text {
            "Thickness" => Ok(of.to_string()),
            _ => Err(format!("no dimension is called '{text}'")),
        }
    }

    fn value(&self, text: &str) -> Result<String, String> {
        Err(format!("no value is called '{text}'"))
    }

    fn study(&self, text: &str) -> Result<String, String> {
        Err(format!("no study is called '{text}'"))
    }
}

fn add(ty: &str) -> LoopEdit {
    LoopEdit::Blocks {
        change: ArtisanEdit::AddNode {
            ty: ty.into(),
            at: Some([10.0, 20.0]),
        },
    }
}

fn set(node: u32, name: &str, value: &str) -> LoopEdit {
    LoopEdit::Blocks {
        change: ArtisanEdit::SetOption {
            node: NodeId(node),
            name: name.into(),
            value: Value::Text(value.into()),
        },
    }
}

#[test]
fn references_are_written_and_read_back() {
    let of = DimensionRef {
        document: "a-b".into(),
        parameter: ParamRef::User(ParamId(3)),
    };
    assert_eq!(DimensionRef::parse(&of.to_string()), Some(of));
    let study = StudyRef {
        document: "a-b".into(),
        study: 4,
    };
    assert_eq!(StudyRef::parse(&study.to_string()), Some(study));
    assert_eq!(StudyRef::parse("a-b"), None);
}

#[test]
fn an_edited_graph_is_saved_and_opened_as_it_is() {
    let blocks = Blocks::standard();
    let mut doc = Document::new_design_loop("Graph1".into());
    let own = doc.design_loop_mut().unwrap();
    let mut edit = |e: LoopEdit| e.apply(&Known, &blocks, &mut own.graph);
    let variable = edit(add(VARIABLE)).unwrap().unwrap();
    edit(set(variable, "of", "Thickness")).unwrap();
    assert!(edit(set(variable, "of", "Width")).is_err());
    let doubled = edit(add("math.multiply@1")).unwrap().unwrap();
    let port = |node, port| PortRef::new(NodeId(node), port);
    edit(LoopEdit::Blocks {
        change: ArtisanEdit::Connect {
            from: port(variable, "value"),
            to: port(doubled, "a"),
        },
    })
    .unwrap();
    // The wire back is offered as a feedback wire, and refused as another.
    let back = edit(LoopEdit::Blocks {
        change: ArtisanEdit::Connect {
            from: port(doubled, "result"),
            to: port(variable, "value"),
        },
    });
    assert!(back.unwrap_err().contains("feedback wire"));
    edit(LoopEdit::ConnectBack {
        from: port(doubled, "result"),
        to: port(variable, "value"),
        start: vec![Value::Number(4.0)],
    })
    .unwrap();
    edit(add(REPEAT)).unwrap();
    own.same.begin(u64::MAX);
    let text = to_json_at(&doc, None);
    let read = Document::read(&text).unwrap();
    assert_eq!(read.state, doc.state);
    assert!(!read.is_part() && !read.is_modified());
}

#[test]
fn a_file_from_elsewhere_cannot_say_what_was_computed() {
    let blocks = Blocks::standard();
    let mut doc = Document::new_design_loop("Graph1".into());
    let own = doc.design_loop_mut().unwrap();
    let variable = add(VARIABLE).apply(&Known, &blocks, &mut own.graph);
    let variable = NodeId(variable.unwrap().unwrap());
    let clean = own.graph.clone();
    let node = own.graph.blocks.graph.node_mut(variable).unwrap();
    node.options
        .insert("=failed".into(), Value::Text("made up".into()));
    // Rounds that begin where there are none.
    own.history.first = 3;
    let read = Document::read(&to_json_at(&doc, None)).unwrap();
    let read = read.design_loop().unwrap();
    assert_eq!(read.graph, clean);
    assert_eq!(read.history, History::default());
}
