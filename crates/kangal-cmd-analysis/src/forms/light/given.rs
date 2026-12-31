// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the loads of a study of light say of its bodies and their faces: the
//! glass of each body, and what each face does with light.

use crate::analysis::{Item, Load, LoadForm, Settings, LIGHT_FINISH, LIGHT_GLASS};
use crate::analysis_state::face_of;
use crate::engines::{BodyOf, Job};
use crate::i18n::Lang;
use kangal_analysis::AnalysisError;
use kangal_optics::glass::{glass, Heat, Medium};
use kangal_optics::lamp::{Finish, Milk};
use kangal_optics::lens::medium;
use kangal_optics::surface::{Coating, Film};
use kangal_optics::OpticsError;

/// A face of one of the bodies: the number of the body, and the face.
pub(super) type Picked = (usize, usize);

/// The light kept in a body is asked for over this way, mm.
const KEPT_OVER: f64 = 10.0;
const PERCENT: f64 = 0.01;

pub(super) fn condition(what: impl Into<String>) -> AnalysisError {
    AnalysisError::Condition(what.into())
}

pub(super) fn refused(e: OpticsError) -> AnalysisError {
    match e {
        OpticsError::Stopped => AnalysisError::Stopped,
        other => condition(other.to_string()),
    }
}

/// A load of a study of light: its name, its settings and what it stands on.
pub(super) struct Placed {
    pub(super) name: String,
    pub(super) settings: Settings,
    pub(super) faces: Vec<Picked>,
    /// The bodies of its faces; empty: it names none.
    pub(super) bodies: Vec<usize>,
    /// The table typed for it.
    pub(super) rows: Vec<Vec<f64>>,
}

/// The loads of `form`, in their order.
pub(super) fn placed(job: &Job, bodies: &[BodyOf], form: &LoadForm) -> Vec<Placed> {
    let of = |l: &Item<Load>| {
        let Load::Form(own) = l.what else { return None };
        if own.of.id != form.id {
            return None;
        }
        let on = job.a.with_groups(&l.supports, &l.groups);
        let mut out = Placed {
            name: l.name.clone(),
            settings: own.settings,
            faces: Vec::new(),
            bodies: Vec::new(),
            rows: l.rows.clone(),
        };
        for s in on.iter().filter(|s| s.edge.is_none()) {
            for (b, body) in bodies.iter().enumerate() {
                if let Some(f) = face_of(body.solid, s) {
                    out.faces.push((b, f));
                    out.bodies.push(b);
                }
            }
        }
        out.faces.sort_unstable();
        out.faces.dedup();
        out.bodies.sort_unstable();
        out.bodies.dedup();
        Some(out)
    };
    job.study.loads.iter().filter_map(of).collect()
}

/// The medium one Clear Body load says.
fn said(s: &Settings, body: &BodyOf) -> Option<Medium> {
    match s.chosen("glass") {
        "material" => of_material(body),
        "numbers" => {
            let own = Medium::of_numbers(body.name, s.get("index"), s.get("abbe"));
            Some(Medium {
                heat: Heat::Even(1e-6 * s.get("heat")),
                loss: -(PERCENT * s.get("kept")).ln() / KEPT_OVER,
                ..own
            })
        }
        name => glass(name).map(Medium::from),
    }
}

/// By the name of its material, when that is one light goes through.
fn of_material(body: &BodyOf) -> Option<Medium> {
    let name = &body.material.as_ref()?.name;
    // Lens Row names a glass given by its numbers by them: `1.52/64`.
    let numbers = || medium(name).ok().filter(|_| name.contains('/'));
    glass(name).map(Medium::from).or_else(numbers)
}

/// What light goes through in each body: as the last load that names it says,
/// else by its material. `None`: nothing goes in.
pub(super) fn media(job: &Job, bodies: &[BodyOf]) -> Vec<Option<Medium>> {
    let said_of = placed(job, bodies, &LIGHT_GLASS);
    let of = |(b, body): (usize, &BodyOf)| {
        let mut own = said_of.iter().rev();
        let own = own.find(|p| p.bodies.is_empty() || p.bodies.contains(&b));
        own.map_or_else(|| of_material(body), |p| said(&p.settings, body))
    };
    bodies.iter().enumerate().map(of).collect()
}

