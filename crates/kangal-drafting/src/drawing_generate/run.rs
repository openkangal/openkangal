// SPDX-License-Identifier: AGPL-3.0-or-later
//! One run of Generate Dimensions: which view takes which dimension, what is
//! given only once, and why the rest is left out.

use super::matching::{edges, match_view};
use super::spans::{self, Span};
use super::steps::{self, Steps};
use super::{datum, DesignDim, DesignKind, Ground, Layout, Sort};
use crate::drawing::{ItemId, View};
use crate::drawing_dim::{self as dd, DimKind, Dimension, GeomRef, StoredTolerance};
use glam::DVec2;

/// Why a design dimension is not on the drawing as it stands in the model.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Why {
    /// Another one gives the same step, or counts it.
    Given,
    /// Nothing drawn stands for its zero, and it is the face the lengths
    /// from that zero are measured from instead.
    Start,
    /// Nothing drawn stands for one of its ends.
    NoEdge,
    /// Its edges are hidden in every view.
    Hidden,
    /// No view shows it true size.
    NotShown,
    /// It is there, measured from another face: without its tolerance, which
    /// holds only from its own zero.
    Tolerance,
    /// It only holds the sketch (`DesignDim::holds`).
    Holds,
    /// There is no free place for it on the sheet.
    NoRoom,
}

impl Why {
    pub const ALL: [Why; 8] = [
        Why::Given,
        Why::Start,
        Why::NoEdge,
        Why::Hidden,
        Why::NotShown,
        Why::Tolerance,
        Why::Holds,
        Why::NoRoom,
    ];

    /// The text that says it.
    pub fn key(self) -> &'static str {
        match self {
            Why::Given => "drw_gen_given",
            Why::Start => "drw_gen_start",
            Why::NoEdge => "drw_gen_no_edge",
            Why::Hidden => "drw_gen_hidden",
            Why::NotShown => "drw_gen_not_shown",
            Why::Tolerance => "drw_gen_tolerance",
            Why::Holds => "drw_gen_holds",
            Why::NoRoom => "drw_gen_no_room",
        }
    }

    /// Told with a number before the names.
    pub fn is_counted(self) -> bool {
        matches!(self, Why::Holds | Why::NoRoom)
    }
}

/// What a run makes, by view, each with id 0 and its name set; and the names
/// of what it leaves out.
#[derive(Clone, Debug, Default)]
pub struct Generated {
    pub made: Vec<(ItemId, Dimension)>,
    pub left: Vec<(String, Why)>,
}

/// A dimension found in the view with this index.
struct Found {
    view: usize,
    dim: Dimension,
    /// The edges it stands for, at each of its places.
    places: Vec<Vec<GeomRef>>,
    /// Measured from another face than the model's zero.
    moved: bool,
}

/// What a run is to make beside the design dimensions given to it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Wanted {
    /// On hidden edges too, where no edge in sight stands for one.
    pub hidden: bool,
    /// The overall sizes that none of them gives.
    pub overall: bool,
    pub spacing: dd::Spacing,
}

