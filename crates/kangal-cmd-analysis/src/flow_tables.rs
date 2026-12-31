// SPDX-License-Identifier: AGPL-3.0-or-later
//! The table and the chart of a flow (docs/design/flow-case.md): Results, the
//! report and a saved file show the same rows.

use crate::analysis::{
    CarriedGas, FireValues, FlowAverage, FlowCourse, FlowEnd, FlowSwing, FlowValues, GrainGroup,
    GrainValues, GrainsDone, IceValues, Study,
};
use crate::analysis_sensors::ZERO_CELSIUS;
use crate::command::{Axis, Chart, Series};
use crate::i18n::tr;
use crate::picture::Words;
use crate::table::{head, Cell, Table};
use crate::units::{NumberFormat, Quantity as Q};

/// What passes each inlet and opening.
pub(crate) fn ends(words: &Words, study: &Study, v: &FlowValues) -> Table {
    let (lang, f) = (words.lang, words.format);
    let warm = v.ends.iter().any(|e| e.temperature.is_some());
    let mut heads: Vec<String> = [
        "ana_col_load",
        "ana_col_flow_volume",
        "ana_col_flow_mass",
        "ana_col_flow_pressure",
        "ana_col_flow_total",
    ]
    .map(|key| tr(lang, key).to_owned())
    .to_vec();
    if warm {
        heads.push(head(tr(lang, "ana_show_temperature"), f, Q::Temperature));
    }
    let carries = v.ends.iter().any(|e| e.share.is_some());
    if carries {
        heads.push(tr(lang, "ana_col_flow_share").to_owned());
        heads.push(tr(lang, "ana_col_flow_uneven").to_owned());
    }
    // The gases by their names, percent of the mass.
    let gases: Vec<usize> = (study.kind.flowing().and_then(|own| own.gases).iter())
        .flat_map(|g| g.used())
        .filter(|_| v.ends.iter().any(|e| e.gases.is_some()))
        .map(|(k, kind)| {
            let which = CarriedGas::ALL.iter().position(|a| *a == kind).unwrap_or(0);
            heads.push(format!("{}, %", tr(lang, CarriedGas::KEYS[which])));
            k
        })
        .collect();
    let row = |e: &FlowEnd| {
        let load = study.loads.iter().find(|l| l.id == e.item)?;
        let mut row = vec![
            Cell::text(&load.name),
            Cell::of(f, Q::Real, 6e4 * e.volume),
            Cell::of(f, Q::Real, e.mass),
            Cell::of(f, Q::Real, e.pressure),
            Cell::of(f, Q::Real, e.total_pressure),
        ];
        if warm {
            let own = e.temperature.map(|t| t + ZERO_CELSIUS);
            row.push(own.map_or_else(|| Cell::text(""), |t| Cell::of(f, Q::Temperature, t)));
        }
        if carries {
            let [mean, off] = e.share.unwrap_or_default();
            let uneven = if mean > 0.0 { off / mean } else { 0.0 };
            row.push(Cell::of(f, Q::Real, 100.0 * mean));
            row.push(Cell::of(f, Q::Real, 100.0 * uneven));
        }
        let own = e.gases.unwrap_or_default();
        row.extend(gases.iter().map(|k| Cell::of(f, Q::Real, 100.0 * own[*k])));
        Some(row)
    };
    Table {
        heads,
        rows: v.ends.iter().filter_map(row).collect(),
    }
}

/// Where the grains of each size went.
pub(crate) fn grains(words: &Words, g: &GrainValues) -> Table {
    let (lang, f) = (words.lang, words.format);
    let row = |g: &GrainGroup| -> Vec<Cell> {
        let [low, high] = g.sizes;
        let all = [low, high, 100.0 * g.caught, 100.0 * g.left];
        all.map(|v| Cell::of(f, Q::Real, v)).into()
    };
    Table {
        heads: [
            "ana_col_grain_from",
            "ana_col_grain_to",
            "ana_col_grain_caught",
            "ana_col_grain_left",
        ]
        .map(|key| tr(lang, key).to_owned())
        .into(),
        rows: g.by_size.iter().map(row).collect(),
    }
}

