// SPDX-License-Identifier: AGPL-3.0-or-later
//! Antenna study in the window.

use super::outcome::{computed, driven_by, input, lost, ports, step};
use super::{asked, case, icons, nearby, ports_asked, Around, FILES};
use crate::analysis::{FormCell, FormValues, Line, Settings, Weight, ANTENNA};
use crate::engines::field_finer;
use crate::engines::{BodyOf, Engine, Job, OnBodies, Outcome};
use crate::forms::room::{cell, text};
use crate::forms::{study, Window};
use crate::help::analysis::dev;
use crate::help::{en, ToolHelp, NONE};
use kangal_analysis::waves::{
    compute_ports, AntennaResult, AntennaRoom, AntennaWanted, Driven, Lattice, PortsResult, Row,
    RowBeam, Side, Split, Taper,
};
use kangal_analysis::Watch;
use kangal_waves::c64;

struct AntennaEngine;

/// Below this the pattern is not drawn further, dBi.
const FAINT: f64 = -40.0;
/// The power that is sent, lost and comes back may differ by this part.
const BALANCED: f64 = 0.05;

fn level(v: f64) -> f64 {
    10.0 * v.log10()
}

fn room(s: &Settings) -> AntennaRoom {
    AntennaRoom {
        distance: s.get("distance"),
        low: ["low_x", "low_y", "low_z"].map(|id| match s.chosen(id) {
            "along" => Side::MirrorAlong,
            "across" => Side::MirrorAcross,
            "ground" => Side::Ground,
            _ => Side::Open,
        }),
    }
}

fn wanted(s: &Settings) -> AntennaWanted {
    let counts = ["first_count", "second_count"].map(|id| s.count(id));
    let axes = match s.chosen("rows_in") {
        "yz" => [1, 2],
        "zx" => [2, 0],
        _ => [0, 1],
    };
    let row = |i: usize, apart: &str| Row {
        axis: axes[i],
        count: counts[i],
        apart: s.get(apart),
    };
    let mut out = AntennaWanted {
        plane: s.get("plane"),
        split: match s.chosen("split") {
            "directions" => Some(Split::Directions(s.get("wanted"))),
            "turns" => Some(Split::Turns),
            _ => None,
        },
        rows: counts.iter().any(|c| *c > 1).then(|| Lattice {
            rows: [row(0, "first_apart"), row(1, "second_apart")],
            towards: [s.get("to_theta"), s.get("to_phi")],
            taper: match s.chosen("taper") {
                "lobes" => Taper::EqualLobes(s.get("lobes")),
                _ => Taper::Even,
            },
        }),
        ..AntennaWanted::default()
    };
    nearby::asked(s, &mut out);
    out
}

/// Every antenna result with the name of what drives it.
fn antennas(r: &PortsResult) -> impl Iterator<Item = (&str, &AntennaResult)> {
    let named = |d: &'_ Driven| d.antenna.is_some();
    r.driven
        .iter()
        .filter(move |d| named(d))
        .filter_map(|d| Some((driven_by(r, d), d.antenna.as_ref()?)))
}

fn alike(r: &PortsResult) -> Vec<Vec<FormCell>> {
    let row = |([a, b], alike): &([usize; 2], f64)| {
        vec![text(&r.names[*a]), text(&r.names[*b]), (*alike).into()]
    };
    r.alike.iter().map(row).collect()
}

/// What rows of the antenna send.
fn rows(r: &PortsResult) -> Vec<Vec<FormCell>> {
    let row = |(name, a): (&str, &AntennaResult)| {
        let own = a.rows.as_ref()?;
        let p = &own.pattern;
        let beam =
            |i: usize, of: fn(&RowBeam) -> Option<f64>| cell(p.beams[i].as_ref().and_then(of));
        let lobe = |b: &RowBeam| b.lobe.map(level);
        Some(vec![
            text(name),
            level(p.directivity).into(),
            level(own.gain).into(),
            p.strongest[0].into(),
            p.strongest[1].into(),
            beam(0, |b| b.width),
            beam(0, lobe),
            beam(1, |b| b.width),
            beam(1, lobe),
        ])
    };
    antennas(r).filter_map(row).collect()
}

