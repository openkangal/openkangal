// SPDX-License-Identifier: AGPL-3.0-or-later
//! What another computer gives as an answer, before anything here counts on
//! it. The decoders have held every length and number of a node against what
//! is there; here is what lies between the parts of an answer: whose it is,
//! whether it is of the right kind, whether its bodies are in its fields, and
//! whether the step a picture shows first is there with something to show.
//! Whether the numbers are right nobody can see from them.

use super::Answer;
use crate::analysis::{Analysis, ItemId, Solution, SolvedBody, StudyKind, Values};
use crate::analysis_fields::{Fields, Step};
use crate::picture::has_values;

/// Sentences of a solution, and the letters of one.
const NOTES: usize = 1000;
const LETTERS: usize = 20_000;

/// Is `[from, to]` a part of `count` things?
fn is_part([from, to]: [usize; 2], count: usize) -> bool {
    from <= to && to <= count
}

/// Is there what the pictures of such a study count on: the step they show
/// first, and in it the usual value of the kind?
fn is_drawable(kind: StudyKind, values: &Values, fields: &Fields) -> Result<(), String> {
    if !kind.draws(values) {
        return Ok(());
    }
    let told = values.telling_step();
    let step = fields.steps.get(told);
    let step = step.ok_or("the step it shows first is not there")?;
    let all = kind.about().gives.fields;
    let has = |shown| has_values(step, shown);
    let is_there = match kind {
        // Not every study of a described kind looks for all of them, and what
        // a fluid does, or light, need not be on the faces.
        StudyKind::Form(_) => all.iter().copied().any(has) || is_followed(step),
        _ => all.first().copied().is_none_or(has),
    };
    match is_there {
        true => Ok(()),
        false => Err("the values its picture shows are missing".into()),
    }
}

/// Is there something to see in it beside the faces?
fn is_followed(step: &Step) -> bool {
    step.room.is_some() || !step.ways.is_empty()
}

fn is_sound(a: &Analysis, id: ItemId, solution: &Solution, fields: &Fields) -> Result<(), String> {
    let study = a.study(id).ok_or("it is of a study that is not here")?;
    if !study.kind.has_given(&solution.values) {
        return Err("it is of another kind of study".into());
    }
    let short = |text: &String| text.len() <= LETTERS;
    if solution.notes.len() > NOTES || !solution.notes.iter().all(short) {
        return Err("it says too much".into());
    }
    is_drawable(study.kind, &solution.values, fields)?;
    // Without fields nothing is cut out of them.
    if fields.steps.is_empty() {
        return Ok(());
    }
    let (nodes, skin) = (fields.skin.nodes.len(), fields.skin.triangles.len());
    let is_there = |b: &SolvedBody| is_part(b.nodes, nodes) && is_part(b.skin, skin);
    match solution.bodies.iter().all(is_there) {
        true => Ok(()),
        false => Err("a body is not in its fields".into()),
    }
}

