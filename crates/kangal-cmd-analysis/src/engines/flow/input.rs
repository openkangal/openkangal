// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the document says of a flow as a case of `kangal_analysis::flow`.

use super::air::{self, Brought};
use super::matter::{in_bodies, matter, thick_at_first};
use super::sizes::Sizes;
use super::{BodyOf, Fed, Job};
use crate::analysis::{
    Amount, BurnsBy, Critical, FlowBegins, FlowEnds, FlowFire, FlowFuel, FlowHeat, FlowModel,
    FlowOnset, FlowSection, FlowShine, FlowStir, Flowing, GasLaw, Load, Medium, StandsOn,
    StreamAround, StudyKind, SunBy, Support, Swirls, Toward, BEGUN, BLOWING, GRAIN_WALL,
    ICE_HEATER, SHINING_WALL, SPRAY_NOZZLE,
};
use crate::analysis_case::per_second;
use crate::analysis_sensors::ZERO_CELSIUS;
use crate::analysis_state::face_of;
use crate::analysis_symbols::axis_of;
use crate::command::{number_text, FIELD_DECIMALS};
use crate::engines::temperatures::chosen;
use glam::DVec3;
use kangal_analysis::flow::{
    AtWall, Begins, Bending, Blows, ByError, Cells, Closes, Corrections, Does, Eddies, End,
    EndMore, FastGas, Fire, FlatCells, FlowCase, FlowTime, Fluid, FluidPlace, Followed, Follows,
    Fuel, Gas, Ground, Heating, InZone, LayersTurn, Listener, Passes, Runs, Section, Shines, Slice,
    Steps, Stirred, Stream, StreamStir, SunOn, SunPlace, Tuning, Turbulence, Until, WallPiece,
    WallState, Warmth,
};
use kangal_analysis::structure::BodyFace;
use kangal_analysis::AnalysisError;
use kangal_burn::Cubic;

/// l/min to m³/s.
pub(super) const LITRES: f64 = 1.0 / 60_000.0;

/// Does `l` stand on a face of `body`?
pub(super) fn stands_on(job: &Job, l: &crate::analysis::Item<Load>, body: &BodyOf) -> bool {
    let on = job.a.with_groups(&l.supports, &l.groups);
    on.iter().any(|s| s.shown() == body.solid.feature)
}

pub(super) fn refused(why: impl Into<String>) -> AnalysisError {
    AnalysisError::Condition(why.into())
}