/// Of the first port: its field in two parts, and what rows of it send.
fn further(mut out: FormValues, r: &PortsResult, a: &AntennaResult, s: &Settings) -> FormValues {
    let drawn = |points: &[[f64; 2]]| -> Vec<[f64; 2]> {
        let points = points.iter();
        points
            .map(|[x, gain]| [*x, level(*gain).max(FAINT)])
            .collect()
    };
    if let Some(split) = &a.split {
        let names = match s.chosen("split") {
            "turns" => ["Turns right", "Turns left"],
            _ => ["Along the wanted direction", "Across it"],
        };
        let lines = names.into_iter().zip(&split.cuts);
        let lines = lines.map(|(name, points)| (name.to_owned(), drawn(points)));
        let row = |(name, a): (&str, &AntennaResult)| {
            let own = a.split.as_ref()?.unwanted;
            // Nothing at all, or nothing but the other one.
            let own = Some(level(own)).filter(|v| v.is_finite());
            Some(vec![text(name), cell(own)])
        };
        out = out
            .chart("antenna_parts", lines.collect())
            .table("antenna_split", antennas(r).filter_map(row).collect());
    }
    if let Some(own) = &a.rows {
        out = out
            .chart(
                "antenna_rows_pattern",
                vec![(
                    "Plane through Z and the strongest direction, from Z".into(),
                    drawn(&own.cut),
                )],
            )
            .table("antenna_rows", rows(r))
            .say(
                Weight::Note,
                "Rows of antennas: each is taken to send as this one does alone. What neighbours do \
                 to each other is left out; closer than half a wave length it counts for much, and \
                 the ones at the ends differ from those in the middle.",
            );
        if own.pattern.repeats {
            out = out.say(
                Weight::Warning,
                "The antennas stand so far apart that a second beam appears beside the one that is \
                 steered.",
            );
        }
    }
    if !r.alike.is_empty() {
        out = out.table("antenna_alike", alike(r)).say(
            Weight::Note,
            "How alike the signals of two ports are holds for waves that come evenly from \
             everywhere: 0 for two streams that have nothing in common, below 0.25 good enough for \
             most uses.",
        );
    }
    out
}

fn sent(r: &PortsResult) -> Vec<Vec<FormCell>> {
    let row = |(name, a): (&str, &AntennaResult)| {
        vec![
            text(name),
            level(a.directivity).into(),
            level(a.gain).into(),
            level(a.realised).into(),
            a.strongest[0].into(),
            a.strongest[1].into(),
            cell(a.width),
            cell(a.front_to_back.map(level)),
            // Of fields, not of powers. A straight one has none.
            cell(Some(2.0 * level(a.axial_ratio)).filter(|v| v.is_finite() && *v < 60.0)),
        ]
    };
    antennas(r).map(row).collect()
}

fn cuts(a: &AntennaResult) -> Vec<Line> {
    let names = [
        "Plane X-Z, from Z",
        "Plane Y-Z, from Z",
        "Plane X-Y, from X",
    ];
    let line = |(name, points): (&str, &Vec<[f64; 2]>)| {
        let points = points
            .iter()
            .map(|[angle, gain]| [*angle, level(*gain).max(FAINT)]);
        (name.to_owned(), points.collect())
    };
    let mut out: Vec<Line> = names.into_iter().zip(&a.cuts).map(line).collect();
    if !a.plane.is_empty() {
        out.push(line(("Plane asked for, from Z", &a.plane)));
    }
    out
}

fn values(r: &PortsResult, s: &Settings) -> FormValues {
    let mut out = ports(FormValues::of(&ANTENNA), r, s.get("refer"))
        .table("antenna_sent", sent(r))
        .chart("antenna_input", input(r));
    let first = r.driven.first();
    let Some((d, a)) = first.and_then(|d| Some((d, d.antenna.as_ref()?))) else {
        return out;
    };
    out = out
        .number("gain", level(a.gain))
        .number("efficiency", a.efficiency)
        .chart("antenna_pattern", cuts(a));
    out = further(out, r, a, s);
    let line = d
        .mode
        .filter(|m| r.modes[*m].as_ref().is_some_and(|m| m.is_line));
    if let Some(mode) = line {
        let z = c64::new(1.0, 0.0) / r.scattering.input_admittance(mode);
        out = out.number("resistance", z.re).number("reactance", z.im);
    }
    let taken = 1.0 - d.back - d.through;
    let lost = (d.picture.lost.iter().sum::<f64>() + d.picture.elsewhere) / d.power;
    let off = (taken - lost) / taken - a.efficiency;
    if taken > 0.01 && off.abs() > BALANCED {
        let text = format!(
            "{:.0} % of the power the antenna takes in is neither sent nor lost in the result: \
             smaller elements or a larger distance to the outside tell more.",
            100.0 * off.abs()
        );
        out = out.say(Weight::Warning, text);
    }
    out
}

