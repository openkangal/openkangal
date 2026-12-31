// SPDX-License-Identifier: AGPL-3.0-or-later
//! The tables of what welds, joints of a mechanism and glue carry, and of
//! what rules ask of welds and bolts (docs/design/analysis-bodies.md, "Welds
//! and connectors in the window"). Results, the report and a saved file show
//! the same rows.

use crate::analysis::{
    Analysis, Behaviour, Demand, DemandOf, JointDetail, JointValue, WeldForm, WeldPieceValue,
};
use crate::i18n::tr;
use crate::picture::Words;
use crate::result_tables::{clean, number_cell};
use crate::table::{head, Cell, Table};
use crate::units::Quantity as Q;

/// Makes a table of what the connections of a solution carry.
type Tables = fn(&Words, &Analysis, &[JointValue]) -> Table;

/// The tables beside those of the faces and bolts, by the names of their
/// rows in Results.
pub(crate) const JOINING: [(&str, Tables); 5] = [
    ("f_ana_demands", demands),
    ("f_ana_welds", welds),
    ("f_ana_joint_motions", motions),
    ("f_ana_glue", glue),
    ("f_ana_joint_remarks", remarks),
];

/// The name of each of `joints`; the lines of a weld on several are
/// numbered.
pub(crate) fn names(a: &Analysis, joints: &[JointValue]) -> Vec<String> {
    let count = |own: &[JointValue], id| own.iter().filter(|j| j.connection == id).count();
    let of = |(i, j): (usize, &JointValue)| {
        let name = a.connection(j.connection).map_or("", |c| &c.name);
        match count(joints, j.connection) {
            1 => name.to_owned(),
            _ => format!("{name} ({})", count(&joints[..=i], j.connection)),
        }
    };
    joints.iter().enumerate().map(of).collect()
}

/// What rules ask of the welds and bolts; the demand that uses most first.
pub(crate) fn demands(words: &Words, a: &Analysis, joints: &[JointValue]) -> Table {
    let (lang, f) = (words.lang, words.format);
    let mut heads = [
        "ana_rep_name",
        "ana_col_demand",
        "ana_col_acting",
        "ana_col_allowed",
    ]
    .map(|k| tr(lang, k).to_owned())
    .to_vec();
    heads.push(tr(lang, "ana_col_used").to_owned());
    let row = |name: &String, d: &Demand| {
        let shown = |v: f64| match d.of {
            DemandOf::Stress => f.result(Q::Pressure, v),
            DemandOf::Force => f.result(Q::Force, v),
            DemandOf::Share => f.result(Q::Real, v),
        };
        vec![
            Cell::text(name),
            Cell::text(&d.what),
            Cell::text(shown(d.acting)),
            Cell::text(shown(d.allowed)),
            Cell::of(f, Q::Real, 100.0 * d.used()),
        ]
    };
    let mut rows = Vec::new();
    for (name, j) in names(a, joints).iter().zip(joints) {
        let mut own: Vec<&Demand> = j.demands.iter().collect();
        own.sort_by(|a, b| b.used().total_cmp(&a.used()));
        rows.extend(own.into_iter().map(|d| row(name, d)));
    }
    Table { heads, rows }
}

/// The place of each weld that carries most: by the rules, else by its
/// force.
pub(crate) fn welds(words: &Words, a: &Analysis, joints: &[JointValue]) -> Table {
    let (lang, f) = (words.lang, words.format);
    let mut heads = vec![
        tr(lang, "ana_rep_name").to_owned(),
        tr(lang, "ana_col_weld_places").to_owned(),
    ];
    heads.extend(["X", "Y", "Z"].map(|x| {
        head(
            &format!("{} {x}", tr(lang, "ana_col_worst_at")),
            f,
            Q::Length,
        )
    }));
    heads.extend(
        ["ana_col_weld_force", "ana_col_weld_bending", "ana_col_used"]
            .map(|k| tr(lang, k).to_owned()),
    );
    let size = |p: &WeldPieceValue| p.force.iter().map(|v| v * v).sum::<f64>().sqrt();
    let row = |(name, j): (&String, &JointValue)| {
        let Some(JointDetail::Weld { pieces, .. }) = &j.detail else {
            return None;
        };
        let much = |p: &WeldPieceValue| (p.used.unwrap_or(0.0), size(p));
        let worst = pieces.iter().max_by(|a, b| {
            let (a, b) = (much(a), much(b));
            a.0.total_cmp(&b.0).then(a.1.total_cmp(&b.1))
        })?;
        // For each mm of a seam, of a spot as a whole.
        let unit = if worst.length > 0.0 { "/mm" } else { "" };
        let mut row = vec![Cell::text(name), Cell::text(pieces.len().to_string())];
        row.extend(worst.at.map(|v| Cell::of(f, Q::Length, v)));
        row.push(Cell::text(format!(
            "{}{unit}",
            f.result(Q::Force, size(worst))
        )));
        row.push(Cell::text(format!(
            "{} N\u{b7}mm{unit}",
            f.result_number(Q::Real, worst.bending)
        )));
        row.push(number_cell(f, Q::Real, worst.used.map(|u| 100.0 * u)));
        Some(row)
    };
    let rows = names(a, joints);
    let rows = rows.iter().zip(joints).filter_map(row).collect();
    Table { heads, rows }
}

