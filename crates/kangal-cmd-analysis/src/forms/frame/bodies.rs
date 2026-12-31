// SPDX-License-Identifier: AGPL-3.0-or-later
//! The bars of a Frame study: the shape of each body, with the section that is asked
//! for it, and the ends that are let go (docs/design/frame-case.md).

use super::super::conditions::OnEach;
use crate::analysis::{Settings, BAR_ASKS, END_HINGE, FRAME};
use crate::analysis_source::Source;
use crate::engines::{BodyOf, Job};
use crate::forms::list::Entry;
use glam::DVec3;
use kangal_analysis::thin::bars::{bar_from, bar_of, BarShape, EndHinge, LetGo};
use kangal_analysis::thin::frame::Profile;
use kangal_analysis::{AnalysisError, Watch};

/// N·mm in a N·m.
const METRE: f64 = 1000.0;

/// The bodies there are, for the list in the dialog.
pub(super) fn entries(source: &Source) -> Vec<Entry> {
    let own = source.solids().map(|s| Entry {
        id: s.feature.0.to_string(),
        name: source.name(s.feature),
        asks: BAR_ASKS.to_vec(),
    });
    own.collect()
}

/// The section given for a body; `None`: that it is drawn with.
fn given(s: &Settings) -> Option<Profile> {
    let round = 0.0;
    let (height, width) = (s.get("height"), s.get("width"));
    let (wall, flange) = (s.get("wall"), s.get("flange"));
    let web = wall;
    let diameter = s.get("diameter");
    Some(match s.chosen("section") {
        "i" => Profile::I {
            height,
            width,
            web,
            flange,
            round,
        },
        "u" => Profile::U {
            height,
            width,
            web,
            flange,
            round,
        },
        "t" => Profile::T {
            height,
            width,
            web,
            flange,
            round,
        },
        "l" => Profile::L {
            height,
            width,
            wall,
            round,
        },
        "box" => Profile::Box {
            height,
            width,
            wall,
            round,
        },
        "tube" => Profile::Tube { diameter, wall },
        "flat" => Profile::Bar { height, width },
        "rod" => Profile::Rod { diameter },
        _ => return None,
    })
}

fn named(body: &BodyOf, why: impl std::fmt::Display) -> AnalysisError {
    AnalysisError::Condition(format!("{}: {why}", body.name))
}

fn shape(job: &Job, body: &BodyOf, watch: &Watch) -> Result<BarShape, AnalysisError> {
    let own = &body.solid.solid;
    let found = match super::given::bar(job.source, body.solid.feature) {
        Some(plain) => bar_from(&plain.solid, own, watch.stopped),
        None => bar_of(own, watch.stopped),
    };
    let found = found.map_err(|e| match e {
        AnalysisError::Condition(why) => named(body, why),
        e => e,
    })?;
    let id = body.solid.feature.0.to_string();
    let list = FRAME.list.as_ref();
    let Some(asked) = list.map(|l| l.settings_of(&job.study.entries, &id)) else {
        return Ok(found);
    };
    let Some(profile) = given(&asked) else {
        return Ok(found);
    };
    let section = profile.section().map_err(|_| {
        named(
            body,
            "the sizes given for its section do not fit together: walls and flanges must be \
             thinner than half its height and width",
        )
    })?;
    let drawn = found.section.area;
    let area = section.area;
    let was_pipe = found.tube.is_some();
    let offset = [asked.get("aside"), asked.get("above")];
    let mut out = found.given(section, asked.get("turned"), offset);
    // What was said of the drawn section does not hold for this one.
    out.notes = vec![format!(
        "computed with the section given, of {area:.1} mm\u{b2}, not with the drawn one of \
         {drawn:.1} mm\u{b2}"
    )];
    if was_pipe {
        out.notes.push(
            "with a section given it is a bar, no longer a pipe: that its bends go oval and the \
             pull of an inner pressure are not counted"
                .into(),
        );
    }
    Ok(out)
}

/// The line and the section of every body.
pub(super) fn shapes(
    job: &Job,
    bodies: &[BodyOf],
    watch: &Watch,
) -> Result<Vec<BarShape>, AnalysisError> {
    bodies.iter().map(|b| shape(job, b, watch)).collect()
}

/// What lets the ends of each body go.
pub(super) fn hinges(on: &OnEach, bodies: usize) -> Result<Vec<Vec<EndHinge>>, AnalysisError> {
    let mut out = vec![Vec::new(); bodies];
    for (item, s, faces) in on.of_form(END_HINGE.id)? {
        let lets = match s.chosen("lets") {
            "about" => LetGo::About(match s.chosen("about") {
                "x" => DVec3::X,
                "z" => DVec3::Z,
                _ => DVec3::Y,
            }),
            "ball" => LetGo::Ball,
            "slides" => LetGo::Slides,
            _ => LetGo::Bends,
        };
        let stiffness = match lets {
            LetGo::Slides => s.get("slide_stiffness"),
            _ => s.get("turn_stiffness") * METRE,
        };
        for (own, faces) in out.iter_mut().zip(faces) {
            if !faces.is_empty() {
                own.push(EndHinge {
                    name: item.name.clone(),
                    faces,
                    lets,
                    stiffness,
                });
            }
        }
    }
    Ok(out)
}
