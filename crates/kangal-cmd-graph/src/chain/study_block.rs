// SPDX-License-Identifier: AGPL-3.0-or-later
//! A block for every kind of study, made from its ports.

use super::ports::{inputs, outputs, GivesOut, Port, Takes};
use crate::analysis::{LeafValue, Study, StudyKind};
use crate::design_loop::{STUDY, STUDY_BLOCK as BEGINS};
use crate::i18n::{tr, Lang};
use kangal_artisan::node::OptionSpec;
use kangal_artisan::{Access, Group, NodeDef, PortSpec, Value, ValueType};
use kangal_loop::{give_outputs, Blocks, Role};

const VERSION: &str = "@1";

/// The block of `kind`: `study.static@1`.
pub(crate) fn block_id(kind: StudyKind) -> String {
    let command = kind.about().command;
    let own = command.strip_prefix("ana_case_").unwrap_or(command);
    format!("{BEGINS}{own}{VERSION}")
}

/// The kind a block computes, as a new study has it; none: another block.
pub(crate) fn kind_of(block: &str) -> Option<StudyKind> {
    if !is_study(block) {
        return None;
    }
    StudyKind::all_new().find(|k| block_id(*k) == block)
}

pub(crate) fn is_study(block: &str) -> bool {
    block.starts_with(BEGINS)
}

/// Does `study` belong into `block`?
pub(crate) fn fits(block: &str, study: &Study) -> bool {
    block_id(study.kind) == block
}

pub(crate) fn add(blocks: &mut Blocks) {
    for kind in StudyKind::all_new() {
        add_kind(blocks, kind);
    }
}

/// Blocks are described once, when the program starts, and stay.
fn kept(text: String) -> &'static str {
    Box::leak(text.into_boxed_str())
}

fn add_kind(blocks: &mut Blocks, kind: StudyKind) {
    let id = kept(block_id(kind));
    let (into, out) = (inputs(kind), outputs(kind));
    let into: Vec<_> = into.iter().map(|p| (input(p), p.what)).collect();
    let out: Vec<_> = out.iter().map(|p| (output(p), p.what)).collect();
    blocks.add(
        NodeDef {
            id,
            title: kind.about().base,
            summary: "Computes a study of an analysis with what is led into it",
            group: Group::Analysis,
            inputs: into.iter().map(|p| p.0.clone()).collect(),
            outputs: out.iter().map(|p| p.0.clone()).collect(),
            options: vec![OptionSpec {
                name: STUDY,
                default: Value::Text(String::new()),
                summary: "The study of an analysis: its bodies, supports, loads and settings",
            }],
            run: give_outputs,
        },
        Role::Task,
    );
    for (port, what) in into {
        if let Some(what) = what {
            blocks.takes(id, port.name, what);
        }
    }
    for (port, what) in out {
        if let Some(what) = what {
            blocks.gives(id, port.name, what);
        }
    }
}

fn input(p: &Port<Takes>) -> PortSpec {
    let (ty, summary) = match &p.role {
        Takes::Setting { value, .. } => (
            match value {
                LeafValue::Number(_) => ValueType::Number,
                LeafValue::Count(_) => ValueType::Integer,
                LeafValue::Switch(_) => ValueType::Bool,
                LeafValue::Name(_) => ValueType::Text,
            },
            "In place of the setting of the study",
        ),
        Takes::Conditions => (
            ValueType::Text,
            "Values of its supports and loads, from blocks Condition Value",
        ),
        Takes::Material => (ValueType::Text, "The name of a material of the library"),
        Takes::Curve => (
            ValueType::Point,
            "Its table: x and y of each point are the two columns",
        ),
        Takes::Course(c) if c.is_warmth() => (
            ValueType::Point,
            "A temperature over time: x is the time as in the study, y in kelvins",
        ),
        Takes::Course(_) => (
            ValueType::Point,
            "A size over time: x and y of each point are the two columns of its table",
        ),
        Takes::Moment => (
            ValueType::Number,
            "Which moment of a result over time goes in, s; without it the last",
        ),
        Takes::Place => (
            ValueType::Integer,
            "Of a body that stands several times where a result comes from, which one it is, from 1",
        ),
        Takes::Feed(_) => (
            ValueType::Handle,
            "The result of another study, in place of the one linked in the analysis",
        ),
        Takes::Pressure => (
            ValueType::Handle,
            "The pressure a flow has on the faces of the bodies, on top of the loads",
        ),
    };
    PortSpec::new(kept(p.name.clone()), ty, Access::Tree, summary).optional()
}

fn output(p: &Port<GivesOut>) -> PortSpec {
    let (ty, access) = match p.role {
        GivesOut::Number { several: false } => (ValueType::Number, Access::Item),
        GivesOut::Number { several: true }
        | GivesOut::Steps
        | GivesOut::States
        | GivesOut::History(_) => (ValueType::Number, Access::List),
        GivesOut::Result => (ValueType::Handle, Access::Item),
        // A column can have words.
        GivesOut::Table(_) => (ValueType::Any, Access::Tree),
        GivesOut::Chart(_) => (ValueType::Point, Access::Tree),
    };
    let summary = match p.role {
        GivesOut::Result => "The whole result, for another study",
        GivesOut::Table(_) => "A table: one branch for each column",
        GivesOut::Chart(_) => "The lines of a chart: one branch for each, x and y",
        GivesOut::History(_) => "The largest value of the field on each step",
        GivesOut::Steps => "What each step of the result is at",
        GivesOut::States => {
            "Of a study computed in several states, the time of each, s, or its number"
        }
        GivesOut::Number { .. } => "A number of the result",
    };
    PortSpec::new(kept(p.name.clone()), ty, access, summary)
}

/// The name of port `name` of `kind` in words, once the texts are there.
pub(crate) fn port_name(lang: Lang, kind: StudyKind, name: &str) -> Option<&'static str> {
    let own = outputs(kind).into_iter().find(|p| p.name == name);
    own.and_then(|p| p.key).map(|k| tr(lang, k))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_kind_is_a_block_of_its_own() {
        let mut blocks = Blocks::standard();
        add(&mut blocks);
        for kind in StudyKind::all_new() {
            let id = block_id(kind);
            assert!(blocks.registry().get(&id).is_some(), "{id}");
            assert_eq!(blocks.role(&id), Some(Role::Task));
            assert_eq!(
                kind_of(&id).map(|k| k.about().command),
                Some(kind.about().command)
            );
        }
        assert_eq!(kind_of("design.study_result@1"), None);
    }
}