/// `bodies` are the walls, `zones` the bodies that only mark a part of the room.
pub(in crate::engines) fn case<'a>(
    job: &Job,
    bodies: &[BodyOf<'a>],
    zones: Vec<InZone<'a>>,
) -> Result<FlowCase<'a>, AnalysisError> {
    const NONE: AnalysisError = AnalysisError::BadInput("the flow");
    let own = job.study.kind.flowing().ok_or(NONE)?;
    let fluid = fluid_of(&own)?;
    let gas = match own.fast {
        true => Some(fast_gas(&own, &fluid)?),
        false => None,
    };
    let place = match job.study.kind {
        StudyKind::FlowThrough(p) if p.is_fluid => FluidPlace::Body,
        StudyKind::FlowThrough(_) => FluidPlace::Inside,
        StudyKind::FlowAround(a) => FluidPlace::Around(stream(&a)),
        _ => return Err(NONE),
    };
    if place == FluidPlace::Body && own.warms_solid() {
        let why = "the body is the fluid itself: there is no other the heat could run through";
        return Err(refused(why));
    }
    let on = |l: &crate::analysis::Item<Load>| {
        let all = job.a.with_groups(&l.supports, &l.groups);
        faces(bodies, &all)
    };
    let mut ends = Vec::new();
    let mut walls = Vec::new();
    let brought = Brought::of(job, &own, bodies);
    let mut enters = Vec::new();
    for l in &job.study.loads {
        if let Some((passes, temperature, share)) = passes(&l.what) {
            let faces = on(l);
            enters.push(faces.clone());
            ends.push(End {
                gases: brought.at(&faces, temperature)?,
                faces,
                passes,
                temperature,
                share,
                more: more_of(&l.what),
            });
            continue;
        }
        if l.what.is_zone() {
            continue;
        }
        let faces = on(l);
        let does = at_wall(&l.what, &faces, bodies).map_err(|why| {
            let name = &l.name;
            refused(format!("{name}: {why}"))
        })?;
        for mut does in does {
            if let Does::Blows(b) = &mut does {
                b.gases = brought.at(&faces, b.temperature)?;
                enters.push(faces.clone());
            }
            walls.push(AtWall {
                faces: faces.clone(),
                does,
            });
        }
    }
    brought.check(&enters)?;
    let sizes = Sizes::of(job, bodies);
    Ok(FlowCase {
        bodies: bodies.iter().map(|b| &b.solid.solid).collect(),
        fluid,
        matter: matter(&own)?,
        gas,
        fire: own.burns.map(|b| fire(&b, own.pressure)),
        place,
        ends,
        walls,
        turbulence: match own.swirls {
            Swirls::Told => Stirred::Told,
            Swirls::Laminar => Stirred::Never,
            Swirls::Turbulent => Stirred::Always,
            Swirls::Frictionless => Stirred::Frictionless,
        },
        warmth: warmth(job, &own, bodies)?,
        cells: Cells {
            size: (own.cell_size > 0.0).then_some(own.cell_size),
            finer: own.cells.finer(),
            at_walls: own.at_walls,
            on_faces: sizes.on_faces,
            within: sizes.within,
            flat: own.layers.units().map(FlatCells::Found).or(sizes.flat),
            in_gaps: own.across,
            bends: own.bending.map(|b| Bending {
                angle: b.angle,
                least: b.least,
            }),
            follows: (own.refine)
                .filter(|_| own.takes_refining())
                .map(|r| Follows {
                    rounds: r.rounds,
                    within: r.within,
                    numbers: r.numbers,
                    ..Follows::default()
                }),
            section: section(own.section),
            closes: (own.closing)
                .filter(|_| matches!(place, FluidPlace::Inside))
                .map(|c| Closes {
                    gap: c.gap,
                    inner: c.inner.into(),
                }),
            ..Cells::default()
        },
        rounds: own.rounds as usize,
        runs: Runs {
            begins: begins(job, &own),
            until: match own.ends {
                FlowEnds::Settled => Until::Settled,
                e => e.within().map_or(Until::Stands, Until::Known),
            },
            careful: own.short_steps,
            eddies: eddies(&own, &place),
        },
        zones,
        time: own.time.map(|t| FlowTime {
            runs: t.runs,
            steps: t.steps as usize,
            kept: t.kept as usize,
            from_rest: t.from_rest,
            by_error: t
                .pace
                .error()
                .filter(|_| !own.fast)
                .map(|tolerance| ByError {
                    tolerance,
                    crossed: t.crossed,
                }),
            means_from: t.means_from,
            tone: t.tone,
            place: t.place.map(DVec3::from),
            listener: (t.listener)
                .filter(|_| matches!(place, FluidPlace::Around(_)))
                .map(|l| Listener {
                    at: l.at.into(),
                    sound: l.sound,
                    slice: l.slice.map(|s| Slice {
                        width: s.width,
                        long: s.long,
                        alike: s.alike,
                    }),
                }),
        }),
        carried: own.carries,
        air: air::asked(&own),
        grains: own
            .grains
            .map(|g| super::grains::grains(job, &own, &g, bodies)),
        ice: (own.ice)
            .filter(|_| matches!(place, FluidPlace::Around(_)))
            .map(|i| super::ice::icing(job, &own, &i, bodies)),
    })
}

/// What it is computed on.
fn section(of: FlowSection) -> Option<Section> {
    let axis = |k: u8| usize::from(k.min(2));
    match of {
        FlowSection::Whole => None,
        FlowSection::Flat { axis: k, at } => Some(Section::Flat { axis: axis(k), at }),
        FlowSection::Round { axis: k, through } => Some(Section::Round {
            through: through.into(),
            axis: DVec3::AXES[axis(k)],
        }),
    }
}