/// What a Light Finish does.
pub(super) fn finish(p: &Placed) -> Result<Finish, AnalysisError> {
    let s = &p.settings;
    let part = |id| match (id, tint(p)?) {
        // Of a coloured face about the mean over the colours.
        ("reflects", Some(rows)) => Ok(rows.iter().map(|r| r[1]).sum::<f64>() / rows.len() as f64),
        _ => Ok::<f64, AnalysisError>(PERCENT * s.get(id)),
    };
    Ok(match s.chosen("does") {
        "mirror" => Finish::Opaque {
            reflects: part("reflects")?,
            mirror: 1.0,
            rough: s.get("rough"),
        },
        "matt" => Finish::matt(part("reflects")?),
        "mixed" => Finish::Opaque {
            reflects: part("reflects")?,
            mirror: part("shine")?,
            rough: s.get("rough"),
        },
        "clear" => Finish::Clear {
            coating: Coating::Bare,
            rough: s.get("rough"),
        },
        "coated" => {
            let (reflects, absorbs) = (part("coat")?, part("absorbs")?);
            if reflects + absorbs > 1.0 {
                let why = "reflects and swallows more than all of the light";
                return Err(condition(format!("{} {why}", p.name)));
            }
            Finish::Clear {
                coating: Coating::Given { reflects, absorbs },
                rough: s.get("rough"),
            }
        }
        "layers" => {
            let film = |ids: [&str; 3]| {
                let [index, loss, thick] = ids.map(|id| s.get(id));
                Film { index, loss, thick }
            };
            let layers = [
                film(["outer_index", "outer_loss", "outer_thick"]),
                film(["inner_index", "inner_loss", "inner_thick"]),
            ];
            Finish::Clear {
                coating: Coating::Pairs {
                    layers,
                    times: s.count("pairs") as u16,
                },
                rough: s.get("rough"),
            }
        }
        _ => Finish::BLACK,
    })
}

/// What a coloured face reflects: `(nm, part)`.
fn tint(p: &Placed) -> Result<Option<Vec<[f64; 2]>>, AnalysisError> {
    let s = &p.settings;
    let paints = matches!(s.chosen("does"), "mirror" | "matt" | "mixed");
    if !(paints && s.chosen("tint") == "rows") {
        return Ok(None);
    }
    let rows: Vec<[f64; 2]> = p.rows.iter().map(|r| [r[0], PERCENT * r[1]]).collect();
    if rows.is_empty() || rows.windows(2).any(|w| w[0][0] >= w[1][0]) {
        let why = "needs a table of its colour by rising wavelength";
        return Err(condition(format!("{} {why}", p.name)));
    }
    Ok(Some(rows))
}

/// The coloured faces with what they reflect at each wavelength: the last
/// Light Finish that names a face counts, coloured or not.
pub(super) fn tints(
    job: &Job,
    bodies: &[BodyOf],
) -> Result<Vec<(Picked, Option<Vec<[f64; 2]>>)>, AnalysisError> {
    let mut out: Vec<(Picked, Option<Vec<[f64; 2]>>)> = Vec::new();
    for p in placed(job, bodies, &LIGHT_FINISH).iter().rev() {
        let own = tint(p)?;
        for face in &p.faces {
            if !out.iter().any(|(f, _)| f == face) {
                out.push((*face, own.clone()));
            }
        }
    }
    Ok(out)
}

/// What throws light about in each body.
pub(super) fn milk(job: &Job, bodies: &[BodyOf]) -> Vec<Option<Milk>> {
    let said_of = placed(job, bodies, &LIGHT_GLASS);
    let of = |b: usize| {
        let mut own = said_of.iter().rev();
        let s = own
            .find(|p| p.bodies.is_empty() || p.bodies.contains(&b))?
            .settings;
        (s.chosen("milky") == "yes").then(|| Milk {
            free: s.get("free"),
            forward: s.get("forward"),
        })
    };
    (0..bodies.len()).map(of).collect()
}

