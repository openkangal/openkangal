// SPDX-License-Identifier: AGPL-3.0-or-later
//! The way from the solids of a machine to its numbers.

use super::picture::{in_drawing, picture};
use super::{
    axis_of, Across, CopperOf, MachineBody, MachineCase, MachineResult, Magnetisation, WayOfMagnet,
};
use super::{Range, WholeRange};
use crate::slice::cut::OFF;
use crate::{AnalysisError, Stage, Watch};
use kangal_field::PlacedHeat;
use kangal_geom::brep::Solid;
use kangal_machine::drawing::{Asked, Body, Machine, Stuff};
use kangal_machine::ends::CoilEnds;
use kangal_machine::forces::Forces;
use kangal_machine::losses::Copper;
use kangal_machine::map::{Map, Running};
use kangal_machine::plane::polar;
use kangal_machine::running::{Axes, Bench};
use kangal_machine::switched::{trembling, Steady};
use kangal_machine::{Field, Law, MachineError, State};
use std::f64::consts::{SQRT_2, TAU};

/// Angles over one turn of cogging.
const FINE: usize = 12;
/// Speeds and torques of the whole range.
const SPEEDS: usize = 41;
const LEVELS: [f64; 6] = [0.1, 0.25, 0.4, 0.6, 0.8, 1.0];
/// Layers of places the heat is handed on in, for each mm³ alike.
const LAYERS: [f64; 2] = [3.0, 8.0];
/// Waves of the forces on the teeth: round the axis and over time.
const ORDERS: i32 = 12;
const WAVES: usize = 12;

pub(super) fn error(e: MachineError, names: &dyn Fn(usize) -> String) -> AnalysisError {
    match e {
        MachineError::Stopped => AnalysisError::Stopped,
        MachineError::Solve(why) => AnalysisError::Solve(why),
        MachineError::Overlap([a, b]) => AnalysisError::Condition(format!(
            "{} and {} lie in the same place in the section: take one out of the other",
            names(a),
            names(b)
        )),
        e => AnalysisError::Condition(e.to_string()),
    }
}

pub(super) fn body_of(
    b: &MachineBody,
    across: &Across,
    height: f64,
) -> Result<Body, AnalysisError> {
    let outlines = across.cut(b, height)?;
    let strength = match b.stuff {
        Stuff::Magnet { remanence, .. } => remanence,
        _ => 0.0,
    };
    let magnet = match b.magnet {
        None => None,
        Some(WayOfMagnet::Round { outwards }) => {
            let own = if outwards { strength } else { -strength };
            Some(Magnetisation::Round(own))
        }
        Some(WayOfMagnet::Along(v)) => {
            let [x, y] = across.into_plane(v);
            let size = x.hypot(y);
            if size < 0.02 * v.length() {
                return Err(AnalysisError::Condition(format!(
                    "{} is magnetised along the axis: such a machine is not computed in a \
                     section",
                    b.name
                )));
            }
            Some(Magnetisation::Even([x, y].map(|c| strength * c / size)))
        }
    };
    Ok(Body {
        name: b.name.clone(),
        stuff: b.stuff.clone(),
        outlines,
        turns: b.turns,
        magnet,
    })
}

/// From where to where the bodies `which` reach along the axis.
pub(super) fn heights(
    bodies: &[MachineBody],
    across: &Across,
    which: impl Fn(&MachineBody) -> bool,
) -> Option<[f64; 2]> {
    let own = bodies.iter().filter(|b| which(b));
    own.filter_map(|b| across.heights(b.solid))
        .reduce(|a, b| [a[0].min(b[0]), a[1].max(b[1])])
}

/// The shorter of the two sides carries the flux.
pub(super) fn iron_length(
    bodies: &[MachineBody],
    across: &Across,
    machine: &Machine,
) -> Option<f64> {
    let inner = machine.plan.inner.len();
    let side = |range: std::ops::Range<usize>| {
        let own = &machine.bodies[range];
        let has = |b: &MachineBody| {
            let at = bodies.iter().position(|c| std::ptr::eq(c, b));
            matches!(b.stuff, Stuff::Iron(_)) && at.is_some_and(|n| own.contains(&n))
        };
        heights(bodies, across, has).map(|h| h[1] - h[0])
    };
    let all = [side(0..inner), side(inner..machine.bodies.len())];
    all.into_iter().flatten().reduce(f64::min)
}