/// Where the layers on bodies in a stream turn turbulent.
fn turn(own: FlowOnset) -> LayersTurn {
    let stir = |s: FlowStir| StreamStir {
        part: 0.01 * s.percent,
        ratio: s.ratio,
    };
    match own {
        FlowOnset::AtOnce => LayersTurn::AtOnce,
        FlowOnset::Behind(at) => LayersTurn::Behind(at),
        FlowOnset::Found(s) => LayersTurn::Found(stir(s)),
        FlowOnset::FoundInPlace(s) => LayersTurn::FoundInPlace(stir(s)),
    }
}

/// By which equations its turbulence is told.
fn eddies(own: &Flowing, place: &FluidPlace) -> Eddies {
    let used = own.eddies_used();
    Eddies {
        by: match used.model {
            FlowModel::Usual => Turbulence::Sst,
            FlowModel::Quick => Turbulence::Quick,
            FlowModel::Tunable(t) => Turbulence::Tunable(Tuning {
                leaves: t.leaves,
                wall_heat: t.wall_heat,
                mixes: t.mixes,
                jets: t.jets,
            }),
            FlowModel::Stresses => Turbulence::Stresses,
            FlowModel::Followed(f) => Turbulence::Followed(Followed {
                small: f.small,
                enters: (f.long > 0.0).then_some(1e-3 * f.long),
                seed: f.seed.into(),
            }),
        },
        corrections: Corrections {
            bends: used.bends,
            corners: used.corners,
            warm_layers: used.warm_layers,
            ..Corrections::default()
        },
        turn: match place {
            FluidPlace::Around(_) => turn(used.onset),
            _ => LayersTurn::AtOnce,
        },
        compared: used.compared,
    }
}

/// The flow of another study, or what this one says itself.
fn begins(job: &Job, own: &Flowing) -> Begins {
    let fed = job.fed.iter().find(|f| f.input.what == BEGUN);
    let known = fed.map(|f| &f.fields).or(job.last.as_ref());
    let room = known.and_then(|f| f.steps.last()?.room.clone());
    match (room, own.begins) {
        (Some(room), _) => Begins::Known(room),
        (None, FlowBegins::Coarse) => Begins::Coarse,
        (None, FlowBegins::Rest | FlowBegins::Last) => Begins::Rest,
    }
}

/// What of the loads does nothing, in words.
pub(super) fn remarks(job: &Job, case: &FlowCase) -> Vec<String> {
    let mut out = Vec::new();
    let own = job.study.kind.flowing();
    let loads = &job.study.loads;
    out.extend(super::sizes::unused(job));
    let goes_on = own.is_some_and(|f| f.begins == FlowBegins::Last);
    if goes_on && case.runs.begins == Begins::Rest {
        out.push(
            "Begun from rest: the last result of this study is not there any more. It is kept \
             while the document is open, or with its results file"
                .into(),
        );
    }
    let asked = own.and_then(|f| f.shining()?.sunlight());
    if asked.is_some() && case.warmth.sun().is_none() {
        out.push("The sun is below the horizon at that place and time: it brings nothing".into());
    }
    for form in [&GRAIN_WALL, &SPRAY_NOZZLE] {
        if case.grains.is_none() && loads.iter().any(|l| l.what.is_form(form.id)) {
            out.push(format!(
                "No grains are followed, so a {} does nothing: switch them on in the study",
                form.base
            ));
        }
    }
    if case.ice.is_none() && loads.iter().any(|l| l.what.is_form(ICE_HEATER.id)) {
        out.push(format!(
            "No ice is computed, so a {} does nothing: switch the cloud on in a Flow around a Part",
            ICE_HEATER.base
        ));
    }
    if let Some(own) = &own {
        out.extend(Brought::of(job, own, &[]).remarks().map(str::to_owned));
    }
    if (case.walls.iter()).any(|w| matches!(w.does, Does::Blows(_))) {
        out.push(
            "A wall that blows does so evenly: single holes and their jets are not seen. It is no \
             wall any more, so it has no friction and hands no heat to a thermal case"
                .into(),
        );
    }
    if case.warmth == Warmth::None {
        if loads.iter().any(|l| l.what.is_heat()) || job.temperatures().is_some() {
            out.push(
                "Heat is not computed, so what warms the walls does nothing: switch it on in the \
                 study"
                    .into(),
            );
        }
        return out;
    }
    let made = loads.iter().any(|l| matches!(l.what, Load::HeatSource(_)));
    if made && !own.is_some_and(|f| f.warms_solid()) {
        out.push(
            "Heat is not computed in the bodies, so a source of heat in them does nothing".into(),
        );
    }
    out
}