impl Answer {
    /// Can it be the answer for `study` of `a`? Else why not, in words.
    pub(super) fn fits(&self, a: &Analysis, study: ItemId) -> Result<(), String> {
        let (solution, fields) = match &self.outcome {
            Ok(own) => own,
            // Only words, shown as such.
            Err(why) if why.text.len() <= LETTERS => return Ok(()),
            Err(_) => return Err("it says too much".into()),
        };
        is_sound(a, study, solution, fields)?;
        let ring = a.ring_of(study);
        let mut seen = vec![study];
        for (id, solution, fields) in &self.others {
            if !ring.contains(id) || seen.contains(id) {
                return Err("it has a study nobody asked for".into());
            }
            seen.push(*id);
            is_sound(a, *id, solution, fields)?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analysis::{FormValues, FrequencyValues, Shown, StaticValues};
    use crate::analysis_fields::Skin;
    use std::sync::Arc;

    /// Three nodes, one triangle, one step, and a body in it.
    fn answer(values: Values, nodes: [usize; 2]) -> Answer {
        let mut solution = Solution::new("stamp".into(), 3, 1, values);
        solution.bodies.push(SolvedBody {
            body: 1,
            nodes,
            skin: [0, 1],
        });
        let skin = Skin {
            nodes: vec![glam::DVec3::ZERO; 3],
            triangles: vec![[0, 1, 2]],
            ..Skin::default()
        };
        let fields = Fields {
            skin: Arc::new(skin),
            steps: vec![Step {
                von_mises: vec![1.0; 3],
                displacement: vec![glam::DVec3::X; 3],
                ..Step::default()
            }],
        };
        Answer {
            outcome: Ok((solution, Arc::new(fields))),
            others: Vec::new(),
            meshes: Vec::new(),
            refined: Vec::new(),
            past: None,
        }
    }

    #[test]
    fn an_answer_that_does_not_fit_is_refused() {
        let mut a = Analysis::new();
        let study = a.add_study(StudyKind::Static, 0, None);
        let stands = || Values::Static(StaticValues::default());
        assert_eq!(answer(stands(), [0, 3]).fits(&a, study), Ok(()));
        assert!(answer(stands(), [0, 4]).fits(&a, study).is_err());
        assert!(answer(stands(), [3, 2]).fits(&a, study).is_err());
        let swings = Values::Frequency(FrequencyValues {
            mass: 1.0,
            modes: Vec::new(),
        });
        assert!(answer(swings, [0, 3]).fits(&a, study).is_err());
        assert!(answer(stands(), [0, 3]).fits(&a, study + 77).is_err());
        // One more study than was asked for.
        let mut more = answer(stands(), [0, 3]);
        if let Ok((solution, fields)) = answer(stands(), [0, 3]).outcome {
            more.others.push((study, solution, fields));
        }
        assert!(more.fits(&a, study).is_err());
    }

    #[test]
    fn a_part_lies_within() {
        assert!(is_part([0, 5], 5) && is_part([5, 5], 5) && is_part([0, 0], 0));
        assert!(!is_part([0, 6], 5) && !is_part([3, 2], 5));
        assert!(!is_part([usize::MAX, 0], 5) && !is_part([0, usize::MAX], 5));
    }

    /// `answer` with other fields.
    fn with(values: Values, change: fn(&mut Fields)) -> Answer {
        let mut out = answer(values, [0, 3]);
        if let Ok((_, fields)) = &mut out.outcome {
            change(Arc::make_mut(fields));
        }
        out
    }

    #[test]
    fn an_answer_without_its_picture_is_refused() {
        let mut a = Analysis::new();
        let study = a.add_study(StudyKind::Static, 0, None);
        let stands = || Values::Static(StaticValues::default());
        let why = |answer: Answer| answer.fits(&a, study).unwrap_err();
        assert!(why(with(stands(), |f| f.steps.clear())).contains("step"));
        // The displacement does not stand in for the stress.
        let bare = with(stands(), |f| f.steps[0].von_mises.clear());
        assert!(why(bare).contains("missing"));
        assert_eq!(with(stands(), |_| ()).fits(&a, study), Ok(()));
    }

    #[test]
    fn the_step_shown_first_is_there() {
        // A described kind with pictures says itself which step it is.
        let shows = |k: &StudyKind| k.about().gives.fields.contains(&Shown::VonMises);
        let mut described = StudyKind::all_new().filter(|k| k.form().is_some());
        let kind = described.find(shows).unwrap();
        let form = kind.form().unwrap().of;
        let told = |step| Values::Form(FormValues::of(form).first_shown(step));
        let fields = |change: fn(&mut Fields)| match with(told(0), change).outcome {
            Ok((_, fields)) => fields,
            Err(_) => unreachable!(),
        };
        let whole = fields(|_| ());
        assert_eq!(is_drawable(kind, &told(0), &whole), Ok(()));
        assert!(is_drawable(kind, &told(1), &whole).is_err());
        assert!(is_drawable(kind, &told(usize::MAX), &whole).is_err());
        let bare = fields(|f| f.steps[0] = Step::default());
        assert!(is_drawable(kind, &told(0), &bare).is_err());
        // Without a shape there is nothing to draw, and nothing is asked.
        let still = Values::Frequency(FrequencyValues {
            mass: 1.0,
            modes: Vec::new(),
        });
        let modes = StudyKind::Frequency { modes: 1 };
        assert_eq!(is_drawable(modes, &still, &Fields::default()), Ok(()));
    }
}