/// What the windings are made of.
pub(super) struct Wires {
    pub around_end: f64,
    /// Of a phase, ohm; `None`: the conductors have no resistivity.
    pub resistance: Option<f64>,
    /// Effective in the metal for a peak of 1 A of a phase, A/mm².
    pub density: f64,
    /// Of the ends of the coils, H of a phase.
    pub ends: Option<f64>,
}

impl Wires {
    pub fn of(
        bodies: &[MachineBody],
        of: &CopperOf,
        in_slot: f64,
        machine: &Machine,
        long: f64,
    ) -> Wires {
        let regions = || machine.plan.inner.iter().chain(&machine.plan.outer);
        let wound = || {
            let own = regions().zip(&machine.bodies);
            own.filter(|(r, _)| r.filling.turns.iter().any(|t| *t != 0.0))
        };
        let all: Option<Vec<f64>> = wound().map(|(_, b)| bodies[*b].resistivity).collect();
        let all = all.filter(|r| !r.is_empty());
        let resistivity = all.map(|r| r.iter().sum::<f64>() / r.len() as f64);
        let copper = Copper {
            resistivity: resistivity.unwrap_or(0.0),
            filled: of.filled,
            around_end: of.around_end,
            paths: of.paths,
        };
        // Of all phases together, for one ampere in each conductor.
        let carried = regions()
            .map(|r| {
                let all: f64 = r.filling.turns.iter().map(|t| t.abs()).sum();
                all / (r.outline.area().0 * of.filled)
            })
            .fold(0.0, |a: f64, b| a.max(b));
        let around_end = copper.end(machine);
        let (mut middle, mut area) = (0.0, 0.0);
        for (r, _) in wound() {
            let (own, [x, y]) = r.outline.area();
            middle += own * x.hypot(y);
            area += own;
        }
        let ends = machine.winding.as_ref().map(|winding| {
            CoilEnds {
                winding,
                radius: middle / area,
                slot_area: machine.slot_area,
                in_slot,
                paths: of.paths,
                around_end,
            }
            .inductance()
        });
        Wires {
            resistance: resistivity.map(|_| copper.resistance(machine, long)),
            density: carried / SQRT_2 / of.paths as f64,
            around_end,
            ends,
        }
    }
}

/// The flux density only a hundredth of the iron of one side passes.
pub(super) fn strongest(field: &Field, states: &[State], turning: bool) -> f64 {
    let areas = field.triangle_areas();
    let iron: Vec<usize> = (0..areas.len())
        .filter(|t| field.is_turning(*t) == turning)
        .filter(|t| {
            let r = field.region_of(*t).map(|r| &field.region(r).filling.law);
            matches!(r, Some(Law::Curve(_)))
        })
        .collect();
    let all: f64 = iron.iter().map(|t| areas[*t]).sum();
    let mut out = 0.0;
    for s in states {
        let flux = field.flux(s);
        let mut own: Vec<(f64, f64)> = iron
            .iter()
            .map(|t| (flux[*t][0].hypot(flux[*t][1]), areas[*t]))
            .collect();
        own.sort_by(|a, b| b.0.total_cmp(&a.0));
        let mut sum = 0.0;
        for (b, area) in own {
            sum += area;
            if sum > 0.01 * all {
                out = kangal_field::larger(out, b);
                break;
            }
        }
    }
    out
}

fn whole_range(map: Map, range: &Range) -> WholeRange {
    let speeds = || (0..SPEEDS).map(|i| range.fastest * i as f64 / (SPEEDS - 1) as f64);
    let limits: Vec<Running> = speeds()
        .filter_map(|n| map.most(&range.supply, n))
        .collect();
    let most = map.best(range.supply.current).torque;
    let levels = LEVELS
        .iter()
        .map(|part| {
            let own = speeds().skip(1);
            let own = own.filter_map(|n| map.least_heat(&range.supply, 0.999 * part * most, n));
            (part * most, own.collect())
        })
        .collect();
    WholeRange {
        corner: map.corner(&range.supply),
        supply: range.supply,
        limits,
        levels,
        map,
    }
}