/// The values of the fluid where the flow is.
fn fluid_of(own: &Flowing) -> Result<Fluid, AnalysisError> {
    if let Medium::Own(f) = own.medium {
        return Ok(Fluid {
            density: f.density,
            viscosity: own.sheared().map_or(f.viscosity, |s| thick_at_first(&s)),
            conductivity: f.conductivity,
            heat_capacity: f.heat_capacity,
            expansion: f.expansion,
        });
    }
    const NONE: AnalysisError = AnalysisError::BadInput("the fluid");
    let name = own.medium.in_library().ok_or(NONE)?;
    let known = kangal_matdata::builtin::find(name).ok_or(NONE)?;
    let state = known
        .fluid_at(own.temperature + ZERO_CELSIUS, own.pressure)
        .map_err(|e| {
            refused(format!(
                "{name} at {} °C: {e}",
                number_text(own.temperature, FIELD_DECIMALS)
            ))
        })?;
    let given = |v: Option<f64>, what: &str| match v {
        Some(v) => Ok(v),
        // Without heat nothing asks for it.
        None if own.heat == FlowHeat::None => Ok(1.0),
        None => Err(refused(format!("the {what} of {name} is not known"))),
    };
    Ok(Fluid {
        density: state.density,
        viscosity: state.viscosity,
        conductivity: given(state.conductivity, "conductivity")?,
        heat_capacity: given(state.heat_capacity, "heat capacity")?,
        expansion: match own.heat {
            FlowHeat::Rising => given(state.expansion, "expansion")?,
            _ => state.expansion.unwrap_or(0.0),
        },
    })
}

/// The gas whose density at its temperature and pressure is that of `fluid`.
fn fast_gas(own: &Flowing, fluid: &Fluid) -> Result<FastGas, AnalysisError> {
    let gas = match own.medium {
        Medium::Air => Gas::AIR,
        _ => Gas {
            gas_constant: own.pressure / (fluid.density * (own.temperature + ZERO_CELSIUS)),
            heat_capacity: fluid.heat_capacity,
            warms: None,
            dense: None,
            viscosity: fluid.viscosity,
            prandtl: fluid.viscosity * fluid.heat_capacity / fluid.conductivity,
            warming: None,
        },
    };
    let gas = match own.gas.law {
        GasLaw::Thin => gas,
        GasLaw::Dense(c) => dense(gas, &c, own, fluid)?,
    };
    if gas.heat_capacity <= gas.gas_constant {
        return Err(refused(
            "its density, temperature and pressure make no gas of this heat capacity: look at the \
             pressure around and the density",
        ));
    }
    Ok(FastGas {
        gas,
        around: own.pressure,
        quiet: own.gas.quiet,
    })
}

/// The same gas by the law of a dense one, with its density where it was typed.
fn dense(gas: Gas, c: &Critical, own: &Flowing, fluid: &Fluid) -> Result<Gas, AnalysisError> {
    const NONE: AnalysisError = AnalysisError::BadInput("the critical point of the gas");
    let law = |r: f64| Cubic::new(r, c.temperature, c.pressure, c.acentric).ok_or(NONE);
    let gas_constant = match own.medium {
        Medium::Air => gas.gas_constant,
        // Whatever the constant, the law tells the same part of the density of a thin gas.
        _ => law(1.0)?.density(own.pressure, own.temperature + ZERO_CELSIUS) / fluid.density,
    };
    Ok(Gas {
        gas_constant,
        dense: Some(law(gas_constant)?),
        ..gas
    })
}

fn fire(b: &FlowFire, around: f64) -> Fire {
    Fire {
        fuel: match b.fuel {
            FlowFuel::Methane => Fuel::Methane,
            FlowFuel::Propane => Fuel::Propane,
            FlowFuel::Hydrogen => Fuel::Hydrogen,
            FlowFuel::Kerosene => Fuel::Kerosene,
        },
        idle: b.idle,
        oxygen: b.oxygen,
        around,
        steps: match b.by {
            BurnsBy::Mixing => None,
            BurnsBy::OneStep => Some(Steps::One),
            BurnsBy::TwoSteps => Some(Steps::Two),
        },
        shine: b.shine,
    }
}

