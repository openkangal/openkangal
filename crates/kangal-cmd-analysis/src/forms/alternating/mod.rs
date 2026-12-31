// SPDX-License-Identifier: AGPL-3.0-or-later
//! Alternating Field study (docs/design/electro.md): currents at a
//! frequency, those they drive in metal, and their heat. What it asks for
//! and gives is `kangal_model::analysis::ALTERNATING`.

mod outcome;
mod window;

pub(super) use window::WINDOW;

use super::magnetic::{body, circuit, turned, TESLA};
use super::room::{meshes, on_bodies, space_room};
use crate::analysis::{Item, Load as Kept, Settings, Study, ALTERNATING};
use crate::engines::field_finer::{asked, told};
use crate::engines::{BodyOf, Job, OnBodies, Outcome};
use kangal_analysis::electro::{
    compute_alternating, compute_alternating_finer, AlternatingCase, AlternatingExtra, CircuitCase,
    CoreLoss, MagneticCase, MagneticExtra, MagneticGives, MagneticSource, MetalCoat, SkinRule,
    Still, Way, Wire,
};
use kangal_analysis::structure::BodyFace;
use kangal_analysis::{AnalysisError, Watch};

struct AlternatingEngine;

/// What a load is to the engine.
#[derive(Clone, Debug, PartialEq)]
enum Is {
    /// With the degrees it runs ahead, the wire it is wound of and the steady
    /// current beside it.
    Source(MagneticGives, f64, Option<Wire>, f64),
    /// With the thickness of its sheets.
    Sheets(f64),
    /// With what its data sheet says.
    Core(CoreLoss),
    /// What it loses is not known.
    Still,
}

/// The point of the data sheet the loss of a core is typed for: 100 kHz and
/// a peak of 200 mT.
const SHEET: [f64; 2] = [1e5, 0.2];
/// W/mm³ in a W/cm³.
const PER_MM: f64 = 1e-3;

fn core(s: &Settings) -> CoreLoss {
    CoreLoss {
        density: PER_MM * s.get("core_loss"),
        frequency: SHEET[0],
        flux: TESLA * SHEET[1],
        powers: [s.get("of_frequency"), s.get("of_flux")],
    }
}

/// The frequencies of the curve, with even factors between them.
fn over(s: &Settings) -> Result<Vec<f64>, AnalysisError> {
    if s.chosen("shape") == "square" || !s.is_on("over") {
        return Ok(Vec::new());
    }
    let (from, to, points) = (s.get("from"), s.get("to"), s.count("points"));
    if !(to > from) {
        let text = "the curve over the frequency ends at or below where it begins";
        return Err(AnalysisError::Condition(text.into()));
    }
    let last = (points - 1) as f64;
    Ok((0..points)
        .map(|i| from * (to / from).powf(i as f64 / last))
        .collect())
}

/// Solved for the waves of a chopped current, about.
const WAVES: usize = 8;

/// Is it a coil that is wound the other way round?
fn is_turned(load: &Kept) -> bool {
    matches!(load, Kept::Form(f)
        if f.of.id == ALTERNATING.loads[0].id && f.settings.is_on("turned"))
}

fn is(load: &Kept) -> Option<Is> {
    let Kept::Form(f) = load else { return None };
    let s = &f.settings;
    let [coil, enters, leaves, still] = [0, 1, 2, 3].map(|i| ALTERNATING.loads[i].id);
    Some(match f.of.id {
        id if id == coil => {
            let wound = s.chosen("way") != "solid";
            let gives = MagneticGives::Coil {
                current: turned(s) * s.get("current"),
                turns: if wound { s.get("turns") } else { 1.0 },
                way: if wound { Way::Wound } else { Way::Solid },
                filled: if wound { s.get("filled") } else { 1.0 },
            };
            let wire = (wound && s.chosen("wire") == "round").then(|| Wire {
                diameter: s.get("diameter"),
                strands: s.count("strands") as u32,
            });
            Is::Source(gives, s.get("ahead"), wire, turned(s) * s.get("steady"))
        }
        id if id == enters => Is::Source(
            MagneticGives::In(s.get("current")),
            s.get("ahead"),
            None,
            0.0,
        ),
        id if id == leaves => Is::Source(MagneticGives::Out, 0.0, None, 0.0),
        id if id == still => match s.chosen("made_of") {
            "sheets" => Is::Sheets(s.get("thickness")),
            "core" => Is::Core(core(s)),
            _ => Is::Still,
        },
        _ => return None,
    })
}