pub fn compute_machine(
    case: &MachineCase,
    watch: &mut Watch,
) -> Result<MachineResult, AnalysisError> {
    let stopped = watch.stopped;
    let stage = |watch: &mut Watch, s: Stage| {
        ((watch.stage)(s) && !stopped())
            .then_some(())
            .ok_or(AnalysisError::Stopped)
    };
    stage(watch, Stage::Mesh)?;
    let refuse = |why: &str| AnalysisError::Condition(why.to_owned());
    let solids: Vec<&Solid> = case.bodies.iter().map(|b| b.solid).collect();
    let (point, along) = match case.axis {
        Some(axis) => axis,
        None => axis_of(&solids)
            .ok_or_else(|| refuse("no body has a round face: choose the axis of the machine"))?,
    };
    let across = Across::new(point, along)?;
    let is_magnet = |b: &MachineBody| matches!(b.stuff, Stuff::Magnet { .. });
    let magnets = heights(&case.bodies, &across, is_magnet).ok_or_else(|| {
        refuse("no body is a magnet: give the magnets a material with a remanence")
    })?;
    let height = 0.5 * (magnets[0] + magnets[1]) + case.off_middle;
    let bodies = case
        .bodies
        .iter()
        .map(|b| body_of(b, &across, height))
        .collect::<Result<Vec<_>, _>>()?;
    let far = bodies
        .iter()
        .flat_map(|b| &b.outlines)
        .map(|o| o.radii()[1])
        .fold(0.0, |a: f64, b| a.max(b));
    let asked = Asked {
        off: (OFF * far).max(5e-4),
        ..case.asked
    };
    // Iron counts as far as both sides have it.
    let machine = Machine::new(&bodies, &asked).map_err(|e| error(e, &|_| String::new()))?;
    let name = |region: usize| {
        let body = machine.bodies.get(region).map(|b| bodies[*b].name.clone());
        body.unwrap_or_default()
    };
    let long = case.long.unwrap_or_else(|| {
        let drawn = iron_length(&case.bodies, &across, &machine);
        drawn.unwrap_or(magnets[1] - magnets[0])
    });
    let field = Field::new(machine.plan.clone()).map_err(|e| error(e, &name))?;
    let bench = Bench {
        machine: &machine,
        field: &field,
        long,
        paths: case.copper.paths,
        slant: case.slant,
    };
    let failed = |e| error(e, &name);
    let quit: &(dyn Fn() -> bool + Sync) = &stopped;

    stage(watch, Stage::Solve)?;
    let idle = bench.idle(case.steps, FINE, quit).map_err(failed)?;
    let coercivity = case
        .bodies
        .iter()
        .filter(|b| is_magnet(b))
        .map(|b| b.coercivity);
    let coercivity: Option<Vec<f64>> = coercivity.collect();
    let coercivity = coercivity.and_then(|c| c.into_iter().reduce(f64::min));
    let current = Axes::ahead(case.current, case.advance);
    let sheets = case.sheets.as_ref();
    let loaded = bench
        .loaded(&idle, current, case.steps, coercivity, sheets, quit)
        .map_err(failed)?;

    let wires = Wires::of(
        &case.bodies,
        &case.copper,
        case.asked.in_slot,
        &machine,
        long,
    );
    let resistance = wires.resistance;
    let ends = wires.ends.unwrap_or(0.0);

    let hertz = machine.pairs as f64 * case.speed / 60.0;
    let iron = |k: [f64; 2]| long * (k[0] * hertz + k[1] * hertz * hertz);
    let in_copper = 1.5 * resistance.unwrap_or(0.0) * case.current * case.current;
    let heat = [
        in_copper,
        iron(loaded.iron.standing),
        iron(loaded.iron.turning),
    ];
    let w = TAU * hertz;
    let r = resistance.unwrap_or(0.0);
    // What the ends of the coils hold is not in the section.
    let linkage = Axes {
        d: loaded.linkage.d + ends * current.d,
        q: loaded.linkage.q + ends * current.q,
    };
    let voltage = Axes {
        d: r * current.d - w * linkage.q,
        q: r * current.q + w * linkage.d,
    };
    let running = Running {
        speed: case.speed,
        torque: loaded.torque,
        current,
        voltage: voltage.size(),
        copper: in_copper,
        iron: heat[1] + heat[2],
    };

    let range = match &case.range {
        None => None,
        Some(range) => {
            let mut on = |_, _| (watch.stage)(Stage::Solve) && !stopped();
            let map = Map::new(
                &bench,
                &idle,
                range.supply.current,
                r,
                range.steps,
                sheets,
                quit,
                &mut on,
            );
            let mut map = map.map_err(failed)?;
            map.ends = ends;
            Some(whole_range(map, range))
        }
    };

    let trembling = match &case.switches {
        None => None,
        Some(switches) => {
            let own = bench.inductance(&idle, &loaded, case.steps, quit);
            let [[a, b], [c, d]] = own.map_err(failed)?;
            let steady = Steady {
                pairs: machine.pairs as f64,
                hertz,
                voltage,
                current,
                linkage,
                inductance: [[a + ends, b], [c, d + ends]],
            };
            Some(trembling(&steady, switches).map_err(failed)?)
        }
    };

    stage(watch, Stage::Stress)?;
    let forces = Forces::of(&machine, &field, &loaded.slices(), long, ORDERS, WAVES);
    let gap = machine.plan.gap[1] - machine.plan.gap[0];
    if case.aside >= gap {
        return Err(refuse(
            "the rotor stands further off the middle than the gap is wide",
        ));
    }
    let pulled =
        (case.aside > 0.0 && machine.pairs > 1).then(|| forces.pull_aside(case.aside, gap, long));
    let every = loaded.states.len().div_ceil(case.pictures.max(1)).max(1);
    let shown: Vec<_> = loaded.states.iter().step_by(every).collect();
    let mut notes = machine.notes.clone();
    if machine.plan.is_coarse_along_gap() {
        notes.push(
            "the gap is very thin for its length: the triangles along it are longer than it is \
             thick"
                .into(),
        );
    }
    let placed = heat_by_place(
        &case.bodies,
        &machine,
        &field,
        &across,
        &loaded.iron.by_triangle,
        &Handed {
            long,
            height,
            hertz,
            copper: in_copper,
        },
    );
    Ok(MachineResult {
        long,
        gap,
        slots: machine.slots,
        sectors: machine.plan.sectors,
        winding: machine.winding.clone(),
        strongest: [
            strongest(&field, &loaded.states, false),
            strongest(&field, &loaded.states, true),
        ],
        picture: picture(&machine, &field, &shown, &across, height),
        idle,
        loaded,
        running,
        resistance,
        around_end: wires.around_end,
        density: wires.density * case.current,
        heat,
        coercivity,
        range,
        ends: wires.ends,
        forces,
        pulled,
        trembling,
        placed,
        triangles: field.triangles(),
        notes,
    })
}