impl OnBodies for AntennaEngine {
    fn compute(&self, job: &Job, bodies: &[BodyOf], watch: &mut Watch) -> Outcome {
        let s = asked(job, &ANTENNA)?;
        let ports_asked = ports_asked(job, &s)?;
        let around = Around::of_ports(&s, 0.0, &ports_asked);
        let (case, mut notes) = case(job, bodies, &around)?;
        let mut found = compute_ports(
            &case,
            &ports_asked,
            Some((&room(&s), &wanted(&s))),
            field_finer::asked(job),
            watch,
        )?;
        notes.extend(field_finer::told(job, found.finer.take()));
        let mut values = values(&found, &s);
        if let Some(first) = found.driven.first() {
            values = values.table("wave_lost", lost(&case, &first.picture));
            values = nearby::told(values, &case, &found, &s, &job.study.curve);
        }
        notes.extend(found.notes);
        let steps = found.driven.into_iter().map(|d| step(d.picture, 0.0));
        let steps = steps.collect();
        let ids: Vec<_> = bodies.iter().filter_map(|b| b.id).collect();
        Ok(computed(
            values,
            found.skin,
            steps,
            found.elements,
            notes,
            &ids,
        ))
    }
}

pub(in crate::forms) static WINDOW: Window = Window {
    form: &ANTENNA,
    engine: Engine::Own(&AntennaEngine),
    entries: None,
    create: |_| study(&ANTENNA),
    // Its ports and walls are those of the other studies of waves.
    loads: &[],
    group: "tb_ana_wave_ports",
    texts: TEXT,
    help: HELP,
    icons: &[("ana_case_antenna", icons::ANTENNA)],
};