/// H in a mH, and F in a pF.
const HENRY: f64 = 1e-3;
const FARAD: f64 = 1e-12;
/// S/mm in a MS/m.
const SIEMENS: f64 = 1e3;

/// What a load says of the faces it stands on, beside currents.
enum Says {
    Circuit(CircuitCase),
    Skin(SkinRule),
    Coat(MetalCoat),
}

/// Of a load of these kinds, `on` its faces.
fn says(l: &Item<Kept>, on: &dyn Fn(&Item<Kept>) -> Vec<BodyFace>) -> Option<Says> {
    let Kept::Form(f) = &l.what else { return None };
    let s = &f.settings;
    let [joined, by_skin, coat] = [4, 5, 6].map(|i| ALTERNATING.loads[i].id);
    let name = l.name.clone();
    Some(match f.of.id {
        id if id == joined => {
            let farad = FARAD * s.get("capacitance");
            Says::Circuit(CircuitCase {
                ahead: s.get("ahead"),
                inductance: HENRY * s.get("inductance"),
                capacitance: (farad > 0.0).then_some(farad),
                ..circuit(&name, on(l), s)
            })
        }
        id if id == by_skin => Says::Skin(SkinRule { name, on: on(l) }),
        id if id == coat => Says::Coat(MetalCoat {
            name,
            on: on(l),
            thickness: s.get("thickness"),
            resistivity: 1.0 / (SIEMENS * s.get("conductivity")),
        }),
        _ => return None,
    })
}

impl OnBodies for AlternatingEngine {
    fn is_warmed_by_body(&self) -> bool {
        true
    }

    fn stages(&self, study: &Study) -> usize {
        let Some(f) = study.kind.form() else { return 2 };
        match f.settings.chosen("shape") {
            // With usual edges the waves up to about the hundredth are
            // computed at 1, 3, 5, 9, 17, ...
            "square" => 2 + WAVES,
            _ => 2 + over(&f.settings).map_or(0, |all| all.len()),
        }
    }

