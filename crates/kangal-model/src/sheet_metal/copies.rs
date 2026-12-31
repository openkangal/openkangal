// SPDX-License-Identifier: AGPL-3.0-or-later
//! Patterns and mirrors as steps of a sheet (docs/design/
//! sheetmetal-steps.md): copies of cutouts, and the other half of a sheet.

use super::{is_sheet, kernel_failure, parameters, sheet_at, sheet_of, Sheet};
use crate::body::{Detail, Failure, Word};
use crate::build::Build;
use crate::doc::{Document, FeatureId, FeatureKind, Mirror};
use crate::pattern::{self, CopyAt};
use crate::transformation::{self, Geometry};
use glam::DVec3;
use kangal_kernel::sheet::{self as ks, CutCopy};

/// Is it copied as a record of the sheet: a cutout or a stamp?
pub fn is_copied(kind: &FeatureKind) -> bool {
    matches!(kind, FeatureKind::SmCutout(_) | FeatureKind::SmStamp(_))
}

/// Does the kind copy cutouts and stamps and nothing else?
pub fn is_cut_pattern(doc: &Document, kind: &FeatureKind) -> bool {
    let objects = kind.pattern_objects();
    let cut = |id: &FeatureId| {
        let f = doc.feature(*id);
        f.is_some_and(|f| is_copied(&f.kind))
    };
    kind.is_pattern() && !objects.is_empty() && objects.iter().all(cut)
}

/// Is it a mirror that makes the other half of a sheet?
pub(super) fn is_half(kind: &FeatureKind) -> bool {
    matches!(kind, FeatureKind::Mirror(m) if m.sheet && m.objects.is_empty())
}

/// Is it a step of a sheet: a sheet metal feature, copies of cutouts, or a
/// mirror of the sheet?
pub fn is_step(doc: &Document, kind: &FeatureKind) -> bool {
    is_sheet(kind) || is_half(kind) || is_cut_pattern(doc, kind)
}

/// The tag of the cuts that the cutout `id` made.
fn tag_of(sheet: &Sheet, id: FeatureId) -> Option<usize> {
    let own = |names: &super::CutNames| {
        let first = names.first();
        first.is_some_and(|n| n.feature == id && n.instance.is_none())
    };
    sheet.names.cuts.iter().position(own)
}

/// The tags of the stamps that the feature `id` made.
fn stamps_of(sheet: &Sheet, id: FeatureId) -> Vec<usize> {
    let all = sheet.names.stamps.iter().enumerate();
    all.filter(|(_, n)| n.feature == id && n.instance.is_none())
        .map(|(tag, _)| tag)
        .collect()
}

/// The middle of the first of the cutouts or stamps that `kind` copies.
fn centre(sheet: &Sheet, kind: &FeatureKind) -> Option<DVec3> {
    let mut objects = kind.pattern_objects().iter();
    objects.find_map(|id| match stamps_of(sheet, *id).first() {
        Some(tag) => ks::stamp_middle(&sheet.part, *tag),
        None => ks::cut_middle(&sheet.part, tag_of(sheet, *id)?),
    })
}

fn copies(
    doc: &Document,
    built: &Build,
    before: &Sheet,
    id: Option<FeatureId>,
    kind: &FeatureKind,
) -> Result<Vec<CopyAt>, Failure> {
    let at = centre(before, kind);
    Ok(pattern::copies(
        doc,
        built,
        Some(&before.body),
        id,
        kind,
        at,
    )?)
}