/// How the joints of a mechanism and the struts moved, and what they carry
/// along and about their own axes.
pub(crate) fn motions(words: &Words, a: &Analysis, joints: &[JointValue]) -> Table {
    let (lang, f) = (words.lang, words.format);
    let numbered =
        |key: &str, unit: &str| [1, 2, 3].map(|k| format!("{} {k} ({unit})", tr(lang, key)));
    let [length, force, moment] = [Q::Length, Q::Force, Q::Moment].map(|q| f.result_suffix(q));
    let mut heads = vec![
        tr(lang, "ana_rep_name").to_owned(),
        tr(lang, "ana_col_behaviour").to_owned(),
    ];
    heads.extend(numbered("ana_col_moved", length.trim()));
    heads.extend(numbered("ana_col_turned", "\u{b0}"));
    heads.extend(numbered("ana_col_joint_force", force.trim()));
    heads.extend(numbered("ana_col_joint_moment", moment.trim()));
    let row = |(name, j): (&String, &JointValue)| {
        let Some(JointDetail::Motion { motion, force, .. }) = &j.detail else {
            return None;
        };
        let halves = |v: &[f64; 6]| [[v[0], v[1], v[2]], [v[3], v[4], v[5]]];
        let [moved, turned] = halves(motion);
        let [along, about] = halves(force);
        let what = a.connection(j.connection).map(|c| c.behaviour);
        let mut row = vec![
            Cell::text(name),
            Cell::text(what.map_or("", |b| tr(lang, b.said()))),
        ];
        row.extend(moved.map(|v| Cell::of(f, Q::Length, v)));
        row.extend(turned.map(|v| Cell::of(f, Q::Real, v.to_degrees())));
        row.extend(clean(along).map(|v| Cell::of(f, Q::Force, v)));
        row.extend(clean(about).map(|v| Cell::of(f, Q::Moment, v)));
        Some(row)
    };
    let rows = names(a, joints);
    let rows = rows.iter().zip(joints).filter_map(row).collect();
    Table { heads, rows }
}

/// How the layers of glue hold.
pub(crate) fn glue(words: &Words, a: &Analysis, joints: &[JointValue]) -> Table {
    let (lang, f) = (words.lang, words.format);
    let heads = vec![
        tr(lang, "ana_rep_name").to_owned(),
        head(tr(lang, "ana_col_holds"), f, Q::Area),
        head(tr(lang, "ana_col_gone"), f, Q::Area),
        tr(lang, "ana_col_used").to_owned(),
    ];
    let row = |(name, j): (&String, &JointValue)| match j.detail {
        Some(JointDetail::Glue { holds, gone, used }) => Some(vec![
            Cell::text(name),
            Cell::of(f, Q::Area, holds),
            Cell::of(f, Q::Area, gone),
            Cell::of(f, Q::Real, 100.0 * used),
        ]),
        _ => None,
    };
    let rows = names(a, joints);
    let rows = rows.iter().zip(joints).filter_map(row).collect();
    Table { heads, rows }
}

/// What is to be known of the demands; what is said of several connections
/// stands once.
pub(crate) fn remarks(words: &Words, a: &Analysis, joints: &[JointValue]) -> Table {
    let heads = ["ana_col_remark", "ana_rep_name"].map(|k| tr(words.lang, k).to_owned());
    let mut all: Vec<(&str, Vec<String>)> = Vec::new();
    for (name, j) in names(a, joints).into_iter().zip(joints) {
        for text in &j.remarks {
            match all.iter_mut().find(|r| r.0 == text) {
                Some(known) => known.1.push(name.clone()),
                None => all.push((text, vec![name.clone()])),
            }
        }
    }
    let row =
        |(text, names): (&str, Vec<String>)| vec![Cell::text(text), Cell::text(names.join(", "))];
    Table {
        heads: heads.to_vec(),
        rows: all.into_iter().map(row).collect(),
    }
}

/// The values of a behaviour in a few words, for the report.
pub(crate) fn values_said(words: &Words, b: &Behaviour) -> String {
    let (lang, f) = (words.lang, words.format);
    let length = |v: f64| f.result(Q::Length, v);
    let number = |v: f64| f.result_number(Q::Real, v);
    let said = |key, value: String| format!("{} {value}", tr(lang, key));
    match b {
        Behaviour::Friction(mu) => number(*mu),
        Behaviour::Bolt(b) => (b.preload).map_or_else(String::new, |p| {
            said("ana_said_preload", f.result(Q::Force, p))
        }),
        Behaviour::Weld(w) => match w.form {
            WeldForm::Fillet { throat } => said("ana_said_throat", length(throat)),
            WeldForm::Butt { throat } => {
                throat.map_or_else(String::new, |t| said("ana_said_throat", length(t)))
            }
            WeldForm::Spots { pitch, .. } => said("ana_said_pitch", length(pitch)),
        },
        Behaviour::Glued(g) => said("ana_said_thick", length(g.thickness)),
        Behaviour::Strut(s) => format!(
            "{} N/mm, {} N\u{b7}s/mm",
            number(s.stiffness),
            number(s.damping)
        ),
        _ => String::new(),
    }
}

#[cfg(test)]
#[path = "joint_tables_tests.rs"]
mod tests;
