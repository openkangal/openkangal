// SPDX-License-Identifier: AGPL-3.0-or-later
//! The solids of a frame: each bar swept over its line, longer than needed, and cut
//! at both ends; each plate.

use super::corner::{ends, End};
use super::lines::{layout, named, Bar, Layout};
use super::plates::{self, grown, named_faces};
use super::Frame;
use crate::body::{self, Body, Detail, Failure, Word};
use crate::build::Build;
use crate::defeature::lumps_body;
use crate::doc::{Document, FeatureId};
use crate::naming::{FaceName, Role};
use crate::operations::BodyOf;
use crate::pieces::{self, Found};
use crate::sketch::ElementId;
use glam::DVec3;
use kangal_kernel::boolean::split::{plane_cutter, Keep};
use kangal_kernel::boolean::Operation;
use kangal_kernel::defeature::remove_lumps;
use kangal_kernel::geom::Plane;
use kangal_kernel::prism::checked;
use kangal_kernel::profile::Region;
use kangal_kernel::recent;

/// All bars and plates, and what is to be told.
#[derive(Clone, Debug)]
pub struct Made {
    /// Known by the keys of the bars and plates.
    pub found: Vec<Found>,
    pub layout: Layout,
    pub note: Option<Failure>,
}

/// `region` swept over `bar`, from `before` its beginning to `after` its end.
fn swept(
    bar: &Bar,
    region: &Region,
    [before, after]: [f64; 2],
    me: FeatureId,
) -> Result<Body, Failure> {
    let plane = Plane {
        origin: bar.ends[0] - bar.u * bar.cut.origin.x - bar.v * bar.cut.origin.y,
        x: bar.u,
        y: bar.v,
    };
    let words = || Failure {
        key: "err_frame_short",
        detail: named(&[bar]),
    };
    let to = bar.length() + after;
    let made = checked(
        &plane,
        std::slice::from_ref(region),
        -before,
        to,
        plane.normal(),
    );
    let (solid, tags) = made.map_err(|_| words())?;
    let side = |curve: usize| bar.cut.names.get(curve).copied().unwrap_or(ElementId(0));
    Ok(named_faces(solid, &tags, me, side))
}

/// `bar` from node to node without any cut: what a study of the frame sees.
pub fn plain(bar: &Bar) -> Result<Body, Failure> {
    swept(bar, &bar.cut.region, [0.0; 2], FeatureId(0))
}

fn cut_bar(
    doc: &Document,
    layout: &Layout,
    at: usize,
    cuts: &[End; 2],
    gap: f64,
    me: FeatureId,
) -> Result<Body, Failure> {
    let bar = &layout.bars[at];
    let short = || Failure {
        key: "err_frame_short",
        detail: named(&[bar]),
    };
    if bar.length() + cuts[0].past + cuts[1].past <= 1e-6 {
        return Err(short());
    }
    let mut out = swept(bar, &bar.cut.region, [cuts[0].past, cuts[1].past], me)?;
    for (role, end) in [Role::StartCap, Role::EndCap].into_iter().zip(cuts) {
        for ([p, normal], k) in end.planes.iter().zip(1..) {
            let sheet = plane_cutter(*p, *normal, &out.solid).ok_or("err_cut_failed")?;
            let names = sheet.faces.iter();
            let names = names
                .map(|_| FaceName::new(me, role, ElementId(k), 0))
                .collect();
            let sheet = Body::new(sheet, names);
            out = pieces::side(&out, &sheet, Keep::Front)?.ok_or_else(short)?;
        }
    }
    for (e, end) in cuts.iter().enumerate() {
        for &o in &end.copes {
            let other = &layout.bars[o];
            let node = layout.nodes[bar.nodes[e]];
            let sin = bar.along().cross(other.along()).length();
            // Far enough past the bar to both sides of the node.
            let reach = (2.0 * bar.cut.radius() + other.cut.radius() + gap) / sin + 10.0;
            let place = (node - other.ends[0]).dot(other.along());
            let whole = [reach - place, place + reach - other.length()];
            let filled = grown(&other.cut.region.outer, gap)?;
            let mut tool = swept(other, &filled, whole, me)?;
            let role = [Role::StartCap, Role::EndCap][e];
            for (name, k) in tool.faces.iter_mut().zip(100..) {
                *name = FaceName::new(me, role, ElementId(k), 0);
            }
            out = body::combine(doc, Operation::Subtract, &out, &tool)?.ok_or_else(short)?;
        }
    }
    far_lump(out, bar)
}