/// What the grains or drops did beside flying: the text key of each number, and the number.
pub(crate) fn spray(f: &NumberFormat, g: &GrainValues) -> Vec<(&'static str, String)> {
    let Some(d): Option<GrainsDone> = g.done else {
        return Vec::new();
    };
    let number = |v| f.result_number(Q::Real, v);
    let [x, y, z] = d.push.map(|p| f.result(Q::Force, p));
    let mut out = vec![
        ("f_ana_spray_amount", format!("{} kg/s", number(d.amount))),
        ("f_ana_spray_push", format!("{x}, {y}, {z}")),
    ];
    if d.heat != 0.0 {
        out.push(("f_ana_spray_heat", f.result(Q::Power, d.heat)));
    }
    if d.vapour > 0.0 {
        let dried = format!("{} %", number(100.0 * g.dried));
        out.push(("f_ana_spray_dried", dried));
        out.push(("f_ana_spray_vapour", format!("{} kg/s", number(d.vapour))));
    }
    let mean = d.mean_left.map(|m| format!("{} \u{b5}m", number(m)));
    out.extend(mean.map(|m| ("f_ana_spray_mean", m)));
    if let Some(w) = d.worn {
        let [deepest, a, b, c] =
            [w.deepest, w.at[0], w.at[1], w.at[2]].map(|v| f.result(Q::Length, v));
        // Never a number of wear without the hardness it holds for.
        let of = number(w.hardness);
        out.push((
            "f_ana_spray_worn",
            format!("{deepest} ({a}, {b}, {c}); walls of {of} GPa"),
        ));
        let eaten = number(w.volume);
        out.push(("f_ana_spray_eaten", format!("{eaten} mm\u{b3}")));
    }
    if let Some(l) = d.film {
        let thick = f.result(Q::Length, l.thickest);
        out.push((
            "f_ana_spray_film",
            format!("{thick}, {} m/s", number(l.fastest)),
        ));
        let [lands, gathers] = [l.lands, l.gathers].map(number);
        out.push(("f_ana_spray_lands", format!("{lands} / {gathers} kg/s")));
    }
    out
}

/// What came of a cloud that leaves ice: the text key of each number, and the number.
pub(crate) fn ice(f: &NumberFormat, i: &IceValues) -> Vec<(&'static str, String)> {
    let number = |v| f.result_number(Q::Real, v);
    let mass = |v| f.result(Q::Mass, v);
    let percent = |part: f64| format!("{} %", number(100.0 * part));
    let [thick, x, y, z] = [i.thickest, i.at[0], i.at[1], i.at[2]].map(|v| f.result(Q::Length, v));
    let mut out = vec![
        ("f_ana_ice_thickest", format!("{thick} ({x}, {y}, {z})")),
        (
            "f_ana_ice_mass",
            format!("{} / {}", mass(i.ice), mass(i.lands)),
        ),
        (
            "f_ana_ice_left",
            format!("{} / {}", mass(i.dries), mass(i.stays)),
        ),
        (
            "f_ana_ice_share",
            format!("{} / {}", percent(i.share), percent(i.largest_share)),
        ),
    ];
    if let Some((heat, coldest)) = i.heat.zip(i.coldest) {
        let at = f.result(Q::Temperature, coldest + ZERO_CELSIUS);
        out.push((
            "f_ana_ice_warms",
            format!("{}; {at}", f.result(Q::Power, heat)),
        ));
    }
    if let Some(force) = i.force {
        let [x, y, z] = force.map(|p| f.result(Q::Force, p));
        out.push(("f_ana_ice_force", format!("{x}, {y}, {z}")));
    }
    out
}

