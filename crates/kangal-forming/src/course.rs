// SPDX-License-Identifier: AGPL-3.0-or-later
//! A sheet goes from tool to tool: laid down, pressed, cut, let go
//! (docs/design/sheet-forming.md, "Stages"). It is one sheet all the way, with
//! what its metal remembers.

use crate::bead::Bead;
use crate::cut::Cut;
use crate::press::{first_stand, press};
use crate::relax::relax;
use crate::result::{Formed, Log, Released, Shape};
use crate::sheet::Sheet;
use crate::study::rubs;
use crate::{weight, Blank, FormingError, Metal, Plan, Tool};

/// One press with its tools.
#[derive(Clone, Debug)]
pub struct Stage {
    pub tools: Vec<Tool>,
    /// The punch moves along -z, as when the sheet was turned over.
    pub back: bool,
    /// How far the punch goes from its first touch, mm.
    pub stroke: f64,
    /// `[depth in mm, force of the blank holder in N]` by rising depth, straight
    /// between and even beyond.
    pub holder: Vec<[f64; 2]>,
    /// Is the sheet let go before it? Its stresses go on with it otherwise.
    pub let_go: bool,
    pub beads: Vec<Bead>,
    /// Cuts after the press, before the sheet is let go.
    pub cuts: Vec<Cut>,
    /// The stand of the punch over that of the die at the end, both along the
    /// way of the punch; it takes the place of the stroke.
    pub(crate) closes: Option<f64>,
}

impl Stage {
    pub fn new(tools: Vec<Tool>, stroke: f64, holder_force: f64) -> Stage {
        Stage {
            tools,
            back: false,
            stroke,
            holder: vec![[0.0, holder_force]],
            let_go: true,
            beads: Vec::new(),
            cuts: Vec::new(),
            closes: None,
        }
    }

    pub(crate) fn along(&self) -> f64 {
        match self.back {
            true => -1.0,
            false => 1.0,
        }
    }

    pub(crate) fn holds(&self, depth: f64) -> f64 {
        let after = self.holder.partition_point(|r| r[0] <= depth);
        match (after.checked_sub(1), self.holder.get(after)) {
            (None, None) => 0.0,
            (Some(last), None) => self.holder[last][1],
            (None, Some(first)) => first[1],
            (Some(a), Some(b)) => {
                let a = self.holder[a];
                a[1] + (b[1] - a[1]) * (depth - a[0]) / (b[0] - a[0])
            }
        }
    }

    fn check(&self, blank: &Blank, metal: &Metal) -> Result<(), FormingError> {
        if !(self.stroke > 0.0 && self.stroke.is_finite()) {
            return Err(FormingError::input("the punch needs a stroke above zero"));
        }
        let sound = |r: &[f64; 2]| r[0].is_finite() && r[1].is_finite() && r[1] >= 0.0;
        if !self.holder.iter().all(sound) || self.holder.windows(2).any(|w| w[0][0] >= w[1][0]) {
            return Err(FormingError::input(
                "the blank holder presses with a force, not below zero, over a rising depth",
            ));
        }
        for t in &self.tools {
            t.friction.map_or(Ok(()), rubs)?;
        }
        for b in &self.beads {
            b.check(blank.thickness, metal)?;
        }
        self.cuts.iter().try_for_each(Cut::check)
    }
}

/// The way of a sheet through its presses.
#[derive(Clone, Debug, Default)]
pub struct Course {
    pub stages: Vec<Stage>,
    /// The sheet first sinks under its weight onto what lies below it. `true`:
    /// that is the die, for its weight points the way of the first punch;
    /// `false`: the blank holder.
    pub sinks: Option<bool>,
}

/// Forms the blank in one press. `go_on` hears how much is done, 0 to 1, and may
/// stop it.
pub fn form(
    blank: &Blank,
    metal: &Metal,
    tools: &[Tool],
    plan: &Plan,
    go_on: &mut dyn FnMut(f64) -> bool,
) -> Result<Formed, FormingError> {
    let stage = Stage::new(tools.to_vec(), plan.stroke, plan.holder_force);
    let course = Course {
        stages: vec![stage],
        sinks: None,
    };
    follow(blank, metal, &course, plan, go_on)
}

/// Forms the blank press by press. Stroke and holder force of `plan` do not count;
/// it is cut and let go after the last one as `plan` says.
pub fn follow(
    blank: &Blank,
    metal: &Metal,
    course: &Course,
    plan: &Plan,
    go_on: &mut dyn FnMut(f64) -> bool,
) -> Result<Formed, FormingError> {
    plan.check()?;
    blank.check(metal)?;
    let Some(last) = course.stages.last() else {
        return Err(FormingError::input("there is no press"));
    };
    for stage in &course.stages {
        stage.check(blank, metal)?;
    }
    let mut sheet = Sheet::new(blank, metal, plan.layers, plan.threads)?;
    let mut log = Log::new(&sheet, plan, course);
    let mut is_flat = true;
    if let Some(on_die) = course.sinks {
        let own = &course.stages[0];
        let stand = first_stand(own, blank.thickness, on_die)?;
        weight::sink(&mut sheet, own.along(), on_die, &stand, &mut log)?;
        log.keep(&sheet);
        is_flat = false;
    }
    let count = course.stages.len() as f64;
    for (n, stage) in course.stages.iter().enumerate() {
        let n = n as f64;
        if n > 0.0 && stage.let_go {
            let mut own = |done: f64| go_on((n + 0.2 * done) / count);
            let before = sheet.at.clone();
            let rested = relax(&mut sheet, None, &mut own)?;
            log.let_go(&sheet, &before, rested);
        }
        let from = if n > 0.0 && stage.let_go { 0.2 } else { 0.0 };
        let till = if plan.release { 0.8 } else { 1.0 };
        let mut own = |done: f64| go_on((n + from + (till - from) * done) / count);
        press(&mut sheet, stage, plan, is_flat, &mut log, &mut own)?;
        is_flat = false;
        for cut in &stage.cuts {
            let made = sheet.cut(cut, stage.along(), log.kept())?;
            log.refined(&made);
            log.freeze();
        }
    }
    if plan.release {
        let mut own = |done: f64| go_on((count - 0.2 + 0.2 * done) / count);
        let released = release(&mut sheet, plan, last.along(), &mut log, &mut own)?;
        log.done.released = Some(released);
    } else if !last.cuts.is_empty() {
        // Else no shape would show the last cut.
        log.keep(&sheet);
    }
    Ok(log.finish(&sheet))
}

/// Cuts and lets go.
fn release(
    sheet: &mut Sheet,
    plan: &Plan,
    along: f64,
    log: &mut Log,
    go_on: &mut dyn FnMut(f64) -> bool,
) -> Result<Released, FormingError> {
    if let Some(depth) = plan.trim {
        log.freeze();
        sheet.trim(log.kept(), |p| along * p.z >= depth);
        if sheet.cells.is_empty() {
            return Err(FormingError::input(
                "nothing is left after trimming: the cut lies deeper than the part",
            ));
        }
    }
    let before = sheet.at.clone();
    let rested = relax(sheet, None, go_on)?;
    let shape: Shape = log.shape(sheet);
    let triangles = sheet.triangles();
    let ways = sheet.at.iter().zip(&before);
    Ok(Released {
        shape,
        triangles,
        most: (ways.map(|(a, b)| (*a - *b).length())).fold(0.0, kangal_field::larger),
        rested,
    })
}