/// A cope may leave a sliver behind the bar it goes round: the piece that reaches
/// to the middle of the bar stays.
fn far_lump(body: Body, bar: &Bar) -> Result<Body, Failure> {
    if body.solid.lumps.len() < 2 {
        return Ok(body);
    }
    let middle = 0.5 * (bar.ends[0] + bar.ends[1]);
    let along = bar.along();
    let solid = &body.solid;
    let holds = |shell: usize| {
        let faces = solid.shells[shell].faces.iter();
        let edges = faces.flat_map(|f| solid.faces[*f].loops.iter().flatten());
        let points = edges.flat_map(|c| {
            let e = &solid.edges[c.edge];
            [e.eval(e.t0), e.eval(e.t1)]
        });
        let (low, high) = points
            .map(|p| (p - middle).dot(along))
            .fold((f64::MAX, f64::MIN), |r, x| (r.0.min(x), r.1.max(x)));
        low <= 0.0 && high >= 0.0
    };
    let mut kept = solid.lumps.iter().filter(|l| holds(l.shells[0]));
    let (Some(one), None) = (kept.next(), kept.next()) else {
        return Err(Failure {
            key: "err_frame_short",
            detail: named(&[bar]),
        });
    };
    let face = solid.shells[one.shells[0]].faces[0];
    let made = remove_lumps(solid, &[], &[face]).map_err(|_| Failure::from("err_cut_failed"))?;
    Ok(lumps_body(&body, made))
}

fn note(layout: &Layout, stepped: bool) -> Option<Failure> {
    let words = |key, detail| Some(Failure { key, detail });
    if let Some([a, b]) = layout.crossing() {
        let both = named(&[&layout.bars[a], &layout.bars[b]]);
        return words("warn_frame_crossing", both);
    }
    if stepped {
        return words("warn_frame_step", None);
    }
    let curved = layout.curved;
    let bent = || Some(Detail(vec![Word::Raw(curved.to_string())]));
    (curved > 0).then(|| words("warn_frame_curved", bent()))?
}

/// Every bar and every plate.
pub fn every(
    doc: &Document,
    built: &Build,
    data: &Frame,
    feature: Option<FeatureId>,
    input: Option<&Body>,
    body_of: BodyOf,
) -> Result<Made, Failure> {
    let layout = layout(doc, built, data, feature, input, body_of)?;
    of_layout(doc, data, layout, feature.unwrap_or(FeatureId(0)))
}

pub(super) fn of_layout(
    doc: &Document,
    data: &Frame,
    layout: Layout,
    me: FeatureId,
) -> Result<Made, Failure> {
    // The features it comes from are not in what is kept, their lines are.
    let known = (
        me,
        &layout,
        data.two,
        data.more,
        &data.corners,
        data.gap,
        data.flat,
        &data.plates,
    );
    recent::run("frame", &[], &known, || {
        let (cuts, stepped) = ends(data, &layout)?;
        let mut found = Vec::with_capacity(layout.bars.len() + data.plates.len());
        for (at, bar) in layout.bars.iter().enumerate() {
            if kangal_kernel::interrupt::stopped() {
                break;
            }
            found.push(Found {
                behind: bar.key.clone(),
                body: cut_bar(doc, &layout, at, &cuts[at], data.gap, me)?,
            });
        }
        for plate in &data.plates {
            found.push(Found {
                behind: plate.key(),
                body: plates::body(data, &layout, plate, me)?,
            });
        }
        Ok(Made {
            found,
            note: note(&layout, stepped),
            layout: layout.clone(),
        })
    })
}

/// The key of the bar the body of the frame keeps: the chosen one, else the first.
pub fn own_key(data: &Frame, found: &[Found]) -> Option<Vec<u32>> {
    match data.own.is_empty() {
        true => found.first().map(|f| f.behind.clone()),
        false => Some(data.own.clone()),
    }
}

/// The solid the body of the frame gets. Bars without a body are told in `note`.
pub fn tool(
    doc: &Document,
    built: &Build,
    data: &Frame,
    feature: Option<FeatureId>,
    input: Option<&Body>,
    body_of: BodyOf,
    note: &mut Option<Failure>,
) -> Result<Body, Failure> {
    let made = every(doc, built, data, feature, input, body_of)?;
    let own = own_key(data, &made.found).ok_or("err_frame_no_line")?;
    let loose = (made.found.iter())
        .filter(|f| f.behind != own && !data.bodies.contains(&f.behind))
        .count();
    *note = match loose {
        0 => made.note,
        n => Some(Failure {
            key: "warn_frame_loose",
            detail: Some(Detail(vec![Word::Raw(n.to_string())])),
        }),
    };
    let mine = made.found.into_iter().find(|f| f.behind == own);
    Ok(mine.ok_or("err_frame_own_gone")?.body)
}

/// Where a point of the frame lies along a bar and in its section.
pub(super) fn local(bar: &Bar, p: DVec3) -> DVec3 {
    let d = p - bar.ends[0];
    DVec3::new(d.dot(bar.u), d.dot(bar.v), d.dot(bar.along()))
}