/// The finish of the faces that have one; the last that names a face counts.
pub(super) fn finishes(
    job: &Job,
    bodies: &[BodyOf],
) -> Result<Vec<(Picked, Finish)>, AnalysisError> {
    let mut out = Vec::new();
    for p in placed(job, bodies, &LIGHT_FINISH).iter().rev() {
        let does = finish(p)?;
        for face in &p.faces {
            if !out.iter().any(|(f, _)| f == face) {
                out.push((*face, does));
            }
        }
    }
    Ok(out)
}

/// The name of a face as the window shows it.
pub(super) fn name_of(job: &Job, bodies: &[BodyOf], (b, f): Picked) -> String {
    let solid = bodies[b].solid;
    let face = solid.faces.get(f);
    face.map_or_else(
        || bodies[b].name.to_owned(),
        |face| job.source.label(Lang::En, solid.feature, face),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analysis::Filled;
    use kangal_optics::glass::glasses;

    fn load(form: &'static LoadForm, set: &[(&str, &str)], numbers: &[(&str, f64)]) -> Placed {
        let mut own = Filled::usual(form);
        for (id, name) in set {
            let choice = own.settings.asked().find(|(s, _)| s.id == *id).unwrap().0;
            let crate::analysis::Takes::Choice { ids, .. } = choice.takes else {
                panic!("{id} is no choice");
            };
            let n = ids.iter().position(|i| i == name).unwrap();
            own = own.with(id, n as f64).unwrap();
        }
        for (id, v) in numbers {
            own = own.with(id, *v).unwrap();
        }
        Placed {
            name: "Light Finish.1".into(),
            settings: own.settings,
            faces: Vec::new(),
            bodies: Vec::new(),
            rows: Vec::new(),
        }
    }

    #[test]
    fn every_glass_of_the_list_can_be_chosen() {
        let setting = LIGHT_GLASS.settings.iter().find(|s| s.id == "glass");
        let crate::analysis::Takes::Choice { ids, .. } = setting.unwrap().takes else {
            panic!("the glass is a choice");
        };
        let named: Vec<&str> = ids[2..].iter().map(|id| glass(id).unwrap().name).collect();
        let all: Vec<&str> = glasses().iter().map(|g| g.name).collect();
        assert_eq!(named, all);
    }

    #[test]
    fn a_finish_comes_in_parts_of_one() {
        let mixed = load(
            &LIGHT_FINISH,
            &[("does", "mixed")],
            &[("reflects", 80.0), ("shine", 25.0)],
        );
        let Ok(Finish::Opaque {
            reflects, mirror, ..
        }) = finish(&mixed)
        else {
            panic!("it lets nothing through");
        };
        assert!((reflects - 0.8).abs() < 1e-12 && (mirror - 0.25).abs() < 1e-12);
        let coated = |r, a| {
            load(
                &LIGHT_FINISH,
                &[("does", "coated")],
                &[("coat", r), ("absorbs", a)],
            )
        };
        let layers = load(
            &LIGHT_FINISH,
            &[("does", "layers")],
            &[("pairs", 3.0), ("inner_thick", 50.0)],
        );
        let Ok(Finish::Clear {
            coating: Coating::Pairs { layers, times },
            ..
        }) = finish(&layers)
        else {
            panic!("it is clear with layers");
        };
        assert_eq!((times, layers[0].index), (3, 1.38));
        assert_eq!((layers[1].index, layers[1].thick), (2.35, 50.0));
        assert!(finish(&coated(60.0, 40.0)).is_ok());
        assert!(finish(&coated(60.0, 41.0)).is_err());
        let mut red = load(&LIGHT_FINISH, &[("does", "matt"), ("tint", "rows")], &[]);
        assert!(finish(&red).is_err());
        red.rows = vec![vec![500.0, 10.0], vec![600.0, 70.0]];
        let Ok(Finish::Opaque { reflects, .. }) = finish(&red) else {
            panic!("it lets nothing through");
        };
        assert!((reflects - 0.4).abs() < 1e-12);
    }
}