/// The sheet with the copies of the cutouts and stamps that `kind` lists.
pub(super) fn copied(
    doc: &Document,
    built: &Build,
    before: &Sheet,
    id: FeatureId,
    kind: &FeatureKind,
) -> Result<Sheet, Failure> {
    let keeps = match kind {
        FeatureKind::RectPattern(p) => p.keep_specs,
        FeatureKind::CircPattern(p) => p.keep_specs,
        FeatureKind::UserPattern(p) => p.keep_specs,
        _ => false,
    };
    if keeps {
        return Err("err_sm_pattern_specs".into());
    }
    if kind.copy_rules().is_some_and(|r| !r.sizes.is_empty()) {
        return Err("err_sm_pattern_sizes".into());
    }
    let all = copies(doc, built, before, Some(id), kind)?;
    let mut names = before.names.clone();
    let mut part = before.part.clone();
    let mut solid = before.body.solid.clone();
    let mut left = std::collections::BTreeSet::new();
    for object in kind.pattern_objects() {
        let stamps = stamps_of(before, *object);
        for source in &stamps {
            let mut places = Vec::with_capacity(all.len());
            for copy in &all {
                places.push(CutCopy {
                    motion: copy.transform,
                    tag: names.stamps.len(),
                });
                let own = before.names.stamps[*source];
                names.stamps.push(own.copied(id, copy.number));
            }
            let made = ks::copy_stamps(&part, *source, &places).map_err(kernel_failure)?;
            (part, solid) = (made.0, made.1);
            left.extend(made.2.into_iter().map(|k| all[k].number));
        }
        if !stamps.is_empty() {
            continue;
        }
        let tag = tag_of(before, *object).ok_or("err_sm_cutout_not_made")?;
        let over = doc.feature(*object).is_some_and(|f| match &f.kind {
            FeatureKind::SmCutout(x) => x.over_bends || x.flat.is_some(),
            _ => false,
        });
        let mut places = Vec::with_capacity(all.len());
        for copy in &all {
            places.push(CutCopy {
                motion: copy.transform,
                tag: names.cuts.len(),
            });
            let own = &before.names.cuts[tag];
            let own = own.iter().map(|n| n.copied(id, copy.number)).collect();
            names.cuts.push(own);
        }
        let made = ks::copy_cuts(&part, tag, &places, over).map_err(kernel_failure)?;
        (part, solid) = (made.0, made.1);
        left.extend(made.2.into_iter().map(|k| all[k].number));
    }
    let mut sheet = sheet_of(part, names, id, solid);
    if !left.is_empty() {
        let numbers: Vec<String> = left.iter().map(u32::to_string).collect();
        sheet.note = Some(Failure {
            key: "warn_sm_copies_left",
            detail: Some(Detail(vec![Word::Raw(format!(
                "{} / {}: {}",
                left.len(),
                all.len(),
                numbers.join(", ")
            ))])),
        });
    }
    Ok(sheet)
}

/// The sheet with its image in the mirroring plane.
pub(super) fn mirrored(
    doc: &Document,
    built: &Build,
    before: &Sheet,
    id: FeatureId,
    m: &Mirror,
) -> Result<Sheet, Failure> {
    let input = Some(&before.body);
    let element = transformation::resolve(doc, built, input, Some(id), &m.element)?;
    let Geometry::Plane(plane) = element else {
        return Err("err_ref_not_plane".into());
    };
    let names = &before.names;
    let tags = [names.cuts.len(), names.stamps.len(), names.marks.len()];
    let made =
        ks::mirror_sheet(&before.part, &plane, tags, names.edges.len()).map_err(kernel_failure)?;
    let names = names.mirrored(id, &made);
    Ok(sheet_of(made.part, names, id, made.solid))
}

/// The middle of what the cut pattern `kind` copies, as its dialog shows it.
pub fn cut_centre(
    doc: &Document,
    built: &Build,
    kind: &FeatureKind,
    editing: Option<FeatureId>,
) -> Option<DVec3> {
    centre(&sheet_before(doc, built, editing)?, kind)
}

/// The sheet that `editing` works on, or a feature about to be made.
pub(super) fn sheet_before(
    doc: &Document,
    built: &Build,
    editing: Option<FeatureId>,
) -> Option<Sheet> {
    parameters(doc).ok()?;
    let body = match editing {
        Some(id) => doc.body_of(id)?,
        None => doc.in_work_body()?,
    };
    let members = doc.members(body);
    let upto = members.iter().take_while(|id| Some(**id) != editing);
    let step = |id: &&FeatureId| {
        let f = doc.feature(**id);
        // Of a feature about to be made: what is built before it.
        let there = editing.is_some() || built.members.iter().any(|m| m.0 == **id);
        there && f.is_some_and(|f| !f.deactivated && is_step(doc, &f.kind))
    };
    let last = upto.filter(step).last()?;
    sheet_at(doc, built, *last).ok()
}

/// Is the solid of a body in work a sheet that a mirror can double?
pub fn is_sheet_body(doc: &Document, built: &Build, editing: Option<FeatureId>) -> bool {
    let Some(body) = (match editing {
        Some(id) => doc.body_of(id),
        None => doc.in_work_body(),
    }) else {
        return false;
    };
    let members = doc.members(body);
    let upto = members.iter().take_while(|id| Some(**id) != editing);
    let solid = |id: &&FeatureId| {
        let f = doc.feature(**id);
        let there = editing.is_some() || built.members.iter().any(|m| m.0 == **id);
        there && f.is_some_and(|f| !f.deactivated && f.kind.is_solid_feature())
    };
    let steps: Vec<&FeatureId> = upto.filter(solid).collect();
    let step = |id: &&FeatureId| doc.feature(**id).is_some_and(|f| is_step(doc, &f.kind));
    !steps.is_empty() && steps.iter().all(step)
}
