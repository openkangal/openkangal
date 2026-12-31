// SPDX-License-Identifier: AGPL-3.0-or-later
//! How the loads and the displacements of a blow come over the time
//! (docs/design/impact-cases.md, "Loads and supports over the time").

use crate::analysis::{Item, Study};
use kangal_analysis::structure::impact::Curve;
use kangal_analysis::structure::Load;
use kangal_analysis::AnalysisError;
use kangal_response::Interpolation;

fn course<T>(item: &Item<T>) -> Result<Curve, AnalysisError> {
    if item.over_time.is_empty() {
        return Ok(Curve::constant(1.0));
    }
    let made = Curve::new(item.over_time.clone(), Interpolation::Linear);
    made.map_err(|e| AnalysisError::Condition(format!("{}: {e}", item.name)))
}

/// `loads`, those of `study` in their order, each with its factor. Without a table
/// one acts from the start, all of it.
pub(super) fn of_loads(
    study: &Study,
    loads: Vec<Load>,
) -> Result<Vec<(Load, Curve)>, AnalysisError> {
    let courses = study.acting_loads().map(course);
    let courses = courses.collect::<Result<Vec<_>, _>>()?;
    if courses.len() == loads.len() {
        return Ok(loads.into_iter().zip(courses).collect());
    }
    // Some load of the study became none here: nobody knows whose table is whose.
    if study.loads.iter().any(|l| !l.over_time.is_empty()) {
        return Err(AnalysisError::Condition(
            "a load of this study does nothing in a blow: take it out, or the tables of the \
             others cannot be followed"
                .into(),
        ));
    }
    let constant = || Curve::constant(1.0);
    Ok(loads.into_iter().map(|l| (l, constant())).collect())
}

/// Of every restraint of `study` how its displacements come; none: at rest.
pub(super) fn of_restraints(study: &Study) -> Result<Vec<Option<Curve>>, AnalysisError> {
    let of = |r: &Item<crate::analysis::Restraint>| {
        let Some(first) = r.over_time.first() else {
            return Ok(None);
        };
        if first[1] != 0.0 {
            return Err(AnalysisError::Condition(format!(
                "{}: its faces are where they are drawn at the start, so its table has to begin \
                 with the factor 0",
                r.name
            )));
        }
        course(r).map(Some)
    };
    study.restraints.iter().map(of).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analysis::{Analysis, Restraint, SupportAxes};

    fn study(over_time: Vec<[f64; 2]>) -> Study {
        let mut out = Analysis::with_static_case().studies.remove(0);
        out.restraints.push(Item {
            id: 90,
            name: "Displacement.1".into(),
            supports: Vec::new(),
            groups: Vec::new(),
            what: Restraint::Directions {
                axes: SupportAxes::Part,
                values: [Some(2.0), None, None],
            },
            over_time,
            rows: Vec::new(),
            varies: Default::default(),
        });
        out
    }

    #[test]
    fn a_support_begins_where_it_is_drawn() {
        let of = |points| of_restraints(&study(points));
        assert_eq!(of(vec![]).unwrap(), [None]);
        let moved = of(vec![[0.0, 0.0], [0.01, 1.0]]).unwrap();
        assert_eq!(moved[0].as_ref().unwrap().at(0.005), 0.5);
        assert!(of(vec![[0.0, 0.5], [0.01, 1.0]]).is_err());
    }
}