pub(super) struct Handed {
    pub long: f64,
    pub height: f64,
    pub hertz: f64,
    /// W in all windings.
    pub copper: f64,
}

/// The heat in the drawn bodies: that of the iron as the field makes it, that of
/// the windings, their ends among it, evenly over the drawn conductors.
pub(super) fn heat_by_place(
    bodies: &[MachineBody],
    m: &Machine,
    field: &Field,
    across: &Across,
    iron: &[[f64; 2]],
    of: &Handed,
) -> PlacedHeat {
    let mut out = PlacedHeat::default();
    let all = in_drawing(m, field);
    let is_wire = |r: u32| field.region(r).filling.turns.iter().any(|t| *t != 0.0);
    let reach: Vec<Option<[f64; 2]>> = {
        let own = bodies.iter();
        own.map(|b| across.heights(b.solid)).collect()
    };
    let volume: f64 = all
        .iter()
        .filter(|a| is_wire(a.1))
        .filter_map(|(_, r, _, area)| {
            let [low, high] = reach[m.body(*r)]?;
            Some(area * (high - low))
        })
        .sum();
    let share = 1.0 / m.drawn as f64;
    for (t, r, p, area) in all {
        let body = m.body(r);
        let Some([low, high]) = reach[body] else {
            continue;
        };
        let (heat, low, high) = if is_wire(r) {
            let own = share * of.copper * area * (high - low) / volume;
            (own, low, high)
        } else {
            let own = iron.get(t).copied().unwrap_or_default();
            let density = own[0] * of.hertz + own[1] * of.hertz * of.hertz;
            // Over the iron that carries flux.
            let half = 0.5 * of.long.min(high - low);
            let middle = of.height.clamp(low + half, high - half);
            (density * area * of.long, middle - half, middle + half)
        };
        if !(heat > 0.0) {
            continue;
        }
        let layers = ((high - low) / (3.0 * area.sqrt()))
            .clamp(LAYERS[0], LAYERS[1])
            .round();
        for k in 0..layers as usize {
            let at = low + (high - low) * (k as f64 + 0.5) / layers;
            let r = p[0].hypot(p[1]);
            let q = polar(r, kangal_machine::plane::angle_of(p));
            out.add(body as u32, across.out(q, at).to_array(), heat / layers);
        }
    }
    out
}
