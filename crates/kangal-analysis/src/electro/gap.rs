// SPDX-License-Identifier: AGPL-3.0-or-later
//! When the gas around the bodies starts to conduct (docs/design/electro.md,
//! "When a gas gap starts"): lines of the field are followed from the places
//! where it is strong, and on each the electrons have to grow far enough.

use super::result::when_longest;
use super::skins::Means;
use super::space::Space;
use super::{ElectricCase, Gives, MadeOf};
use glam::DVec3;
use kangal_electro::electric::{ElectricState, FieldLines};
use kangal_electro::gas::{along, Filling};
use std::borrow::Cow;
use std::collections::{HashMap, HashSet};

/// Lines begin where the field is above this part of the highest one, at
/// this many places at most.
const STRONG: f64 = 0.5;
const PLACES: usize = 200;
/// Faces that meet in a larger angle than this, as its cosine (30°), make an
/// edge at which the field has no limit.
const SMOOTH: f64 = 0.866;
/// Above this permittivity it is no gas.
const GAS: f64 = 1.01;

/// The first line that starts.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct GapStart {
    /// So many times the voltages of the case.
    pub times: f64,
    /// V then between the two electrodes farthest apart in voltage, effective
    /// when it alternates; `None` when charges are given.
    pub voltage: Option<f64>,
    /// Where the line begins, and on which body.
    pub place: DVec3,
    pub body: String,
    /// V/mm there when it starts.
    pub field: f64,
    /// mm: how far the electrons grow in number.
    pub reach: f64,
    /// The growth, as a power of e.
    pub growth: f64,
    /// The elements the reach goes through.
    pub elements: usize,
    /// The mm of the whole line, from one side of the gap to the other.
    pub gap: f64,
    /// Does the line begin at an insulator, on whose face charge gathers?
    pub on_insulator: bool,
    /// The field at the sharp edges, which are left out, over the highest one
    /// elsewhere; `None` when there are none or it is weaker there.
    pub sharp: Option<f64>,
}

/// V between the two sources that are farthest apart.
fn between(case: &ElectricCase) -> Option<f64> {
    let volts = |s: &super::ElectricSource| match s.gives {
        Gives::Voltage(v) => {
            let (sin, cos) = s.ahead.to_radians().sin_cos();
            Some([v * cos, v * sin])
        }
        _ => None,
    };
    let all: Vec<[f64; 2]> = case.sources.iter().map(volts).collect::<Option<_>>()?;
    // A single one stands against what is far away.
    let all = match all[..] {
        [one] => vec![one, [0.0; 2]],
        _ => all,
    };
    let pairs = all.iter().enumerate().flat_map(|(i, a)| {
        let others = all[..i].iter();
        others.map(move |b| (a[0] - b[0]).hypot(a[1] - b[1]))
    });
    pairs.reduce(f64::max)
}

/// The nodes at edges where faces of a body meet in an angle, and all others
/// on the skins; the faces at the outside of the room do not count.
fn edges(space: &Space) -> HashMap<u32, (usize, bool)> {
    let sorted = |mut n: [u32; 3]| {
        n.sort_unstable();
        n
    };
    let outer: HashSet<[u32; 3]> = space.mesh.outer.iter().map(|f| sorted(f.nodes)).collect();
    let place = |v: u32| DVec3::from(space.mesh.nodes[v as usize]);
    let mut out: HashMap<u32, (usize, bool)> = HashMap::new();
    for (body, skin) in space.skins.iter().enumerate() {
        let mut seen: HashMap<u32, Vec<(usize, DVec3)>> = HashMap::new();
        for t in skin.iter().filter(|t| !outer.contains(&sorted(t.nodes))) {
            let [a, b, c] = t.nodes.map(place);
            let normal = (b - a).cross(c - a).normalize_or_zero();
            for v in t.nodes {
                seen.entry(v).or_default().push((t.face, normal));
            }
        }
        for (v, all) in seen {
            let bent = |(i, (face, n)): (usize, &(usize, DVec3))| {
                let mut before = all[..i].iter();
                before.any(|(other, m)| other != face && n.dot(*m) < SMOOTH)
            };
            let sharp = all.iter().enumerate().any(bent);
            let own = out.entry(v).or_insert((body, false));
            own.1 |= sharp;
        }
    }
    out
}