fn stream(a: &StreamAround) -> Stream {
    let down = a.flow.down;
    let ground = |moves| {
        // Low x, high x, low y, ...
        let high = down.index() < Toward::NegX.index();
        Some(Ground {
            side: (2 * (down.index() % 3) + usize::from(high)) as u8,
            moves,
        })
    };
    // Low x, high x, low y, ...
    let side = |t: Toward| (2 * (t.index() % 3) + usize::from(t.index() < 3)) as u8;
    Stream {
        mirror: a.mirror.map(side),
        velocity: DVec3::from(a.way()) * a.speed,
        temperature: a.flow.temperature,
        ground: match a.stands_on {
            StandsOn::Nothing => None,
            StandsOn::Floor => ground(false),
            StandsOn::Road => ground(true),
        },
    }
}

/// The faces `supports` stand on.
pub(crate) fn faces(bodies: &[BodyOf], supports: &[Support]) -> Vec<BodyFace> {
    let of = |s: &Support| {
        let body = bodies.iter().position(|b| b.solid.feature == s.shown())?;
        let face = face_of(bodies[body].solid, s)?;
        Some(BodyFace { body, face })
    };
    let mut out: Vec<BodyFace> = Vec::new();
    for f in supports.iter().filter_map(of) {
        if !out.contains(&f) {
            out.push(f);
        }
    }
    out
}

/// How a load lets fluid pass, the temperature of what enters, °C, and the part of
/// it that is the carried substance or the stream of fuel.
pub(crate) fn passes(load: &Load) -> Option<(Passes, f64, f64)> {
    Some(match *load {
        Load::Inlet {
            amount,
            temperature,
            share,
            ..
        } => {
            let passes = match amount {
                Amount::Speed(v) => Passes::Speed(v),
                Amount::Volume(v) => Passes::Volume(v * LITRES),
                Amount::Mass(m) => Passes::Mass(m),
            };
            (passes, temperature, share)
        }
        Load::OpenEnd {
            pressure,
            temperature,
            share,
            ..
        } => (Passes::Open(pressure), temperature, share),
        _ => return None,
    })
}

/// What more there is to say of an end.
pub(crate) fn more_of(load: &Load) -> EndMore {
    match *load {
        Load::Inlet { stir, swirl, .. } => EndMore {
            stir,
            swirl: swirl.to_radians(),
            ..EndMore::default()
        },
        Load::OpenEnd { loss, even, .. } => EndMore {
            loss: if even { 0.0 } else { loss },
            even,
            ..EndMore::default()
        },
        _ => EndMore::default(),
    }
}

/// What a load does at the walls `faces`.
fn at_wall(load: &Load, faces: &[BodyFace], bodies: &[BodyOf]) -> Result<Vec<Does>, &'static str> {
    Ok(match *load {
        Load::FixedTemperature(t) => vec![Does::Temperature(t)],
        Load::HeatFlux(q) => vec![Does::Flux(q)],
        Load::HeatFlow(q) => vec![Does::Heat(q)],
        Load::Convection { film, around, .. } => vec![Does::Film(film, around)],
        Load::MovingWall {
            slides,
            turns,
            roughness,
            slips,
        } => {
            if slips {
                return Ok(vec![Does::Slips]);
            }
            let slides = DVec3::from(slides);
            let mut out = Vec::new();
            if turns != 0.0 {
                let mut axes = faces.iter().map(|f| axis_of(bodies[f.body].solid, f.face));
                let (through, along) = (axes.find_map(|a| a))
                    .ok_or("none of its faces is round, so there is no axis to turn about")?;
                if slides != DVec3::ZERO {
                    return Err("a wall either turns or slides");
                }
                out.push(Does::Turns(
                    through,
                    along.normalize_or_zero() * per_second(turns),
                ));
            } else if slides != DVec3::ZERO {
                out.push(Does::Slides(slides));
            }
            if turns == 0.0 && slides == DVec3::ZERO && roughness == 0.0 {
                out.push(Does::Still);
            }
            if roughness > 0.0 {
                out.push(Does::Rough(roughness));
            }
            out
        }
        Load::Form(f) if f.of.id == BLOWING.id => {
            let s = &f.settings;
            if s.chosen("through") == "holes" {
                return Err(
                    "single holes are computed in a Blade Passage only: let the wall blow evenly, or \
                     draw the holes and make them inlets",
                );
            }
            vec![Does::Blows(Blows {
                passes: match s.chosen("as") {
                    "speed" => Passes::Speed(s.get("speed")),
                    _ => Passes::Mass(s.get("mass")),
                },
                temperature: s.get("temperature") - ZERO_CELSIUS,
                share: s.get("share"),
                // Of its own load, put in after.
                gases: Default::default(),
            })]
        }
        Load::Form(f) if f.of.id == SHINING_WALL.id => {
            let s = &f.settings;
            vec![Does::Shines {
                gives: s.get("gives"),
                takes: (s.chosen("sun") == "own").then(|| s.get("takes")),
            }]
        }
        // Heat made in the bodies is not at their walls.
        _ => Vec::new(),
    })
}

