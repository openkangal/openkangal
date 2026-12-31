// SPDX-License-Identifier: AGPL-3.0-or-later
//! Example: Thickness for a Stress Limit. The blocks of a whole design loop
//! put into an empty graph, ready but for the dimension to vary.

use crate::artisan::ArtisanEdit;
use crate::blocks::USUAL;
use crate::builder::{self, Builder};
use crate::command::{Command, Cx, Flow, Request};
use crate::design_loop::{LoopEdit, NUMBER, RESULT, STUDY};
use crate::graph_source::Sources;
use kangal_artisan::{PortRef, Value};
use kangal_loop::{REPEAT, REQUIREMENT, VARIABLE};

/// MPa; a usual allowable stress of mild steel.
const LIMIT: f64 = 150.0;
/// Percent the stress may be above the limit, which the rule comes to from
/// both sides.
const TOLERANCE: f64 = 1.0;
/// How much of the limit has to be used, so that a bar thick enough from the
/// beginning gets thinner.
const USED: f64 = 0.9;
/// mm, in the first round.
const FIRST: f64 = 5.0;

impl Builder<'_> {
    /// t' = t sqrt(stress / limit), as bending has it, until the limit is
    /// just kept.
    fn thickness(&mut self) -> Result<(), String> {
        let thickness = self.add(VARIABLE, [0.0, 0.0])?;
        // Between the two the canvas has the design with its study.
        let stress = self.add(RESULT, [460.0, 0.0])?;
        if let Some(study) = first_study(self.names) {
            self.option(stress, STUDY, Value::Text(study))?;
        }
        self.option(stress, NUMBER, Value::Text(USUAL.to_owned()))?;
        let limit = self.add(REQUIREMENT, [690.0, 0.0])?;
        self.change(ArtisanEdit::SetConstant {
            node: limit,
            port: "limit".into(),
            values: vec![Value::Number(LIMIT)],
        })?;
        self.option(limit, "tolerance", Value::Number(TOLERANCE))?;
        let root = self.add("math.sqrt@1", [920.0, 0.0])?;
        let next = self.add("math.multiply@1", [1150.0, 0.0])?;
        let enough = self.add("math.compare@1", [920.0, 130.0])?;
        self.option(enough, "operator", Value::Text(">=".into()))?;
        self.change(ArtisanEdit::SetConstant {
            node: enough,
            port: "b".into(),
            values: vec![Value::Number(USED)],
        })?;
        let repeat = self.add(REPEAT, [1150.0, 130.0])?;
        self.wire((stress, "value"), (limit, "value"))?;
        self.wire((limit, "use"), (root, "value"))?;
        self.wire((thickness, "value"), (next, "a"))?;
        self.wire((root, "result"), (next, "b"))?;
        self.wire((limit, "kept"), (repeat, "until"))?;
        self.wire((limit, "use"), (enough, "a"))?;
        self.wire((enough, "result"), (repeat, "until"))?;
        self.edit(LoopEdit::ConnectBack {
            from: PortRef::new(next, "result"),
            to: PortRef::new(thickness, "value"),
            start: vec![Value::Number(FIRST)],
        })?;
        Ok(())
    }
}

/// The first study that gives a stress.
fn first_study(sources: &Sources) -> Option<String> {
    let all = sources.named.iter();
    let mut studies = all.flat_map(|n| n.studies().iter().map(move |s| (n, s)));
    let gives_stress =
        |s: &crate::analysis::Study| crate::blocks::offered(s).iter().any(|o| o.id == USUAL);
    let (named, study) = studies.find(|(_, s)| gives_stress(s))?;
    Some(format!("{}\\{}", named.name(), study.name))
}

pub struct Example;

impl Command for Example {
    fn id(&self) -> &'static str {
        "graph_example"
    }

    fn prompt(&self) -> &'static str {
        "prompt_graph_example"
    }

    fn request(&self) -> Request {
        Request {
            pick: None,
            point: false,
            dialog: false,
        }
    }

    fn begin(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        builder::build(cx, |b| b.thickness())?;
        Ok(Flow::Finish)
    }
}