/// The dimensions `designs` (of the source of the views) generate in
/// `views`, each in the first view that shows it and placed around it, on
/// edges in sight before hidden ones; those named in `done` skipped, and
/// equal rounds another one counts already (the four holes of a `4x Ø9`, the
/// two journals of a `2x Ø25` need no dimension each), and lengths another
/// one gives, in whichever view. A length whose zero is not drawn is measured
/// from the nearest face that is (`datum`). `ground`: what they keep clear
/// of; it holds what was made afterwards.
pub fn generate<'a>(
    views: impl IntoIterator<Item = &'a View>,
    designs: &[DesignDim],
    done: &[String],
    wanted: Wanted,
    ground: &mut Ground,
) -> Generated {
    let hidden = wanted.hidden;
    let views: Vec<&View> = views.into_iter().collect();
    let all: Vec<Vec<(GeomRef, bool)>> = views.iter().map(|v| edges(v)).collect();
    let seen: Vec<Vec<(GeomRef, bool)>> = all
        .iter()
        .map(|list| list.iter().filter(|e| e.1).cloned().collect())
        .collect();
    // The rounds dimensions stand for, by view: also those of earlier runs.
    let mut counted: Vec<(usize, DimKind, Vec<GeomRef>)> = Vec::new();
    let mut steps = Steps::default();
    for dim in designs.iter().filter(|d| d.kind.sort() == Sort::Round) {
        let by = |v: &View| {
            let mut all = v.dimensions.iter();
            all.any(|d| d.generated.as_ref() == Some(&dim.name))
        };
        let Some(i) = views.iter().position(|v| by(v)) else {
            continue;
        };
        if let Some((d, places)) = match_view(views[i], &all[i], dim) {
            let place = steps::place_of(views[i], &all[i], dim, &d);
            steps.given(i, place, dim, None);
            counted.extend(places.into_iter().map(|refs| (i, d.kind, refs)));
        }
    }
    let strict = |edges: &[Vec<(GeomRef, bool)>], dim: &DesignDim| {
        views.iter().enumerate().find_map(|(view, v)| {
            let (dim, places) = match_view(v, &edges[view], dim)?;
            Some(Found {
                view,
                dim,
                places,
                moved: false,
            })
        })
    };
    let loose = |edges: &[Vec<(GeomRef, bool)>], dim: &DesignDim| {
        let mut why = Why::NotShown;
        for (view, v) in views.iter().enumerate() {
            match datum::find(v, [&seen[view], &edges[view]], dim, designs) {
                Ok((dim, moved)) => {
                    return Ok(Found {
                        view,
                        dim,
                        places: Vec::new(),
                        moved,
                    })
                }
                Err(w) if why == Why::Start || w == Why::NotShown => {}
                Err(w) => why = w,
            }
        }
        Err(why)
    };
    let find = |dim: &DesignDim| {
        if let Some(found) = strict(&seen, dim) {
            return Ok(found);
        }
        let behind = strict(&all, dim);
        if let Some(found) = behind {
            return if hidden { Ok(found) } else { Err(Why::Hidden) };
        }
        loose(&seen, dim).or_else(|why| if hidden { loose(&all, dim) } else { Err(why) })
    };
    let mut out = Generated::default();
    // What the lengths there are run between, and which made it.
    let mut given: Vec<(Span, Option<usize>)> = (views.iter())
        .flat_map(|v| v.dimensions.iter().filter_map(|d| Span::of(v, d)))
        .map(|s| (s, None))
        .collect();
    for dim in designs {
        let made = |d: &(ItemId, Dimension)| d.1.generated.as_ref() == Some(&dim.name);
        // Several instances of a part have the same names: the first that a
        // view shows is taken.
        let settled = |(n, why): &(String, Why)| {
            *n == dim.name && matches!(why, Why::Given | Why::Start | Why::Tolerance)
        };
        if done.contains(&dim.name) || out.made.iter().any(made) || out.left.iter().any(settled) {
            continue;
        }
        out.left.retain(|(n, _)| *n != dim.name);
        let Found {
            view: i,
            dim: mut d,
            places,
            moved,
        } = match find(dim) {
            Ok(found) => found,
            Err(why) => {
                out.left.push((dim.name.clone(), why));
                continue;
            }
        };
        let v = views[i];
        let already = counted
            .iter()
            .any(|(at, kind, refs)| (*at, *kind, refs) == (i, d.kind, &d.refs));
        let length = matches!(dim.kind, DesignKind::Distance { .. });
        // The same edges, or the same two levels, dimensioned already.
        let here = out.made.iter().filter(|(id, _)| *id == v.id);
        let twice = v
            .dimensions
            .iter()
            .chain(here.map(|(_, d)| d))
            .any(|o| (o.kind == d.kind && o.refs == d.refs) || (length && same_levels(o, &d)));
        if already || twice {
            out.left.push((dim.name.clone(), Why::Given));
            continue;
        }
        // The same levels in another view, or by another kind of length.
        let span = (dim.kind.sort() == Sort::Length).then(|| Span::of(v, &d));
        let span = span.flatten();
        let same = |s: &Span| given.iter().find(|(g, _)| g.same(s));
        if let Some((_, by)) = span.as_ref().and_then(same) {
            // Its tolerance is not lost with it.
            let by = by.map(|i| &mut out.made[i].1);
            if let Some(by) = by.filter(|b| b.tolerance == StoredTolerance::None && !moved) {
                by.tolerance = dim.tolerance.clone();
            }
            out.left.push((dim.name.clone(), Why::Given));
            continue;
        }
        let place = steps::place_of(v, &all[i], dim, &d);
        if let Some((first, count)) = steps.given(i, place, dim, Some(out.made.len())) {
            if let Some(first) = first.filter(|_| count > 1) {
                out.made[first].1.prefix = format!("{count}x {}", d.prefix);
            }
            out.left.push((dim.name.clone(), Why::Given));
            continue;
        }
        if dim.kind.sort() == Sort::Round {
            counted.extend(places.into_iter().map(|refs| (i, d.kind, refs)));
        }
        d.generated = Some(dim.name.clone());
        if moved && dim.tolerance != StoredTolerance::None {
            out.left.push((dim.name.clone(), Why::Tolerance));
        } else {
            d.tolerance = dim.tolerance.clone();
        }
        given.extend(Span::of(v, &d).map(|s| (s, Some(out.made.len()))));
        out.made.push((v.id, d));
    }
    if wanted.overall {
        overall(&views, designs, done, &given, &mut out);
    }
    place(&views, &mut out, wanted.spacing, ground);
    out
}