const TEXT: &[(&str, &str, &str)] = &[
    ("ana_case_antenna", "Antenna", ""),
    (
        "prompt_ana_case_antenna",
        "Say over which frequencies and what is at the low ends of the bodies, then OK",
        "",
    ),
    (
        "map_ask_antenna",
        "How well does an antenna take power in, and where does it send it?",
        "",
    ),
    (
        "f_ana_antenna_distance",
        "Room around it, in longest wave lengths",
        "",
    ),
    ("f_ana_antenna_low_x", "At the low end along X", ""),
    ("f_ana_antenna_low_y", "At the low end along Y", ""),
    ("f_ana_antenna_low_z", "At the low end along Z", ""),
    ("ana_antenna_side_open", "open room", ""),
    (
        "ana_antenna_side_along",
        "a plane of symmetry the electric field runs along",
        "",
    ),
    (
        "ana_antenna_side_across",
        "a plane of symmetry the electric field stands on",
        "",
    ),
    ("ana_antenna_side_ground", "an endless plane of metal", ""),
    ("ana_antenna_gain", "Gain, dBi", ""),
    ("ana_antenna_efficiency", "Efficiency", ""),
    ("ana_antenna_resistance", "Input resistance", ""),
    ("ana_antenna_reactance", "Input reactance", ""),
    ("f_ana_antenna_sent", "What it sends", ""),
    ("f_ana_antenna_input", "Input impedance", ""),
    ("f_ana_antenna_pattern", "Gain by direction", ""),
    ("ana_col_antenna_directivity", "Directivity, dBi", ""),
    ("ana_col_antenna_gain", "Gain, dBi", ""),
    ("ana_col_antenna_realised", "Realised gain, dBi", ""),
    ("ana_col_antenna_from_z", "Strongest, from Z", ""),
    ("ana_col_antenna_from_x", "Strongest, from X", ""),
    ("ana_col_antenna_width", "Width at half power", ""),
    ("ana_col_antenna_front_to_back", "Front to back", ""),
    ("ana_col_antenna_axial_ratio", "Axial ratio", ""),
    ("ana_col_antenna_angle", "Angle", ""),
    ("f_ana_antenna_plane", "Further plane through Z, from X", ""),
    ("f_ana_antenna_split", "The field", ""),
    ("ana_antenna_split_whole", "as a whole", ""),
    (
        "ana_antenna_split_directions",
        "along a direction and across it",
        "",
    ),
    (
        "ana_antenna_split_turns",
        "turning to the right and to the left",
        "",
    ),
    ("f_ana_antenna_wanted", "Wanted direction, from X", ""),
    ("f_ana_antenna_first_count", "Antennas in a row", ""),
    ("f_ana_antenna_second_count", "Rows of them", ""),
    ("f_ana_antenna_rows_in", "The rows run", ""),
    (
        "ana_antenna_rows_xy",
        "along X, beside each other along Y",
        "",
    ),
    (
        "ana_antenna_rows_yz",
        "along Y, beside each other along Z",
        "",
    ),
    (
        "ana_antenna_rows_zx",
        "along Z, beside each other along X",
        "",
    ),
    ("f_ana_antenna_first_apart", "Apart in a row", ""),
    ("f_ana_antenna_second_apart", "From row to row", ""),
    ("f_ana_antenna_to_theta", "Steered to, from Z", ""),
    ("f_ana_antenna_to_phi", "Steered to, from X", ""),
    ("f_ana_antenna_taper", "Driven", ""),
    ("ana_antenna_taper_even", "all alike", ""),
    (
        "ana_antenna_taper_lobes",
        "less towards the ends, for low side lobes",
        "",
    ),
    ("f_ana_antenna_lobes", "Side lobes below the beam, dB", ""),
    (
        "f_ana_antenna_split_table",
        "The unwanted part of the field",
        "",
    ),
    (
        "ana_col_antenna_unwanted",
        "Unwanted over wanted, strongest direction",
        "",
    ),
    ("f_ana_antenna_rows", "What rows of it send", ""),
    (
        "ana_col_antenna_first_width",
        "Width in the plane of a row",
        "",
    ),
    ("ana_col_antenna_first_lobe", "Highest side lobe there", ""),
    ("ana_col_antenna_second_width", "Width across the rows", ""),
    (
        "ana_col_antenna_second_lobe",
        "Highest side lobe across",
        "",
    ),
    ("f_ana_antenna_alike", "How alike their signals are", ""),
    ("ana_col_antenna_one", "One", ""),
    ("ana_col_antenna_other", "Other", ""),
    ("ana_col_antenna_alike", "Alike, 0 to 1", ""),
    (
        "f_ana_antenna_parts",
        "Both parts of the field by direction",
        "",
    ),
    (
        "f_ana_antenna_rows_pattern",
        "Gain of the rows by direction",
        "",
    ),
];

