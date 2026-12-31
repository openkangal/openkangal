// SPDX-License-Identifier: AGPL-3.0-or-later
//! What each body of the study is taken as, and what it needs for that: walls,
//! the section of a bar, or a mesh of the solid.

use super::chosen::refuse_chosen;
use super::outcome::METRE;
use super::walls::{sizes, walls, BodyWalls};
use crate::analysis::{FormCell, Settings, Study};
use crate::analysis_source::Source;
use crate::build::Shape;
use crate::engines::{elastic, BodyOf, Job};
use crate::forms::list::Entry;
use kangal_analysis::thin::bars::{bar_of, BarPart, BarShape};
use kangal_analysis::thin::mixed::{BarMost, MixedPart, SolidPart};
use kangal_analysis::thin::{ThinCase, ThinPart};
use kangal_analysis::{AnalysisError, Load, Meshed, Restraint, Watch};

/// The bodies there are, for the list in the dialog.
pub(super) fn entries(source: &Source) -> Vec<Entry> {
    let own = source.solids().map(|s| Entry {
        id: s.feature.0.to_string(),
        name: source.name(s.feature),
        asks: vec!["taken", "joint"],
    });
    own.collect()
}

/// A body made ready for the equations.
pub(in crate::forms) enum Taken {
    Wall {
        walls: BodyWalls,
        joint: Option<f64>,
    },
    Bar(BarShape),
    Solid(Box<Meshed>),
}

/// What the study says of a body.
pub(in crate::forms) fn asked_of(job: &Job, body: &BodyOf) -> Settings {
    Taken::asked(job.study, body.solid)
}

impl Taken {
    /// What `study` says of the body `solid`.
    pub(in crate::forms) fn asked(study: &Study, solid: &Shape) -> Settings {
        let id = solid.feature.0.to_string();
        let list = study.kind.form().and_then(|f| f.of.list.as_ref());
        list.map_or_else(
            || Settings::usual(&[]),
            |l| l.settings_of(&study.entries, &id),
        )
    }

    pub(super) fn of(
        job: &Job,
        body: &BodyOf,
        asked: &Settings,
        watch: &mut Watch,
    ) -> Result<Taken, AnalysisError> {
        let own = asked_of(job, body);
        let taken = own.chosen("taken");
        if taken != "wall" {
            refuse_chosen(job, body, "that is not computed as walls")?;
        }
        Ok(match taken {
            "bar" => Taken::Bar(bar_of(&body.solid.solid, watch.stopped)?),
            "solid" => Taken::solid(job, body, watch)?,
            _ => Taken::Wall {
                walls: walls(job, body, asked, watch)?,
                joint: Some(own.get("joint")).filter(|w| *w > 0.0),
            },
        })
    }

    /// With the mesh the study has for it.
    pub(in crate::forms) fn solid(
        job: &Job,
        body: &BodyOf,
        watch: &mut Watch,
    ) -> Result<Taken, AnalysisError> {
        let mesh = kangal_analysis::mesh(&body.solid.solid, &sizes(job, body), watch)?;
        Ok(Taken::Solid(Box::new(mesh)))
    }

    pub(in crate::forms) fn walls(&self) -> Option<&BodyWalls> {
        match self {
            Taken::Wall { walls, .. } => Some(walls),
            _ => None,
        }
    }

    /// The area of faces, to share a force over several bodies.
    pub(in crate::forms) fn area_of(
        &self,
        body: &BodyOf,
        faces: &[usize],
    ) -> Result<f64, AnalysisError> {
        match self {
            Taken::Wall { walls, .. } => walls.mesh.area_of(&body.solid.solid, faces),
            Taken::Bar(shape) => Ok(shape.area_of(faces)),
            Taken::Solid(mesh) => kangal_analysis::thin::mixed::area_of(mesh, faces),
        }
    }

    pub(in crate::forms) fn part<'a>(
        &'a self,
        body: &'a BodyOf<'a>,
        restraints: Vec<Restraint>,
        loads: Vec<Load>,
    ) -> Result<MixedPart<'a>, AnalysisError> {
        let solid = &body.solid.solid;
        let material = || {
            let own = body.material.as_deref();
            own.ok_or(AnalysisError::BadInput("the material"))
        };
        Ok(match self {
            Taken::Wall { walls, joint } => MixedPart::Wall {
                part: ThinPart {
                    name: body.name,
                    mesh: &walls.mesh,
                    case: ThinCase {
                        solid,
                        wall: walls.wall.clone(),
                        restraints,
                        loads,
                    },
                    density: walls.density,
                },
                joint: *joint,
            },
            Taken::Bar(shape) => MixedPart::Bar(BarPart {
                name: body.name,
                solid,
                shape,
                material: elastic(material()?),
                density: material()?.density,
                restraints,
                loads,
                hinges: Vec::new(),
                waves: Vec::new(),
            }),
            Taken::Solid(mesh) => MixedPart::Solid(SolidPart {
                name: body.name,
                solid,
                mesh: &**mesh,
                material: elastic(material()?),
                density: material()?.density,
                restraints,
                loads,
            }),
        })
    }

    /// The word for it and its elements, for the table.
    fn row(&self, body: &BodyOf) -> Vec<FormCell> {
        let (word, elements) = match self {
            Taken::Wall { walls, .. } => ("walls", Some(walls.mesh.cells().len())),
            Taken::Bar(_) => ("bar", None),
            Taken::Solid(mesh) => ("solid", Some(mesh.elements())),
        };
        vec![
            FormCell::from(body.name.to_owned()),
            word.to_owned().into(),
            elements.map_or_else(|| "-".to_owned().into(), |n| (n as f64).into()),
        ]
    }
}

pub(in crate::forms) fn table(bodies: &[BodyOf], all: &[Taken]) -> Vec<Vec<FormCell>> {
    let both = all.iter().zip(bodies);
    both.map(|(t, b)| t.row(b)).collect()
}

/// The bars with their sections and what they carry.
pub(super) fn bar_table(
    bodies: &[BodyOf],
    all: &[Taken],
    bars: &[(usize, BarMost)],
) -> Vec<Vec<FormCell>> {
    let row = |(n, most): &(usize, BarMost)| {
        let Taken::Bar(shape) = &all[*n] else {
            return None;
        };
        let mut row = vec![FormCell::from(bodies[*n].name.to_owned())];
        let numbers = [
            shape.length(),
            shape.section.area,
            most.x,
            most.tension,
            most.moment / METRE,
            most.torque / METRE,
            most.von_mises,
        ];
        row.extend(numbers.map(FormCell::from));
        Some(row)
    };
    bars.iter().filter_map(row).collect()
}
