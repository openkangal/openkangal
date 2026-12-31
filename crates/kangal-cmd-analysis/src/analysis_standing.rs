// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a part as it stands says to the engine beside its restraints and the
//! loads on its faces: carried masses (docs/design/carried-masses.md), what
//! becomes of a part that nothing holds (docs/design/free-parts.md), loads on
//! edges and corners and a pressure along a direction
//! (docs/design/analysis-options.md, "Loads"), and closed rooms
//! (docs/design/closed-rooms.md).

use crate::analysis::{
    Filled, Item, Load, LoadForm, Study, Support, CARRIED_MASS, CLOSED_ROOM, FORCE_PAIR, FREE_PART,
    PRESSURE_ALONG,
};
use crate::analysis_axes::in_part;
use crate::analysis_case::MM;
use crate::point_holds;
use glam::DVec3;
use kangal_analysis::structure::{
    BodyFace, CarriedMass, ClosedRoom, EdgeLoad, Filling, Floating, Hole, MassPlace,
};
use kangal_analysis::{Action, AnalysisError, Narrow};

fn refused<T>(name: &str, why: &str) -> Result<T, AnalysisError> {
    Err(AnalysisError::Condition(format!("{name}: {why}")))
}

/// What becomes of what the restraints of `study` leave free.
pub(crate) fn floating(study: &Study) -> Floating {
    let said = study.loads.iter().find_map(|l| match l.what {
        Load::Form(f) if f.of.id == FREE_PART.id => Some(f.settings.chosen("by")),
        _ => None,
    });
    match said {
        None => Floating::Refused,
        Some("weak_springs") => Floating::WeakSprings,
        Some(_) => Floating::Inertia,
    }
}

/// The mass `item` stands for on `faces`; `None`: it is another load.
pub(crate) fn mass_of(item: &Item<Load>, faces: Vec<BodyFace>) -> Option<CarriedMass> {
    let Load::Form(f) = item.what else {
        return None;
    };
    if f.of.id != CARRIED_MASS.id {
        return None;
    }
    let s = &f.settings;
    let three = |ids: [&str; 3]| DVec3::from(ids.map(|id| s.get(id)));
    let place = match s.chosen("as") {
        "spread" => MassPlace::Spread,
        _ => MassPlace::Point {
            at: s.is_on("own_place").then(|| three(["x", "y", "z"])),
            inertia: three(["inertia_x", "inertia_y", "inertia_z"]),
        },
    };
    Some(CarriedMass {
        name: item.name.clone(),
        faces,
        mass: s.get("mass"),
        place,
    })
}

/// The pressure along a direction `form` stands for; `None`: it is another load.
pub(crate) fn pressure_along(form: &Filled<LoadForm>) -> Option<Action> {
    let s = &form.settings;
    (form.of.id == PRESSURE_ALONG.id).then(|| Action::Along {
        pressure: s.get("pressure"),
        along: DVec3::from(["x", "y", "z"].map(|id| s.get(id))),
        projected: s.is_on("projected"),
    })
}

/// The room `item` stands for, which `faces` go round; `None`: it is another
/// load.
pub(crate) fn closed_room(item: &Item<Load>, faces: &[BodyFace]) -> Option<ClosedRoom> {
    let Load::Form(f) = item.what else {
        return None;
    };
    if f.of.id != CLOSED_ROOM.id {
        return None;
    }
    let s = &f.settings;
    let ratio = match s.chosen("heat") {
        "slow" => 1.0,
        "own" => s.get("exponent"),
        // Of air and of other gases of two atoms.
        _ => 1.4,
    };
    let bulk = s.get("bulk");
    let filling = match s.chosen("fill") {
        "liquid" => Filling::Liquid { bulk },
        "both" => Filling::Both {
            ratio,
            bulk,
            liquid: s.get("liquid") / 100.0,
        },
        _ => Filling::Gas { ratio },
    };
    let leaks = matches!(filling, Filling::Gas { .. }) && s.get("hole") > 0.0;
    Some(ClosedRoom {
        name: item.name.clone(),
        faces: faces.to_vec(),
        filling,
        over: s.get("pressure"),
        outside: s.get("outside"),
        in_place: s.chosen("full") == "place",
        cut: s.is_on("cut"),
        hole: leaks.then(|| Hole {
            area: s.get("hole"),
            share: s.get("jet"),
            warmth: s.get("warmth"),
            gas: s.get("constant"),
        }),
    })
}