/// When `gas` starts in the field of `state`; `ahead`: the part of a voltage
/// that alternates a quarter of a turn before it.
pub(super) fn start(
    case: &ElectricCase,
    space: &Space,
    gas: &Filling,
    state: &ElectricState,
    ahead: Option<&ElectricState>,
) -> Result<GapStart, String> {
    if !gas.is_usable() {
        return Err("the values of the gas have to be above 0".into());
    }
    if case.around.permittivity > GAS {
        return Err(format!(
            "what is around the bodies has a permittivity of {}: that is no gas",
            case.around.permittivity
        ));
    }
    let mesh = &space.mesh;
    let in_room = || (0..mesh.tets.len()).filter(|t| mesh.region[*t] == 0);
    // The moment at which the field is strongest where it is strongest.
    let corners: Cow<[[[f64; 3]; 4]]> = match ahead {
        None => Cow::Borrowed(&state.corner_field[..]),
        Some(b) => {
            let of = |t: usize| (DVec3::from(state.field[t]), DVec3::from(b.field[t]));
            let turned = in_room().map(|t| {
                let (a, b) = of(t);
                let angle = when_longest(a, b);
                let (sin, cos) = angle.sin_cos();
                ((a * cos - b * sin).length(), angle)
            });
            let most = turned.max_by(|a, b| a.0.total_cmp(&b.0));
            let (sin, cos) = most.map_or(0.0, |m| m.1).sin_cos();
            let both = state.corner_field.iter().zip(&b.corner_field);
            let now = both.map(|(a, b)| {
                std::array::from_fn(|k| std::array::from_fn(|i| cos * a[k][i] - sin * b[k][i]))
            });
            Cow::Owned(now.collect())
        }
    };
    let means = Means::of(space, 0, |t, k| corners[t][k]);
    let mut smooth = Vec::new();
    let mut at_edges = 0.0f64;
    for (v, (body, sharp)) in edges(space) {
        let Some(field) = means.at(v as usize).map(|e| e.length()) else {
            continue;
        };
        match sharp {
            true => at_edges = at_edges.max(field),
            false => smooth.push((field, v, body)),
        }
    }
    smooth.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.cmp(&b.1)));
    let highest = smooth.first().map_or(0.0, |s| s.0);
    if !(highest > 0.0) {
        return Err(match at_edges > 0.0 {
            true => "the gas meets the bodies at sharp edges only, where the field has no limit: \
                     give them a radius, 0.1 mm if none is known"
                .into(),
            false => "there is no field in the gas".into(),
        });
    }
    // Strong places, the strongest first, none within an element of another.
    let strong = smooth.iter().take_while(|s| s.0 > STRONG * highest);
    let strong: Vec<(u32, usize)> = strong.map(|s| (s.1, s.2)).collect();
    let mut around: HashMap<u32, Vec<u32>> = strong.iter().map(|s| (s.0, Vec::new())).collect();
    for t in in_room() {
        for v in mesh.tets[t] {
            if let Some(own) = around.get_mut(&v) {
                own.push(t as u32);
            }
        }
    }
    let mut taken: Vec<DVec3> = Vec::new();
    let lines = FieldLines::of(mesh, &corners, 0);
    let mut first: Option<GapStart> = None;
    for (v, body) in strong {
        let place = DVec3::from(mesh.nodes[v as usize]);
        let own = &around[&v];
        let Some(size) = own.iter().map(|t| mesh.size(*t as usize)).reduce(f64::min) else {
            continue;
        };
        if taken.iter().any(|p| p.distance(place) < size) {
            continue;
        }
        if taken.len() == PLACES {
            break;
        }
        taken.push(place);
        let Some(line) = lines.from(v, own) else {
            continue;
        };
        let Some(s) = along(&line.samples, gas) else {
            continue;
        };
        if first.as_ref().is_none_or(|f| s.times < f.times) {
            first = Some(GapStart {
                times: s.times,
                voltage: None,
                place,
                body: case.bodies[body].name.clone(),
                field: s.times * line.samples[0][1],
                reach: s.reach,
                growth: s.growth,
                elements: line.enters.iter().filter(|at| **at < s.reach).count(),
                gap: line.samples.last().map_or(0.0, |s| s[0]),
                on_insulator: case.bodies[body].made_of != MadeOf::Conductor,
                sharp: None,
            });
        }
    }
    let mut out = first.ok_or(
        "no line of the field gives an answer: the gap is so small that the law of the gas does \
         not hold in it",
    )?;
    out.voltage = between(case).map(|v| v * out.times);
    out.sharp = (at_edges > highest).then(|| at_edges / highest);
    Ok(out)
}