const HELP: &[ToolHelp] = &[ToolHelp {
    id: "ana_case_antenna",
    summary: en("Adds a case that computes an antenna in open room: its input impedance and reflection over the frequency, gain, pattern and losses."),
    when: en("For wire, printed, slot and horn antennas up to a few wave lengths large."),
    steps: &[
        en("Draw the metal, the insulators and a small body of air where it is fed. Give all of them materials."),
        en("Click Antenna, type the range of frequencies, and click OK."),
        en("Click Gap Port and pick the face in the feed, or Wave Port for a guide that ends at a flat side of the room. Thin tracks can be a Wave Wall."),
        en("Click Compute. Results shows reflection, input impedance, the pattern in three planes and the fields."),
    ],
    inputs: &[
        en("Lowest and highest frequency: the lowest sets the size of the room, the highest that of the elements. A narrow range is much faster."),
        en("Room around it: from the bodies to the layer in which waves die out. 0.2 is enough for most; take more for an antenna that sends little."),
        en("At the low ends along X, Y, Z: open room, a plane of symmetry, or an endless plane of metal. Symmetry saves half of the elements each time; gain and power sent are those of the whole antenna."),
        en("Frequency, power and moment of the pictures and of the pattern."),
        en("The ports are driven: one after the other, or all together, each with its part of the power and its phase. Two crossed antennas a quarter turn apart send a round wave."),
        en("Further plane through Z: one more line in the pattern, and the plane in which the field is taken apart."),
        en("The field: as a whole; along a wanted direction and across it, as a test range measures it; or turning to the right and to the left, looking the way the wave goes. Turning right or left tells how much of a round wave is lost to the other turn."),
        en("Antennas in a row, rows of them: more than one shows what many of this antenna send together, steered into a direction, with even drives or with fewer side lobes. The antenna is computed once, whole: planes of symmetry have to go."),
        en("Where it seems to stand: the place its waves come from, as nearly as there is one, within this angle of the strongest direction. A dish wants it at its focus. The table tells how much phase is left; above 10 deg there is no such place."),
        en("Field near it: along a line, on a square or on a ball, told from the middle of the antenna, or from the plane it stands on. Only places outside the room it was computed in count; further in the pictures show the field."),
        en("Power by mass: what bodies such as tissue take in, at one place and as a mean over cubes of 1 g or 10 g. They need a density and a resistivity or a loss tangent. With several ports the power through the skin is told too, also for the worst phases between them."),
        en("What it sends at a distance: so many frequencies over the range, each solved in full, for the same power at each, or for pulses of a voltage behind the resistance of the first port. A device over ground sends up to twice the field. Hold it against a limit: type the one you have to keep, in MHz and dB over 1 uV/m; the result tells how far below it stays."),
        en("Reference of the file: the resistance the parameters in the file refer to."),
        en("Refine until the numbers stand still: computes on finer and finer meshes, smaller where the field is wrong, until the scattering parameters change by less than the limit from mesh to mesh, twice running. Meshes at most and nodes at most end it before; the notes then tell what still changes. It is done at the highest frequency and that of the pictures; the range and the pattern are then computed on the last mesh."),
    ],
    creates: en("Antenna.n with its ports, solution and sensors; one undo step."),
    shortcuts: NONE,
    tips: en("Impedances are those of the piece that is there. A symmetry plane the electric field stands on, through the middle of the feed, halves the voltage: the whole antenna has twice the impedance. One the field runs along halves the current: the whole has half. Directivity compares with the power sent, gain with the power taken in, realised gain with the power that comes."),
    dev: dev("commands::analysis_studies::StudySetup (StudyKind::Form, ANTENNA); forms::waves::antenna -> kangal_analysis::waves::compute_ports", FILES, "Analysis::studies (analysis::Study)"),
}];

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analysis::Filled;

    #[test]
    fn the_sides_reach_the_engine() {
        let own = Filled::usual(&ANTENNA).with("low_z", 3.0).unwrap();
        let own = own.with("low_x", 1.0).unwrap();
        let wanted = [Side::MirrorAlong, Side::Open, Side::Ground];
        assert_eq!(room(&own.settings).low, wanted);
    }

    #[test]
    fn rows_and_parts_are_asked_for() {
        let usual = Filled::usual(&ANTENNA);
        assert_eq!(wanted(&usual.settings), AntennaWanted::default());
        let own = usual.with("first_count", 8.0).unwrap();
        let own = own.with("rows_in", 1.0).unwrap().with("split", 2.0);
        let found = wanted(&own.unwrap().settings);
        assert_eq!(found.split, Some(Split::Turns));
        let rows = found.rows.unwrap().rows;
        assert_eq!((rows[0].axis, rows[0].count, rows[1].count), (1, 8, 1));
    }

    #[test]
    fn a_pattern_ends_where_nothing_is_sent() {
        let a = AntennaResult {
            sent: 1.0,
            directivity: 2.0,
            gain: 1.0,
            realised: 1.0,
            efficiency: 0.5,
            strongest: [0.0; 2],
            width: None,
            front_to_back: None,
            axial_ratio: f64::INFINITY,
            cuts: [vec![[0.0, 10.0], [1.0, 0.0]], Vec::new(), Vec::new()],
            plane: Vec::new(),
            split: None,
            rows: None,
            centre: None,
            near: Vec::new(),
            near_middle: None,
            too_near: 0,
        };
        let lines = cuts(&a);
        assert_eq!(lines[0].1, [[0.0, 10.0], [1.0, FAINT]]);
    }
}