/// Things fall along `down`.
fn shines(s: &FlowShine, down: Toward) -> Shines {
    let up = -DVec3::from(down.direction());
    let sun = s.sunlight().and_then(|sun| match sun.by {
        SunBy::Given { towards, strength } => Some(SunOn {
            towards: DVec3::from(towards),
            up,
            beam: strength * sun.through,
            sky: 0.0,
            ground: 0.0,
            taken: sun.takes,
        }),
        SunBy::Place(p) => {
            let place = SunPlace {
                latitude: p.latitude,
                longitude: p.longitude,
                day: p.day,
                hour: p.hour,
                zone: p.zone,
                height: 1e-3 * p.height,
            };
            let north = DVec3::from(p.north_way(down));
            let on = place.light(p.clouds, [north, up], sun.takes)?;
            Some(SunOn {
                beam: on.beam * sun.through,
                sky: on.sky * sun.through,
                ground: on.ground * sun.through,
                ..on
            })
        }
    });
    Shines {
        walls: s.walls,
        swallows: s.swallows,
        around: s.around,
        sun,
    }
}

fn warmth(job: &Job, own: &Flowing, bodies: &[BodyOf]) -> Result<Warmth, AnalysisError> {
    let pull = DVec3::from(own.down.direction()) * Load::GRAVITY;
    if own.heat == FlowHeat::None {
        return Ok(Warmth::None);
    }
    let heating = Heating {
        solid: match own.warms_solid() {
            true => Some(in_bodies(job, own, bodies)?),
            false => None,
        },
        walls: match job.temperatures() {
            Some(fed) => Some(walls_of(fed, bodies)?),
            None => None,
        },
        shines: own.shining().map(|s| shines(&s, own.down)),
    };
    Ok(match own.heat {
        FlowHeat::Rising => Warmth::Rising(heating, pull),
        _ => Warmth::Carried(heating),
    })
}

/// The skin of the other study with its temperatures at the moment chosen.
fn walls_of(fed: &Fed, bodies: &[BodyOf]) -> Result<WallState, AnalysisError> {
    let kelvin = chosen(fed)?;
    let skin = &fed.fields.skin;
    if skin.faces.len() != skin.triangles.len() {
        return Err(refused(
            "the temperatures of the other study do not say on which faces they are: compute it \
             again",
        ));
    }
    let own = &fed.solution.bodies;
    let body_at = |t: usize| {
        let Some(on) = own.iter().find(|b| (b.skin[0]..b.skin[1]).contains(&t)) else {
            return own.is_empty().then_some(0);
        };
        bodies.iter().position(|b| b.id == Some(on.body))
    };
    let mut out = WallState::default();
    for (t, corners) in skin.triangles.iter().enumerate() {
        let Some(body) = body_at(t) else { continue };
        let at = corners.map(|n| n as usize);
        let [a, b, c] = at.map(|n| skin.nodes[n]);
        out.pieces.push(WallPiece {
            body: body as u32,
            face: skin.faces[t],
            centre: ((a + b + c) / 3.0).into(),
            area: (0.5 * (b - a).cross(c - a)).into(),
        });
        let sum: f64 = at.iter().filter_map(|n| kelvin.get(*n)).sum();
        out.temperature.push(sum / 3.0);
    }
    Ok(out)
}