/// Adds the sizes over all that nothing gives.
fn overall(
    views: &[&View],
    designs: &[DesignDim],
    done: &[String],
    given: &[(Span, Option<usize>)],
    out: &mut Generated,
) {
    let there: Vec<&DesignDim> = (designs.iter())
        .filter(|x| {
            let made = |d: &(ItemId, Dimension)| d.1.generated.as_ref() == Some(&x.name);
            done.contains(&x.name) || out.made.iter().any(made)
        })
        .collect();
    let given: Vec<Span> = given.iter().map(|g| g.0).collect();
    for (i, name, dim) in spans::overall(views, &given, &there) {
        if done.contains(&name) {
            continue;
        }
        match dim {
            Some(mut d) => {
                d.generated = Some(name);
                out.made.push((views[i].id, d));
            }
            None => out.left.push((name, Why::NoEdge)),
        }
    }
}

/// Puts what is made around its views: the lengths first, the short ones
/// inside, then the rest. What finds no place is not made.
fn place(views: &[&View], out: &mut Generated, spacing: dd::Spacing, ground: &mut Ground) {
    let mut fits = vec![true; out.made.len()];
    for v in views {
        let Some(mut layout) = Layout::of(v, spacing) else {
            continue;
        };
        let mut own: Vec<usize> = (0..out.made.len())
            .filter(|&i| out.made[i].0 == v.id)
            .collect();
        let long = |i: usize| {
            let d = &out.made[i].1;
            let length = d.linear_frame().is_some();
            (!length, d.measured().unwrap_or(0.0))
        };
        own.sort_by(|&a, &b| {
            let (a, b) = (long(a), long(b));
            a.0.cmp(&b.0).then(a.1.total_cmp(&b.1))
        });
        for i in own {
            fits[i] = layout.place(ground, &mut out.made[i].1);
        }
    }
    let mut each = fits.iter();
    let left = &mut out.left;
    out.made.retain(|(_, d)| {
        let fits = each.next().is_none_or(|f| *f);
        if !fits {
            left.push((d.generated.clone().unwrap_or_default(), Why::NoRoom));
        }
        fits
    });
}

/// Do two lengths run between the same two levels, the same way? A diameter
/// is no length.
fn same_levels(a: &Dimension, b: &Dimension) -> bool {
    if [a, b].iter().any(|d| d.prefix.ends_with('Ø')) {
        return false;
    }
    let span = |(p, q, _): (DVec2, DVec2, DVec2), dir: DVec2| {
        let (s, t) = (p.dot(dir), q.dot(dir));
        (s.min(t), s.max(t))
    };
    let (Some(fa), Some(fb)) = (a.linear_frame(), b.linear_frame()) else {
        return false;
    };
    let dir = fa.2;
    let (sa, sb) = (span(fa, dir), span(fb, dir));
    let tol = 1e-5 * (1.0 + sa.0.abs().max(sa.1.abs()));
    dir.perp_dot(fb.2).abs() < 1e-6 && (sa.0 - sb.0).abs() <= tol && (sa.1 - sb.1).abs() <= tol
}
