// SPDX-License-Identifier: AGPL-3.0-or-later
//! What each body is for an electric field: by its material, and by the
//! values of its own the user gave it (Insulator Values).

use super::super::room::on_bodies;
use crate::analysis::{Load as Kept, Settings, ELECTRIC};
use crate::engines::{BodyOf, Job};
use kangal_analysis::electro::{ElectricBody, Insulator, MadeOf, Stands};
use kangal_analysis::{AnalysisError, MeshSpec};

/// ohm mm in a ohm m.
const METRE: f64 = 1e3;

/// Values that take the place of those of the material.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct Own {
    permittivity: Option<[f64; 3]>,
    /// Ω·mm.
    resistivity: Option<[f64; 3]>,
    loss: Option<f64>,
}

/// `id` along X, Y and Z; 0 along Y and Z is as along X.
fn along(name: &str, s: &Settings, id: &str) -> Result<Option<[f64; 3]>, AnalysisError> {
    let x = s.get(id);
    let other = |axis: &str| match s.is_on("differs") {
        true => s.get(&format!("{id}_{axis}")),
        false => 0.0,
    };
    let [y, z] = [other("y"), other("z")];
    if x == 0.0 {
        if y > 0.0 || z > 0.0 {
            let text = format!("{name}: a {id} along Y or Z needs the one along X too");
            return Err(AnalysisError::Condition(text));
        }
        return Ok(None);
    }
    let or_x = |v: f64| if v > 0.0 { v } else { x };
    Ok(Some([x, or_x(y), or_x(z)]))
}

pub(super) fn own(name: &str, s: &Settings) -> Result<Own, AnalysisError> {
    let refuse = |why: &str| Err(AnalysisError::Condition(format!("{name}: {why}")));
    let permittivity = along(name, s, "permittivity")?;
    if permittivity.is_some_and(|e| e.iter().any(|e| *e < 1.0)) {
        return refuse("no permittivity is below that of empty space, which is 1");
    }
    let resistivity = along(name, s, "resistivity")?.map(|r| r.map(|r| METRE * r));
    if resistivity.is_some_and(|r| r.iter().any(|r| *r <= 1.0)) {
        return refuse("what resists so little is a conductor, not an insulator");
    }
    let loss = s.get("loss");
    Ok(Own {
        permittivity,
        resistivity,
        loss: (loss > 0.0).then_some(loss),
    })
}

/// The values the loads of the study give body `b`.
pub(super) fn own_of(job: &Job, bodies: &[BodyOf], b: usize) -> Result<Option<Own>, AnalysisError> {
    let mut found: Option<(&str, Own)> = None;
    for l in &job.study.loads {
        let Kept::Form(f) = &l.what else { continue };
        if f.of.id != ELECTRIC.loads[2].id {
            continue;
        }
        let on = on_bodies(job, bodies, &job.a.with_groups(&l.supports, &l.groups));
        if !on.iter().any(|f| f.body == b) {
            continue;
        }
        if let Some((other, _)) = found {
            let text = format!(
                "{} has values from {other} and from {}",
                bodies[b].name, l.name
            );
            return Err(AnalysisError::Condition(text));
        }
        found = Some((&l.name, own(&l.name, &f.settings)?));
    }
    Ok(found.map(|(_, own)| own))
}

/// Body `b` with its mesh and what it is made of at `kelvin`, and what is
/// taken for granted of it.
pub(super) fn electric_body<'a>(
    b: &BodyOf<'a>,
    mesh: MeshSpec,
    kelvin: f64,
    own: Option<&Own>,
    stands: Stands,
) -> Result<(ElectricBody<'a>, Option<String>), AnalysisError> {
    let (made_of, note) = made_of(b, kelvin, own, stands)?;
    let body = ElectricBody {
        name: b.name.to_owned(),
        solid: &b.solid.solid,
        mesh,
        made_of,
    };
    Ok((body, note))
}

fn made_of(
    b: &BodyOf,
    kelvin: f64,
    own: Option<&Own>,
    stands: Stands,
) -> Result<(MadeOf, Option<String>), AnalysisError> {
    let none = || AnalysisError::Condition(format!("{} has no material", b.name));
    let data = b.material.as_ref().ok_or_else(none)?.full_data();
    if data.conducts_at(kelvin) {
        return match own {
            None => Ok((MadeOf::Conductor, None)),
            Some(_) => Err(AnalysisError::Condition(format!(
                "{} is a conductor by its material: it takes no values of an insulator",
                b.name
            ))),
        };
    }
    let own = own.copied().unwrap_or_default();
    let permittivity = match own.permittivity {
        Some(e) => e[0],
        None => data
            .permittivity_at(kelvin)
            .map_err(|e| AnalysisError::Condition(format!("{}: {e}", b.name)))?,
    };
    let loss = own.loss.or_else(|| data.loss_tangent_at(kelvin).ok());
    let unknown = matches!(stands, Stands::Alternating(_)) && loss.is_none();
    let note = unknown.then(|| {
        format!(
            "{} has no loss tangent: it is taken to lose nothing but by its leak",
            b.name
        )
    });
    let resistivity = || data.resistivity_at(kelvin).ok().map(|r| [r; 3]);
    let insulator = Insulator {
        permittivity,
        strength: data.dielectric_strength_at(kelvin).ok(),
        along: own.permittivity,
        resistivity: own.resistivity.or_else(resistivity),
        loss: loss.unwrap_or(0.0),
    };
    Ok((MadeOf::Insulator(insulator), note))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analysis::Filled;

    #[test]
    fn values_by_direction_fall_back_on_the_first_one() {
        let usual = Filled::usual(ELECTRIC.loads[2]);
        assert_eq!(own("V", &usual.settings).unwrap(), Own::default());
        let set = |f: Filled<_>, all: &[(&str, f64)]| {
            (all.iter()).fold(f, |f, (id, v)| f.with(id, *v).unwrap())
        };
        let same = set(usual, &[("permittivity", 4.0), ("permittivity_z", 3.0)]);
        // Not asked for while it is the same in all directions.
        assert_eq!(
            own("V", &same.settings).unwrap().permittivity,
            Some([4.0; 3])
        );
        let sheets = set(same, &[("differs", 1.0), ("resistivity", 1e10)]);
        let found = own("V", &sheets.settings).unwrap();
        assert_eq!(found.permittivity, Some([4.0, 4.0, 3.0]));
        assert_eq!(found.resistivity, Some([1e13; 3]));
        let none = set(sheets, &[("permittivity", 0.0)]);
        assert!(own("V", &none.settings).is_err());
        let thin = set(usual, &[("permittivity", 0.5)]);
        assert!(own("V", &thin.settings).is_err());
    }
}