/// Does `load` act on edges and corners too?
fn acts_on_edges(load: &Load) -> bool {
    matches!(load, Load::DistributedForce(_) | Load::Remote { .. })
}

/// `item` as a load on the edges and corners `on`; `None` when it stands on
/// faces. `whole`: does it stand on faces too?
pub(crate) fn on_edges(
    item: &Item<Load>,
    on: Vec<(usize, Narrow)>,
    whole: bool,
) -> Result<Option<EdgeLoad>, AnalysisError> {
    if on.is_empty() || !acts_on_edges(&item.what) {
        return Ok(None);
    }
    if whole {
        return refused(
            &item.name,
            "it stands on faces and on edges, which share no force: make two loads",
        );
    }
    let (force, moment, at) = match item.what {
        Load::Remote {
            force,
            moment,
            at,
            axes,
            follows,
        } => {
            if follows {
                return refused(
                    &item.name,
                    "it turns along with what it is on, which an edge or a corner does not tell: \
                     take a face",
                );
            }
            let Some(own) = axes.directions() else {
                return refused(
                    &item.name,
                    "it takes the directions of its first face, but stands on an edge or a \
                     corner: take those of the part",
                );
            };
            let own = own.map(DVec3::from);
            let turned = |v| in_part(own, v).to_array();
            (turned(force), turned(moment), at)
        }
        Load::DistributedForce(force) => (force, [0.0; 3], None),
        _ => return Ok(None),
    };
    Ok(Some(EdgeLoad {
        on,
        force: force.into(),
        moment: DVec3::from(moment) * MM,
        at: at.map(DVec3::from),
    }))
}

/// Refuses a load on edges in a study that knows faces only.
pub(crate) fn refuse_edges(item: &Item<Load>, supports: &[Support]) -> Result<(), AnalysisError> {
    if acts_on_edges(&item.what) && supports.iter().any(|s| s.edge.is_some()) {
        return refused(
            &item.name,
            "it is on an edge or a corner, which this study does not know: take a face",
        );
    }
    Ok(())
}

/// Refuses a pressure that differs from place to place where it would be taken
/// for an even one.
pub(crate) fn refuse_varied(item: &Item<Load>) -> Result<(), AnalysisError> {
    match item.varies {
        Some(_) => refused(
            &item.name,
            "it differs from place to place, which this study does not know yet",
        ),
        None => Ok(()),
    }
}

/// Refuses what `study` carries, or that it is free, in a computation that
/// would leave it out.
pub(crate) fn refuse_standing(study: &Study) -> Result<(), AnalysisError> {
    let unknown = |l: &&Item<Load>| {
        l.what.is_of_standing() || l.what.is_form(FORCE_PAIR.id) || l.varies.is_some()
    };
    match study.loads.iter().find(unknown) {
        Some(l) => refused(&l.name, "this study does not know it yet: switch it off"),
        None => Ok(()),
    }
}

/// Does `study` need the engine of structures even for a single solid? The one
/// for one part knows no masses, no free part, no loads on edges and nothing held at a point.
pub(crate) fn needs_structure(study: &Study) -> bool {
    if point_holds::any(study) {
        return true;
    }
    study.loads.iter().any(|l| {
        l.what.is_of_standing()
            || l.what.is_form(FORCE_PAIR.id)
            || l.varies.is_some()
            || acts_on_edges(&l.what) && l.supports.iter().any(|s| s.edge.is_some())
    })
}

#[cfg(test)]
#[path = "analysis_standing_tests.rs"]
mod tests;