/// What came of a fuel that burns: the text key of each number, and the number.
pub(crate) fn fire(f: &NumberFormat, b: &FireValues) -> [(&'static str, String); 5] {
    let number = |v| f.result_number(Q::Real, v);
    let degrees = |t| f.result(Q::Temperature, t + ZERO_CELSIUS);
    let percent = |part: f64| format!("{} %", number(100.0 * part));
    let [power, fed] = [b.power, b.fed].map(|p| f.result(Q::Power, p));
    let ppm = format!("{} ppm", number(1e6 * b.monoxide));
    [
        ("f_ana_fire_power", format!("{power} / {fed}")),
        ("f_ana_fire_left", format!("{} / {ppm}", percent(b.unburnt))),
        ("f_ana_fire_oxygen", percent(b.oxygen)),
        (
            "f_ana_fire_hottest",
            format!("{} / {}", degrees(b.hottest), degrees(b.hottest_out)),
        ),
        ("f_ana_fire_uneven", format!("{} K", number(b.uneven))),
    ]
}

/// How the rounds came to rest: what did not balance, on a logarithmic axis.
pub(crate) fn settling(words: &Words, v: &FlowValues) -> Chart {
    let each = f64::from(v.quality.rounds) / v.rounds.len().max(1) as f64;
    let line = |key, k: usize| Series {
        name: tr(words.lang, key).to_owned(),
        points: (v.rounds.iter().enumerate())
            .filter(|(_, r)| r[k] > 0.0)
            .map(|(i, r)| [each * (i as f64 + 1.0), r[k]])
            .collect(),
    };
    let mut series = vec![line("ana_flow_mass", 0), line("ana_flow_momentum", 1)];
    if v.heat.is_some() {
        series.push(line("ana_flow_heat_left", 2));
    }
    Chart {
        x: Axis {
            title: tr(words.lang, "ana_flow_round").to_owned(),
            logarithmic: false,
        },
        y: Axis {
            title: tr(words.lang, "ana_flow_left").to_owned(),
            logarithmic: true,
        },
        series,
    }
}

/// The moments a picture is kept of, with the force at the step nearest to each.
pub(crate) fn moments(words: &Words, c: &FlowCourse) -> Table {
    let (lang, f) = (words.lang, words.format);
    let named = |key, q| head(tr(lang, key), f, q);
    let heads = vec![
        named("ana_col_time", Q::Time),
        named("ana_col_force_x", Q::Force),
        named("ana_col_force_y", Q::Force),
        named("ana_col_force_z", Q::Force),
        tr(lang, "ana_col_flow_loss").to_owned(),
    ];
    let row = |at: &f64| {
        let far = |p: &&[f64; 5]| (p[0] - at).abs();
        let near = c.history.iter().min_by(|a, b| far(a).total_cmp(&far(b)));
        let [_, x, y, z, loss] = near.copied().unwrap_or_default();
        let mut row = vec![Cell::of(f, Q::Time, *at)];
        row.extend([x, y, z].map(|v| Cell::of(f, Q::Force, v)));
        row.push(Cell::of(f, Q::Real, loss));
        row
    };
    // Before them the pictures of the whole course; the mean one with the mean force.
    let whole = |a: &FlowAverage| {
        let name = match a {
            FlowAverage::Mean => tr(lang, "ana_flow_seen_mean").to_owned(),
            FlowAverage::Swing => tr(lang, "ana_flow_seen_swing").to_owned(),
            FlowAverage::Tone(at) => {
                let at = f.result(Q::Frequency, *at);
                format!("{} {at}", tr(lang, "ana_flow_seen_tone"))
            }
        };
        let mut row = vec![Cell::text(&name)];
        match a {
            FlowAverage::Mean => row.extend(c.force.map(|s| Cell::of(f, Q::Force, s.mean))),
            FlowAverage::Swing => row.extend(c.force.map(|s| Cell::of(f, Q::Force, s.half))),
            FlowAverage::Tone(_) => row.extend([(); 3].map(|()| Cell::text(""))),
        }
        row.push(Cell::text(""));
        row
    };
    let first = c.averages.iter().map(whole);
    Table {
        heads,
        rows: first.chain(c.moments.iter().map(row)).collect(),
    }
}

/// How strongly the force and the pressure at the place that is followed swing at each
/// frequency, both axes logarithmic.
pub(crate) fn spectrum(words: &Words, c: &FlowCourse) -> Option<Chart> {
    let (lang, s) = (words.lang, c.spectrum.as_ref()?);
    let line = |(k, key): (usize, &'static str)| Series {
        name: tr(lang, key).to_owned(),
        points: (s.lines.iter())
            .filter(|l| l[k] > 0.0)
            .map(|l| [l[0], l[k]])
            .collect(),
    };
    let mut lines = vec![
        (1, "ana_col_force_x"),
        (2, "ana_col_force_y"),
        (3, "ana_col_force_z"),
    ];
    if c.place.is_some() {
        lines.push((4, "ana_flow_place_pressure"));
    }
    Some(Chart {
        x: Axis {
            title: tr(lang, "ana_flow_spectrum_x").to_owned(),
            logarithmic: true,
        },
        y: Axis {
            title: tr(lang, "ana_flow_spectrum_y").to_owned(),
            logarithmic: true,
        },
        series: lines.into_iter().map(line).collect(),
    })
}

/// What was read from the course beside the force: the text key of each row and its value.
pub(crate) fn read(f: &NumberFormat, c: &FlowCourse) -> Vec<(&'static str, String)> {
    let number = |v| f.result_number(Q::Real, v);
    let mut out = Vec::new();
    out.extend(c.from.map(|t| ("f_ana_flow_from", f.result(Q::Time, t))));
    if let Some(doubt) = c.doubt {
        let all = f.result_list(Q::Force, &doubt);
        out.push((
            "f_ana_flow_mean_doubt",
            format!("{all}{}", f.result_suffix(Q::Force)),
        ));
    }
    if let Some(s) = c.steps {
        let [short, long] = [s.shortest, s.longest].map(|t| f.result(Q::Time, t));
        out.push((
            "f_ana_flow_steps_found",
            format!("{} / {}; {short} ... {long}", s.taken, s.thrown),
        ));
    }
    if let Some([at, force]) = c.spectrum.as_ref().and_then(|s| s.tone) {
        let said = [f.result(Q::Frequency, at), f.result(Q::Force, force)];
        out.push(("f_ana_flow_strongest", said.join(" / ")));
    }
    let swung = |s: &FlowSwing| {
        let beats = s.beats.map(|b| format!(" / {}", f.result(Q::Frequency, b)));
        let beats = beats.unwrap_or_default();
        format!("{} / {}{beats}", number(s.mean), number(s.half))
    };
    if let Some(p) = &c.place {
        out.push(("f_ana_flow_there_pressure", swung(&p.pressure)));
        out.push(("f_ana_flow_there_speed", swung(&p.speed)));
    }
    if let Some(h) = &c.noise {
        out.push((
            "f_ana_flow_noise",
            format!("{} dB ({} m)", number(h.level), number(h.far)),
        ));
        out.extend(h.tone.map(|[at, level]| {
            let at = f.result(Q::Frequency, at);
            (
                "f_ana_flow_noise_tone",
                format!("{} dB / {at}", number(level)),
            )
        }));
        out.push(("f_ana_flow_noise_power", format!("{} dB", number(h.power))));
    }
    out
}

/// The force on the walls, step after step.
pub(crate) fn course(words: &Words, c: &FlowCourse) -> Chart {
    let (lang, f) = (words.lang, words.format);
    let line = |(k, key)| Series {
        name: tr(lang, key).to_owned(),
        points: (c.history.iter())
            .map(|p| [f.to_display(Q::Time, p[0]), f.to_display(Q::Force, p[k])])
            .collect(),
    };
    let lines = [
        (1, "ana_col_force_x"),
        (2, "ana_col_force_y"),
        (3, "ana_col_force_z"),
    ];
    Chart {
        x: Axis {
            title: head(tr(lang, "ana_col_time"), f, Q::Time),
            logarithmic: false,
        },
        y: Axis {
            title: head(tr(lang, "f_ana_flow_course"), f, Q::Force),
            logarithmic: false,
        },
        series: lines.map(line).into(),
    }
}

/// The coldest and the warmest place of the walls, each with its body where there are several.
pub(crate) fn degrees(f: &NumberFormat, v: &FlowValues) -> Option<String> {
    let all = v.temperatures?;
    let [low, high] = [0, 1].map(|k| {
        let own = f.result(Q::Temperature, all[k] + ZERO_CELSIUS);
        match v.temperatures_on.get(k) {
            Some(body) => format!("{own} ({body})"),
            None => own,
        }
    });
    Some(format!("{low} ... {high}"))
}
