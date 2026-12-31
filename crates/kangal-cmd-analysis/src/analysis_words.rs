// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a restraint, a load and the settings of a mesh are, in one line of
//! words for the report (docs/design/analysis-options.md, "Report").

use crate::analysis::{FacesNeeded, Filling, Item, Join, Load, LocalSize, MeshDetail, Region};
pub(crate) use crate::analysis_item_words::restraint;
use crate::analysis_item_words::triple;
use crate::i18n::{tr, Lang};
use crate::units::{NumberFormat, Quantity as Q};

pub(crate) fn load(lang: Lang, l: &Load, f: &NumberFormat) -> String {
    match l {
        Load::Form(l) => crate::forms::in_words(&l.settings, f, lang),
        _ => crate::analysis_item_words::load(lang, l, f),
    }
}

/// The same of a load of a study, which can differ from place to place.
pub(crate) fn load_item(lang: Lang, l: &Item<Load>, f: &NumberFormat) -> String {
    match l.varies {
        Some(_) => crate::analysis_item_words::load_item(lang, l, f),
        None => load(lang, &l.what, f),
    }
}

/// What the faces column says of a load that stands on none.
pub(crate) fn on_no_face(lang: Lang, l: &Load, f: &NumberFormat) -> String {
    match l {
        Load::Rotation {
            point, direction, ..
        } => format!(
            "{}, {}",
            triple(f, Q::Length, *point),
            triple(f, Q::Real, *direction)
        ),
        // A component of a network stands on no body.
        Load::Form(own) if own.of.faces == FacesNeeded::None => String::new(),
        _ if l.is_on_sheet_line() => tr(lang, "ana_rep_typed_line").to_owned(),
        _ if matches!(l.faces(), FacesNeeded::None | FacesNeeded::Bodies) => {
            tr(lang, "ana_rep_body").to_owned()
        }
        _ => String::new(),
    }
}

/// Where a size region is.
fn region(lang: Lang, r: &Region, f: &NumberFormat) -> String {
    let round = |radius| format!("R {}", f.result(Q::Length, radius));
    let (key, at) = match *r {
        Region::Ball { center, radius } => (
            "ana_region_ball",
            format!("{}, {}", triple(f, Q::Length, center), round(radius)),
        ),
        Region::Box {
            center,
            sides,
            turned,
        } => {
            let mut at = format!(
                "{}, {}",
                triple(f, Q::Length, center),
                triple(f, Q::Length, sides)
            );
            if turned != [0.0; 3] {
                at += &format!(", {}", triple(f, Q::Angle, turned));
            }
            ("ana_region_box", at)
        }
        Region::Body { beyond, .. } => {
            let at = match beyond > 0.0 {
                true => format!("+{}", f.result(Q::Length, beyond)),
                false => return tr(lang, "ana_region_body").to_owned(),
            };
            ("ana_region_body", at)
        }
        Region::Cylinder { ends, radius } => {
            let [from, to] = ends.map(|p| triple(f, Q::Length, p));
            (
                "ana_region_cylinder",
                format!("{from} ... {to}, {}", round(radius)),
            )
        }
    };
    format!("{}: {at}", tr(lang, key))
}

pub(crate) fn local_size(lang: Lang, s: &LocalSize, f: &NumberFormat) -> String {
    match s.joined {
        Some(Join::Together) => return tr(lang, "ana_join_together").to_owned(),
        Some(Join::Below(v)) => {
            return format!("{}: {}", tr(lang, "ana_join_below"), f.result(Q::Length, v));
        }
        Some(Join::Kept) => return tr(lang, "ana_join_kept").to_owned(),
        None => {}
    }
    if let Some(s) = s.swept {
        let count = s.count.map_or_else(
            || tr(lang, "f_ana_swept_by_size").to_owned(),
            |n| n.to_string(),
        );
        let ratio = f.result_number(Q::Real, s.ratio);
        return format!("{}: {count} (1:{ratio})", tr(lang, "ana_swept_layers"));
    }
    if let Some(r) = s.rings {
        let count = r.count.map(|n| format!(", {n} {}", tr(lang, "ana_rings")));
        let width = r.width.map(|w| format!(", {}", f.result(Q::Length, w)));
        return format!(
            "{}: {} {}{}{}",
            tr(lang, "ana_hole_rings"),
            r.around,
            tr(lang, "ana_rings_round"),
            count.unwrap_or_default(),
            width.unwrap_or_default(),
        );
    }
    if let Some(l) = &s.layers {
        let name = tr(lang, s.command());
        let first = f.result(Q::Length, l.first);
        let growth = f.result_number(Q::Real, l.growth);
        return format!("{name}: {} x {first} (1:{growth})", l.count);
    }
    if let Some(r) = &s.region {
        return format!("{}, {}", f.result(Q::Length, s.size), region(lang, r, f));
    }
    match s.divisions {
        Some(d) => {
            let ratio = f.result_number(Q::Real, d.ratio);
            format!("{}: {} (1:{ratio})", tr(lang, "ana_as_count"), d.count)
        }
        None => f.result(Q::Length, s.size),
    }
}

/// The finer settings that are not the usual ones: a text key and a value.
pub(crate) fn detail(lang: Lang, d: &MeshDetail, f: &NumberFormat) -> Vec<(&'static str, String)> {
    let all = [
        ("f_ana_min_size", d.min_size.map(|v| f.result(Q::Length, v))),
        ("f_ana_per_circle", d.per_circle.map(|n| n.to_string())),
        (
            "f_ana_growth",
            d.growth.map(|v| f.result_number(Q::Real, v)),
        ),
        ("f_ana_across", d.across.map(|n| n.to_string())),
        (
            "f_ana_leave_out",
            d.leave_out.map(|v| f.result(Q::Length, v)),
        ),
        (
            "f_ana_join_slivers",
            d.join_slivers.then(|| tr(lang, "ana_yes").to_owned()),
        ),
        (
            "f_ana_filling",
            (d.filling != Filling::Tetrahedra)
                .then(|| tr(lang, Filling::KEYS[d.filling as usize]).to_owned()),
        ),
        (
            "f_ana_in_any_case",
            d.in_any_case.then(|| tr(lang, "ana_yes").to_owned()),
        ),
        (
            "f_ana_close_gaps",
            d.close_gaps
                .filter(|_| d.in_any_case)
                .map(|v| f.result(Q::Length, v)),
        ),
    ];
    all.into_iter().filter_map(|(k, v)| Some((k, v?))).collect()
}