    fn compute(&self, job: &Job, bodies: &[BodyOf], watch: &mut Watch) -> Outcome {
        let own = job.study.kind.form().filter(|f| f.of.id == ALTERNATING.id);
        let own = own.ok_or(AnalysisError::BadInput("the settings of the field"))?;
        let (kelvin, warm) = job.kelvin_of(bodies)?;
        let on =
            |l: &Item<Kept>| on_bodies(job, bodies, &job.a.with_groups(&l.supports, &l.groups));
        let (mut sources, mut ahead) = (Vec::new(), Vec::new());
        let (mut wires, mut still) = (Vec::new(), Vec::new());
        let mut steady = Vec::new();
        let (mut extra, mut own_extra) = (MagneticExtra::default(), AlternatingExtra::default());
        if own.settings.chosen("shape") == "square" {
            own_extra.square = Some(own.settings.get("edge"));
        }
        for l in &job.study.loads {
            match says(l, &on) {
                Some(Says::Circuit(c)) => extra.circuits.push(c),
                Some(Says::Skin(s)) => own_extra.by_skin.push(s),
                Some(Says::Coat(c)) => own_extra.coats.push(c),
                None => {}
            }
            let Some(what) = is(&l.what) else { continue };
            let (mut sheets, mut core) = (None, None);
            match what {
                Is::Source(gives, degrees, wire, beside) => {
                    if is_turned(&l.what) {
                        extra.turned.push(sources.len());
                    }
                    sources.push(MagneticSource {
                        name: l.name.clone(),
                        on: on(l),
                        gives,
                    });
                    ahead.push(degrees);
                    wires.push(wire);
                    steady.push(beside);
                    continue;
                }
                Is::Sheets(thickness) => sheets = Some(thickness),
                Is::Core(loss) => core = Some(loss),
                Is::Still => {}
            }
            still.push(Still {
                name: l.name.clone(),
                on: on(l),
                sheets,
                core,
            });
        }
        let case = AlternatingCase {
            field: MagneticCase {
                sources,
                bodies: (bodies.iter().zip(meshes(job, bodies)).zip(kelvin))
                    .map(|((b, mesh), kelvin)| body(b, mesh, kelvin))
                    .collect::<Result<_, AnalysisError>>()?,
                room: space_room(&own.settings),
                around: own.settings.get("permeability"),
                second_order: job.parabolic(),
                extra,
            },
            frequency: own.settings.get("frequency"),
            ahead,
            wires,
            steady,
            still,
            over: over(&own.settings)?,
            extra: own_extra,
        };
        let mut found = match asked(job) {
            Some(refine) => compute_alternating_finer(&case, refine, watch)?,
            None => compute_alternating(&case, watch)?,
        };
        found.notes.extend(told(job, found.finer.take()));
        found.notes.extend(warm);
        let ids: Vec<_> = bodies.iter().filter_map(|b| b.id).collect();
        Ok(outcome::computed(found, &ids, job.parabolic()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analysis::Filled;

    #[test]
    fn loads_reach_the_engine() {
        let coil = Filled::usual(ALTERNATING.loads[0]);
        let coil = coil.with("ahead", 120.0).unwrap();
        let Some(Is::Source(MagneticGives::Coil { turns, way, .. }, ahead, wire, steady)) =
            is(&Kept::Form(coil))
        else {
            panic!("no coil");
        };
        assert_eq!((turns, way, ahead), (100.0, Way::Wound, 120.0));
        assert_eq!((wire, steady), (None, 0.0));
        let on_top = coil.with("steady", 5.0).unwrap();
        assert!(matches!(is(&Kept::Form(on_top)), Some(Is::Source(.., s)) if s == 5.0));
        let told = [("wire", 1.0), ("diameter", 0.1), ("strands", 60.0)];
        let told = told.iter().fold(coil, |f, (id, v)| f.with(id, *v).unwrap());
        let Some(Is::Source(.., Some(wire), _)) = is(&Kept::Form(told)) else {
            panic!("no wire");
        };
        assert_eq!((wire.diameter, wire.strands), (0.1, 60));
        let ring = coil.with("way", 1.0).unwrap();
        let Some(Is::Source(MagneticGives::Coil { turns, filled, .. }, ..)) = is(&Kept::Form(ring))
        else {
            panic!("no ring");
        };
        assert_eq!((turns, filled), (1.0, 1.0));
        let still = Filled::usual(ALTERNATING.loads[3]);
        assert_eq!(is(&Kept::Form(still)), Some(Is::Sheets(0.35)));
        let none = still.with("made_of", 1.0).unwrap();
        assert_eq!(is(&Kept::Form(none)), Some(Is::Still));
        let ferrite = still.with("made_of", 2.0).unwrap();
        let Some(Is::Core(loss)) = is(&Kept::Form(ferrite)) else {
            panic!("no core");
        };
        // 400 mW/cm³ at 100 kHz and 200 mT.
        assert!((loss.at(1e5, 2e-7) - 4e-4).abs() < 1e-15);
        assert_eq!(is(&Kept::Pressure(1.0)), None);
        let back = Kept::Form(coil.with("turned", 1.0).unwrap());
        assert!(is_turned(&back) && !is_turned(&Kept::Form(still)));
        let Some(Is::Source(MagneticGives::Coil { current, .. }, ..)) = is(&back) else {
            panic!("no coil");
        };
        assert_eq!(current, -1.0);
        let ids = [4, 5, 6].map(|i| ALTERNATING.loads[i].id);
        assert_eq!(ids, ["circuit", "skin_rule", "metal_coat"]);
    }

    #[test]
    fn a_curve_goes_from_end_to_end_in_even_factors() {
        let usual = Filled::usual(&ALTERNATING);
        assert_eq!(over(&usual.settings).unwrap(), Vec::<f64>::new());
        let set = [
            ("over", 1.0),
            ("from", 10.0),
            ("to", 1000.0),
            ("points", 3.0),
        ];
        let asked = set.iter().fold(usual, |f, (id, v)| f.with(id, *v).unwrap());
        let all = over(&asked.settings).unwrap();
        assert_eq!(all.len(), 3);
        assert!((all[1] - 100.0).abs() < 1e-9 && (all[2] - 1000.0).abs() < 1e-9);
        let back = asked.with("to", 10.0).unwrap();
        assert!(over(&back.settings).is_err());
    }
}
