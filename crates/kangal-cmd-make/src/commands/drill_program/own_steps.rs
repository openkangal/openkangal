// SPDX-License-Identifier: AGPL-3.0-or-later
//! Drill Program by lists of steps the person wrote for kinds of holes
//! (docs/design/tool-paths.md, "Own steps").

use super::super::hole_steps::{self, list_of, plan, Steps, Ways, With, Wrong, POINT};
use super::*;

/// The lists as they were written, and what became of them.
#[derive(Default)]
pub(super) struct OwnSteps {
    pub text: String,
    lists: Vec<Steps>,
    unread: Option<Wrong>,
    /// Why nothing is made by them now.
    pub wrong: Option<Wrong>,
}

impl OwnSteps {
    pub fn set(&mut self, text: &str) {
        text.trim().clone_into(&mut self.text);
        (self.lists, self.unread) = match hole_steps::read(text) {
            Ok(lists) => (lists, None),
            Err(why) => (Vec::new(), Some(why)),
        };
    }

    /// Are there any? Without them the program is what it always was.
    pub fn told(&self) -> bool {
        !self.text.is_empty()
    }

    /// The name of the list for `bore`.
    pub fn name(&self, bore: &Bore) -> Option<&str> {
        list_of(&self.lists, bore).map(|l| l.name.as_str())
    }
}

impl DrillProgram {
    /// The works by the lists, and the way between the holes.
    pub(super) fn stepped(&self, on: &Clamped) -> Result<(Vec<Work>, f64), Wrong> {
        if let Some(why) = &self.steps.unread {
            return Err(why.clone());
        }
        let ways = Ways {
            drive: &|b, d| self.deep(b, d),
            tip: self.tip,
            out: self.out,
            tops: self.tops,
            threads: self.threads,
        };
        let stages = plan(&self.chosen(), &self.steps.lists, &ways)?;
        let (mut works, mut way) = (Vec::new(), 0.0);
        let mut known: Vec<With> = Vec::new();
        for stage in &stages {
            // A tool that comes twice keeps its number.
            let place = known.iter().position(|w| w.is(&stage.with));
            let place = place.unwrap_or_else(|| {
                known.push(stage.with);
                known.len() - 1
            });
            let number = self.program.first_tool + place as u32;
            let by = match stage.with {
                With::Drill(d) => self.drill(d, number),
                With::Centre(d) => By {
                    name: format!("{} {d:.3}, 90", self.word("dri_centre")),
                    cycle: Cycle::Drill,
                    end: tip(d, POINT),
                    ..self.drill(d, number)
                },
                With::Reamer(d) => By {
                    name: format!("{} {d:.3}", self.word("dri_reamer")),
                    cycle: Cycle::Ream,
                    end: 0.0,
                    ..self.drill(d, number)
                },
                With::After(tool) => self.follower(&tool, &stage.holes, number),
            };
            let (work, own) = self.over(on, &stage.holes, by);
            works.push(work);
            way += own;
        }
        Ok((works, way))
    }

    /// Lists nothing can be made by are not kept either.
    pub(super) fn unhindered(&self) -> Result<(), &'static str> {
        let of_face = self.steps.wrong.as_ref().filter(|_| self.on.is_some());
        of_face.map_or(Ok(()), |(key, _)| Err(*key))
    }

    /// The sentence about the lists, for the window.
    pub(super) fn steps_said(&self) -> Option<String> {
        if let Some((key, what)) = &self.steps.wrong {
            return Some(format!("{}: {what}", self.word(key)));
        }
        let none = |b: &&&Bore| self.steps.name(b).is_none();
        let left = self.chosen().iter().filter(none).count();
        (self.steps.told() && left > 0)
            .then(|| words::filled(&self.word("dri_steps_none"), &[left.to_string()]))
    }
}
