// SPDX-License-Identifier: AGPL-3.0-or-later
//! The update: every feature in update order, from the cache or run again
//! (docs/design/features.md §14).

use super::apply::{apply, input_failure, slot_of, thread_copies, update_support};
use super::bound;
use super::combine::combine_bodies;
use super::interrupted::Walk;
use super::sketch_place::unsolved_failure;
use super::{negative_body, place, BodyState, Build, Form, Shape, ShapeData};
use crate::body::{Body, Failure};
use crate::doc::{Document, FeatureId, FeatureKind};
use crate::sketch_positioning::placed;
use crate::timings::{FeatureTime, Stopwatch};
use crate::update::{definition_key, missing_key, Key, KeyHasher, Step, UpdateCache};
use kangal_kernel::brep::Solid;
use kangal_kernel::tess;
use std::collections::HashMap;
use std::sync::Arc;

/// [`build_cached`](super::build_cached) of a document that holds only what is applied.
pub(super) fn build_in(
    given: &Document,
    cache: &mut UpdateCache,
    full: &Document,
    failed_before: &[FeatureId],
) -> Build {
    if let Some(out) = walk(given, cache, full, failed_before) {
        return out;
    }
    // A feature that ran reads a texture taken from a file without its
    // expression: once more, making those.
    cache.bind(true);
    let out = walk(given, cache, full, failed_before);
    cache.bind(false);
    out.unwrap_or_default()
}

/// The pieces of the Split `me`, when it keeps them all; the bars of a Frame.
fn every_piece(
    doc: &Document,
    out: &Build,
    bodies: &[BodyState],
    maker: &FeatureKind,
    me: FeatureId,
    input: Option<&Body>,
) -> Option<Vec<crate::pieces::Found>> {
    let geometry = |feature: FeatureId| {
        let home = out.home(feature);
        let at = bodies.iter().find(|b| b.0 == home);
        at.and_then(|b| b.1.clone())
    };
    match maker {
        FeatureKind::Split(split) => {
            let cut = || crate::pieces::cut_all(doc, out, split, Some(me), input, &geometry);
            split.all.then(cut)?.ok()
        }
        FeatureKind::Frame(frame) => {
            let made = crate::frame::every(doc, out, frame, Some(me), input, &geometry);
            made.ok().map(|made| made.found)
        }
        _ => None,
    }
}

/// The core beside the cavity that the Mould Halves `me` made.
fn core(
    doc: &Document,
    out: &Build,
    bodies: &[BodyState],
    mould: &crate::mould_halves::MouldHalves,
    me: FeatureId,
) -> Option<Vec<crate::pieces::Found>> {
    let geometry = |feature: FeatureId| {
        let home = out.home(feature);
        let at = bodies.iter().find(|b| b.0 == home);
        at.and_then(|b| b.1.clone())
    };
    crate::mould_halves::found(doc, out, mould, me, &geometry)
}

/// One walk through the features; `None` when one of them needs an
/// expression that was left out of a file.
fn walk(
    given: &Document,
    cache: &mut UpdateCache,
    full: &Document,
    failed_before: &[FeatureId],
) -> Option<Build> {
    cache.begin();
    let mut out = Build::default();
    // The update stops at a failure (as is usual): the features that failed
    // with no result, and the bodies they stopped. A feature in a stopped body,
    // or reading a failed or not updated feature or a stopped body, is not
    // updated. What does not read them (another body, a geometrical set on the
    // planes) still updates.
    let mut walk = Walk::new(failed_before);
    // Where the features left out for a broken formula stood: their body
    // and their place in the list.
    let failed_at: Vec<(FeatureId, usize)> = failed_before
        .iter()
        .filter_map(|&g| Some((full.body_of(g)?, full.index(g)?)))
        .collect();
    // The solid of every body so far, and the key of that state.
    let mut bodies: Vec<BodyState> = Vec::new();
    let mut states: Vec<Key> = Vec::new();
    // The key of every feature updated so far.
    let mut keys: HashMap<FeatureId, Key> = HashMap::new();
    let order = given.order();
    // The document with the sketches whose linked elements the update
    // moved (sketch-projection.md): what follows a sketch reads its
    // geometry as it is now. Made only when one moves.
    let mut patched: Option<Document> = None;
    // The time of every feature (diagnostics.md): the one being updated,
    // its stopwatch and the cache's run count when it started.
    let clock = Stopwatch::start();
    let mut timing: Option<(FeatureId, Stopwatch, u64)> = None;
    let mut times: Vec<FeatureTime> = Vec::with_capacity(order.order.len());
    let mut close = |timing: &mut Option<(FeatureId, Stopwatch, u64)>, runs: u64| {
        if let Some((feature, watch, before)) = timing.take() {
            times.push(FeatureTime {
                feature,
                ms: watch.ms(),
                ran: runs > before,
                last_ms: None,
            });
        }
    };
    // The front end's progress dialog (long-operations.md): the feature
    // being updated, and a stop asked for at a feature boundary.
    crate::progress::begin_update(&full.state.name, order.order.len());
    for (at, &id) in order.order.iter().enumerate() {
        if bound::lacked(given, &out, cache, timing.as_ref().map(|t| (t.0, t.2))) {
            return None;
        }
        close(&mut timing, cache.runs());
        timing = Some((id, Stopwatch::start(), cache.runs()));
        let doc: &Document = patched.as_ref().unwrap_or(given);
        let mut moved: Option<Arc<crate::sketch::Sketch>> = None;
        let Some(f) = doc.feature(id) else { continue };
        // After a stop, what was made before is still taken from the cache.
        if !crate::progress::feature(at, &f.name) {
            cache.stop();
        }
        let definition = definition_key(f);
        match &f.kind {
            FeatureKind::Body => {
                keys.insert(f.id, definition);
                bodies.push((f.id, None));
                states.push(definition);
                continue;
            }
            // A kept measure reads the final model after the walk.
            FeatureKind::Plane(_)
            | FeatureKind::GeometricalSet(_)
            | FeatureKind::AxisSystems
            | FeatureKind::SheetMetalParameters(_)
            | FeatureKind::Measure(_)
            | FeatureKind::SurfaceCheck(_) => {
                keys.insert(f.id, definition);
                continue;
            }
            // A law read from curves changes with them, and says itself when
            // they give none.
            FeatureKind::Law(x) => {
                let mut h = KeyHasher::new("law");
                h.key(definition);
                for d in f.kind.depends_on() {
                    h.key(keys.get(&d).copied().unwrap_or_else(|| missing_key(d)));
                }
                keys.insert(
                    f.id,
                    if x.curves.is_some() {
                        h.finish()
                    } else {
                        definition
                    },
                );
                if x.curves.is_some() {
                    let body = |feature: FeatureId| {
                        let home = out.home(feature);
                        bodies
                            .iter()
                            .find(|b| b.0 == home)
                            .and_then(|b| b.1.clone())
                    };
                    let made = x.follow(doc, &out, &body).map(|_| ());
                    if let Err(e) = made {
                        out.fail(f.id, e);
                    }
                }
                continue;
            }
            _ => {}
        }
        let body_of = doc.body_of(f.id);
        let after_formula = body_of.is_some_and(|b| {
            let at = full.index(f.id);
            failed_at
                .iter()
                .any(|&(fb, i)| fb == b && at.is_some_and(|a| a > i))
        });
        let operated = f.kind.boolean().map(|(_, o)| o);
        // A piece takes what its maker made, whatever failed after it.
        let takes_result = matches!(f.kind, FeatureKind::Piece(_));
        let blocked = after_formula
            || body_of.is_some_and(|b| walk.stopped.contains(&b))
            || operated.is_some_and(|o| walk.stopped.contains(&o))
            || f.kind.depends_on().iter().any(|d| {
                walk.failed.contains(d)
                    || walk.stopped.contains(d)
                    || (walk.stopped.contains(&out.home(*d)) && !takes_result)
            });
        if blocked {
            if let Some(o) = operated {
                // Still shown in its target, as when it is made.
                out.absorbed.push((o, body_of.unwrap_or(f.id)));
            }
            walk.leave_out(&mut out, &mut keys, f.id, body_of);
            continue;
        }
        // A reference to a feature that is not there (deleted, deactivated)
        // is broken: the feature fails without running.
        // A sketch fails only for its support: a lost source of a linked
        // element breaks that element alone.
        // A dress-up whose every edge and face named a feature that is
        // gone says so (a Delete that kept it, features.md §15); one that
        // still has some runs on them and names the others (`body::Lost`).
        let objects = f.kind.dress_up_objects();
        let faces = f.kind.dress_up_faces();
        let all_lost = (!objects.is_empty()
            && objects
                .iter()
                .all(|o| o.features().iter().any(|&d| doc.feature(d).is_none())))
            || (!faces.is_empty() && faces.iter().all(|n| doc.feature(n.feature).is_none()));
        let listed = |d: FeatureId| {
            objects.iter().any(|o| o.features().contains(&d))
                || faces.iter().any(|n| n.feature == d)
        };
        let broken = match &f.kind {
            FeatureKind::Sketch(s) => doc.feature(s.support.feature()).is_none(),
            kind => {
                all_lost
                    || kind
                        .depends_on()
                        .iter()
                        .any(|&d| doc.feature(d).is_none() && !listed(d))
            }
        };
        let missing = || Step::Solid {
            tool: None,
            result: Err(Failure::from(if all_lost {
                "err_dress_up_edges_lost"
            } else {
                "err_ref_missing"
            })),
            note: None,
            placed: Vec::new(),
        };
        // Everything the feature reads: its references, as they are now
        // (their keys, and the state of the body that holds them here).
        let inputs = f.kind.depends_on();
        out.reads = super::locate::reads(doc, &out, &bodies, &inputs);
        let mut r = KeyHasher::new("reads");
        for d in inputs {
            r.key(keys.get(&d).copied().unwrap_or_else(|| missing_key(d)));
            let home = out.home(d);
            r.u64(home.0);
            if let Some(slot) = bodies.iter().position(|b| b.0 == home) {
                r.key(states[slot]);
            }
        }
        let reads = r.finish();
        let mut h = KeyHasher::new("feature");
        h.key(definition);
        h.key(reads);
        match &f.kind {
            kind @ (FeatureKind::Add(_)
            | FeatureKind::Remove(_)
            | FeatureKind::Intersect(_)
            | FeatureKind::Assemble(_)
            | FeatureKind::UnionTrim(_)) => {
                let Some((op, operated)) = kind.boolean() else {
                    continue;
                };
                let body_id = doc.body_of(f.id).unwrap_or(f.id);
                let slot = slot_of(&mut bodies, &mut states, body_id);
                h.key(states[slot]);
                let key = h.finish();
                let input = bodies[slot].1.clone();
                out.inputs.push((f.id, input.clone()));
                let tool = bodies
                    .iter()
                    .find(|b| b.0 == operated)
                    .and_then(|b| b.1.clone());
                // Shown in the target from now on, made or not.
                out.absorbed.push((operated, body_id));
                let negative = negative_body(doc, operated);
                let step = if broken {
                    Some(missing())
                } else {
                    cache.step(f.id, key, || {
                        let (input, tool) = (input.as_deref(), tool.as_deref());
                        let mut note = None;
                        let result = match kind {
                            FeatureKind::UnionTrim(_) if negative => {
                                Err("err_union_trim_negative".into())
                            }
                            FeatureKind::UnionTrim(data) => {
                                crate::union_trim::trim(doc, data, input, tool, &mut note)
                                    .map(|made| made.body)
                            }
                            _ => combine_bodies(doc, op, input, tool, negative, &mut note),
                        };
                        Step::Solid {
                            tool: None,
                            result: result.map(Arc::new),
                            note,
                            placed: Vec::new(),
                        }
                    })
                };
                let Some(step) = step else {
                    walk.interrupt(&mut out, &mut keys, f.id, body_of);
                    continue;
                };
                if let Step::Solid { result, note, .. } = step {
                    match result {
                        Ok(result) => {
                            bodies[slot].1 = Some(result);
                            out.members.push((f.id, body_id));
                            if let Some(note) = note {
                                out.fail(f.id, note);
                            }
                        }
                        Err(e) => {
                            let e = input_failure(doc, &out, f.id, body_id, Some(operated), e);
                            out.fail(f.id, e)
                        }
                    }
                }
                states[slot] = key;
                keys.insert(f.id, key);
            }
            FeatureKind::Sketch(sketch) => {
                let key = h.finish();
                let step = if broken {
                    Some(Step::Sketch(
                        Err(Failure::from("err_ref_missing")),
                        None,
                        None,
                    ))
                } else {
                    cache.step(f.id, key, || {
                        let body = |feature: FeatureId| {
                            let home = out.home(feature);
                            bodies
                                .iter()
                                .find(|b| b.0 == home)
                                .and_then(|b| b.1.clone())
                        };
                        let plane = update_support(doc, &out, &bodies, sketch)
                            .map(|p| place(doc, &out, &sketch.support, p))
                            .and_then(|p| {
                                placed(doc, &out, &body, sketch.positioning.as_deref(), p)
                            });
                        // Projected and intersected elements follow their
                        // sources, looked up in the bodies as they are here.
                        let links = match &plane {
                            Ok(plane) if !sketch.links.is_empty() => {
                                Some(Arc::new(crate::projection::update(
                                    doc, &out, &body, sketch, plane,
                                )))
                            }
                            _ => None,
                        };
                        // The constraints as the sketch stands now (its
                        // linked elements moved): a sketch that cannot be
                        // solved is an update error, whatever left it so
                        // (a formula, a parameter, a moved source).
                        let now = links
                            .as_ref()
                            .and_then(|l| l.sketch.as_deref())
                            .unwrap_or(sketch);
                        let unsolved = crate::constrain::unsolved(now);
                        Step::Sketch(plane.map_err(Failure::from), links, unsolved)
                    })
                };
                let Some(step) = step else {
                    walk.interrupt(&mut out, &mut keys, f.id, body_of);
                    continue;
                };
                out.sketch_inputs.push((f.id, bodies.clone()));
                let settled = match &step {
                    Step::Sketch(plane, Some(links), unsolved) => {
                        let links = Arc::new(crate::projection::LinkUpdate {
                            sketch: None,
                            broken: links.broken.clone(),
                        });
                        Step::Sketch(plane.clone(), Some(links), unsolved.clone())
                    }
                    step => step.clone(),
                };
                if let Step::Sketch(plane, links, unsolved) = step {
                    match plane {
                        Ok(plane) => out.planes.push((f.id, plane)),
                        Err(e) => out.fail(f.id, e),
                    }
                    // Its plane is kept (the Sketcher, measures), but what
                    // is built from its profile fails: an input failed.
                    if let Some(u) = unsolved {
                        if out.error(f.id).is_none() {
                            out.fail(f.id, unsolved_failure(sketch, &u));
                        }
                        out.unsolved.push((f.id, u));
                    }
                    if let Some(links) = links {
                        // A lost source: the sketch reports it (the tree,
                        // Update Diagnosis) and still gives its plane, so
                        // what is built on it keeps the last geometry.
                        if !links.broken.is_empty() && out.error(f.id).is_none() {
                            out.fail(f.id, Failure::from("err_p3d_lost"));
                        }
                        out.broken_links
                            .extend(links.broken.iter().map(|(e, why)| (f.id, *e, *why)));
                        if let Some(s) = &links.sketch {
                            out.sketch_updates.push((f.id, s.clone()));
                            moved = Some(s.clone());
                        }
                    }
                }
                // What follows reads the sketch as the update moved it (and
                // as the session writes it back into the document): its key
                // is that of the moved sketch, so the document as written
                // back (an undo or redo to it, the same value typed again)
                // finds the results made here.
                let key = match &moved {
                    Some(m) => {
                        let mut now = f.clone();
                        now.kind = FeatureKind::Sketch((**m).clone());
                        let mut h = KeyHasher::new("feature");
                        h.key(definition_key(&now));
                        h.key(reads);
                        let key = h.finish();
                        cache.settle(f.id, key, settled);
                        key
                    }
                    None => key,
                };
                keys.insert(f.id, key);
            }
            // A thread is a specification on a face of the body: it reads
            // the body here and leaves it as it is, so what follows does
            // not update again when the thread changes. Not cached: it
            // only looks up faces.
            FeatureKind::ThreadTap(x) => {
                let body_id = doc.body_of(f.id).unwrap_or(f.id);
                let slot = slot_of(&mut bodies, &mut states, body_id);
                h.key(states[slot]);
                let input = bodies[slot].1.clone();
                out.inputs.push((f.id, input.clone()));
                let result = if broken {
                    Err(Failure::from("err_ref_missing"))
                } else {
                    crate::thread_tap::resolve_all(doc, &out, x, Some(f.id), input.as_deref())
                };
                match result {
                    Ok((threads, left_out)) => {
                        out.members.push((f.id, body_id));
                        out.threads.extend(threads.into_iter().map(|t| (f.id, t)));
                        if let Some(why) = left_out {
                            out.fail(f.id, why);
                        }
                    }
                    Err(e) => {
                        let e = input_failure(doc, &out, f.id, body_id, None, e);
                        out.fail(f.id, e)
                    }
                }
                keys.insert(f.id, h.finish());
            }
            kind @ (FeatureKind::Pad(_)
            | FeatureKind::Pocket(_)
            | FeatureKind::Shaft(_)
            | FeatureKind::Groove(_)
            | FeatureKind::Chamfer(_)
            | FeatureKind::EdgeFillet(_)
            | FeatureKind::Shell(_)
            | FeatureKind::DraftAngle(_)
            | FeatureKind::Stiffener(_)
            | FeatureKind::Rib(_)
            | FeatureKind::Slot(_)
            | FeatureKind::MultiSections(_)
            | FeatureKind::RemovedMultiSections(_)
            | FeatureKind::Split(_)
            | FeatureKind::ThickSurface(_)
            | FeatureKind::Layup(_)
            | FeatureKind::CloseSurface(_)
            | FeatureKind::DatumSolid(_)
            | FeatureKind::Piece(_)
            | FeatureKind::MouldHalves(_)
            | FeatureKind::SmWallOnEdge(_)
            | FeatureKind::SmWall(_)
            | FeatureKind::SmCutout(_)
            | FeatureKind::SmFlange(_)
            | FeatureKind::SmBendFromFlat(_)
            | FeatureKind::SmCorners(_)
            | FeatureKind::SmClose(_)
            | FeatureKind::SmRolled(_)
            | FeatureKind::SmTransition(_)
            | FeatureKind::SmFromSolid(_)
            | FeatureKind::SmStamp(_)
            | FeatureKind::SmMark(_)
            | FeatureKind::SmOutline(_)
            | FeatureKind::SolidConversion(_)
            | FeatureKind::RemoveFace(_)
            | FeatureKind::ReplaceFace(_)
            | FeatureKind::MoveFace(_)
            | FeatureKind::RemoveLump(_)
            | FeatureKind::SolidCombine(_)
            | FeatureKind::SewSurface(_)
            | FeatureKind::TritangentFillet(_)
            | FeatureKind::FaceFillet(_)
            | FeatureKind::BladedWheel(_)
            | FeatureKind::Volute(_)
            | FeatureKind::MouldHoles(_)
            | FeatureKind::Lens(_)
            | FeatureKind::CableBundle(_)
            | FeatureKind::PipeRun(_)
            | FeatureKind::Hose(_)
            | FeatureKind::StandardPart(_)
            | FeatureKind::Frame(_)
            // new-tool: solid step
            | FeatureKind::Thickness(_)
            | FeatureKind::Hole(_)
            | FeatureKind::Translation(_)
            | FeatureKind::Rotation(_)
            | FeatureKind::Symmetry(_)
            | FeatureKind::Scaling(_)
            | FeatureKind::AxisToAxis(_)
            | FeatureKind::Affinity(_)
            | FeatureKind::RectPattern(_)
            | FeatureKind::CircPattern(_)
            | FeatureKind::UserPattern(_)
            | FeatureKind::Mirror(_)) => {
                // In a geometrical set: acting on a Generative Texture result
                // (texture_ops.rs), the nearest one before it.
                if doc.on_texture(f.id) {
                    let target = doc.texture_target(f.id);
                    let made = target.filter(|t| out.members.iter().any(|m| m.0 == *t));
                    let Some(on) = made else {
                        if target.is_some() {
                            // The result failed or was not updated: neither
                            // is what acts on it.
                            walk.leave_out(&mut out, &mut keys, f.id, None);
                        } else {
                            out.fail(f.id, "err_tex_target".into());
                            keys.insert(f.id, h.finish());
                        }
                        continue;
                    };
                    h.key(keys.get(&on).copied().unwrap_or_else(|| missing_key(on)));
                    let key = h.finish();
                    let step = if broken {
                        Some(Step::Texture {
                            tool: None,
                            result: Err(Failure::from("err_ref_missing")),
                            note: None,
                        })
                    } else {
                        cache.step(f.id, key, || crate::texture_ops::step(doc, &out, kind, f.id, on))
                    };
                    let Some(step) = step else {
                        walk.interrupt(&mut out, &mut keys, f.id, body_of);
                        continue;
                    };
                    if let Step::Texture { tool, result, note } = step {
                        if let Some(tool) = tool {
                            out.tools.push((f.id, tool));
                        }
                        match result {
                            Ok(made) => {
                                let made = bound::again(doc, &out, &bodies, cache, f, made);
                                bodies.push((f.id, Some(Arc::new(Body::new(Solid::default(), Vec::new())))));
                                states.push(key);
                                out.members.push((f.id, f.id));
                                out.geometry.push(f.id);
                                // Shown in this feature's result from now on.
                                out.absorbed.push((on, f.id));
                                out.implicit.push((f.id, made));
                                if let Some(note) = note {
                                    out.fail(f.id, note);
                                }
                            }
                            Err(e) => out.fail(f.id, e),
                        }
                    }
                    keys.insert(f.id, key);
                    continue;
                }
                let body_id = doc.body_of(f.id).unwrap_or(f.id);
                let slot = slot_of(&mut bodies, &mut states, body_id);
                h.key(states[slot]);
                // Holes are cut with the play of the part; so are their copies
                // in a pattern.
                if let Some(play) = doc.state.hole_rules.play {
                    if matches!(kind, FeatureKind::Hole(_)) || kind.is_pattern() {
                        h.u64(play.to_bits());
                    }
                }
                // A sheet feature reads the part's sheet metal parameters.
                if crate::sheet_metal::is_step(doc, kind) {
                    if let Some(p) = doc.sheet_parameters().and_then(|(p, _)| doc.feature(p)) {
                        h.key(definition_key(p));
                    }
                }
                let key = h.finish();
                let input = bodies[slot].1.clone();
                out.inputs.push((f.id, input.clone()));
                let negative = negative_body(doc, body_id);
                let step = if broken {
                    Some(missing())
                } else {
                    cache.step(f.id, key, || {
                        let mut tool = None;
                        let mut note = None;
                        let mut placed = Vec::new();
                        // Surfaces and curves (a cutter, a surface to
                        // thicken) are looked up in their own results.
                        let geometry = |feature: FeatureId| {
                            let home = out.home(feature);
                            bodies
                                .iter()
                                .find(|b| b.0 == home)
                                .and_then(|b| b.1.clone())
                        };
                        let result = apply(
                            doc,
                            &out,
                            kind,
                            f.id,
                            input.as_deref(),
                            negative,
                            &geometry,
                            &mut tool,
                            &mut note,
                            &mut placed,
                        );
                        Step::Solid {
                            tool,
                            result: result.map(Arc::new),
                            note,
                            placed,
                        }
                    })
                };
                let Some(step) = step else {
                    walk.interrupt(&mut out, &mut keys, f.id, body_of);
                    continue;
                };
                if let Step::Solid {
                    tool,
                    result,
                    note,
                    placed,
                } = step
                {
                    if let Some(tool) = tool {
                        out.tools.push((f.id, tool));
                    }
                    match result {
                        Ok(result) => {
                            // The threads on what a pattern copied go with
                            // the copies (thread_tap.md, "Patterns").
                            let copies =
                                thread_copies(doc, &out, f.id, body_id, &placed, &result);
                            out.thread_copies.extend(copies);
                            // Taken anew also when the step came from the
                            // cache; the cuts themselves are kept there.
                            let found = every_piece(doc, &out, &bodies, kind, f.id, input.as_deref());
                            out.pieces.extend(found.map(|found| (f.id, found)));
                            if let FeatureKind::MouldHalves(x) = kind {
                                let found = core(doc, &out, &bodies, x, f.id);
                                out.pieces.extend(found.map(|found| (f.id, found)));
                            }
                            bodies[slot].1 = Some(result);
                            out.members.push((f.id, body_id));
                            // Made with something left out: said as its
                            // failure, the result kept.
                            if let Some(note) = note {
                                out.fail(f.id, note);
                            }
                        }
                        Err(e) => {
                            let e = input_failure(doc, &out, f.id, body_id, None, e);
                            out.fail(f.id, e)
                        }
                    }
                }
                states[slot] = key;
                keys.insert(f.id, key);
            }
            kind @ (FeatureKind::RefPoint(_)
            | FeatureKind::RefLine(_)
            | FeatureKind::RefPlane(_)
            | FeatureKind::AxisSystem(_)) => {
                // A reference element (features.md §16): faces, edges and
                // vertices are looked up in the body that holds them, as it
                // is at this point of the update order (as for a sketch on
                // a face; the body's state is in the key above).
                let key = h.finish();
                let step = if broken {
                    Some(Step::Reference(Err(Failure::from("err_ref_missing"))))
                } else if let Some(lost) = doc.lost_link(f.id) {
                    // An external reference whose source is gone
                    // (in-context.md): not updated until it is found or
                    // isolated.
                    Some(Step::Reference(Err(Failure::from(lost))))
                } else {
                    cache.step(f.id, key, || {
                        let body = |feature: FeatureId| {
                            let home = out.home(feature);
                            bodies
                                .iter()
                                .find(|b| b.0 == home)
                                .and_then(|b| b.1.clone())
                        };
                        let resolver = crate::reference::Resolver {
                            doc,
                            built: &out,
                            body: &body,
                        };
                        Step::Reference(resolver.resolve(kind).map_err(Failure::from))
                    })
                };
                let Some(step) = step else {
                    walk.interrupt(&mut out, &mut keys, f.id, body_of);
                    continue;
                };
                if let Step::Reference(result) = step {
                    match result {
                        Ok(r) => out.refs.push((f.id, r)),
                        Err(e) => out.fail(f.id, e),
                    }
                }
                keys.insert(f.id, key);
            }
            kind @ (FeatureKind::Extract(_)
            | FeatureKind::SurfaceExtrude(_)
            | FeatureKind::SurfaceRevolve(_)
            | FeatureKind::Circle(_)
            | FeatureKind::Polyline(_)
            | FeatureKind::Sphere(_)
            | FeatureKind::Helix(_)
            | FeatureKind::Spline(_)
            | FeatureKind::Parallel(_)
            | FeatureKind::Sweep(_)
            | FeatureKind::MultiSectionsSurface(_)
            | FeatureKind::Fill(_)
            | FeatureKind::SurfaceOffset(_)
            | FeatureKind::Extrapolate(_)
            | FeatureKind::Blend(_)
            | FeatureKind::SurfaceFillet(_)
            | FeatureKind::SkinFillet(_)
            | FeatureKind::Develop(_)
            | FeatureKind::CurveSmooth(_)
            | FeatureKind::TableCurve(_)
            | FeatureKind::FormFinding(_)
            | FeatureKind::CurveOffset3D(_)
            | FeatureKind::Combine(_)
            | FeatureKind::ReflectLine(_)
            | FeatureKind::Spine(_)
            | FeatureKind::IsoCurve(_)
            | FeatureKind::Spiral(_)
            | FeatureKind::PointRepetition(_)
            | FeatureKind::ConnectCurve(_)
            | FeatureKind::Network(_)
            | FeatureKind::Corner(_)
            | FeatureKind::Deform(_)
            | FeatureKind::Near(_)
            | FeatureKind::Untrim(_)
            | FeatureKind::SurfacePattern(_)
            | FeatureKind::CageSkin(_)
            | FeatureKind::Extremum(_)
            | FeatureKind::ExtremumPolar(_)
            | FeatureKind::Cylinder(_)
            | FeatureKind::Intersection(_)
            | FeatureKind::Projection(_)
            | FeatureKind::Boundary(_)
            | FeatureKind::Join(_)
            | FeatureKind::Healing(_)
            | FeatureKind::Invert(_)
            | FeatureKind::Disassemble(_)
            | FeatureKind::Moved(_)
            | FeatureKind::SurfaceSplit(_)
            | FeatureKind::Trim(_)
            | FeatureKind::Mesh(_)
            | FeatureKind::DatumShape(_)
            | FeatureKind::Artisan(_)
            | FeatureKind::Rebuild(_)
            | FeatureKind::ControlPoints(_)
            | FeatureKind::MatchCurve(_)
            | FeatureKind::MatchSurface(_)
            | FeatureKind::Implicit(_)
            | FeatureKind::MeshConversion(_)) => {
                // A sheet, wire or point result (surfaces S0, G2): a body
                // of its own, keyed by the feature, that later features
                // and references look up like a body's solid (its home is
                // itself) and that is shown and named like one.
                let mut graph = None;
                if let FeatureKind::Artisan(a) = kind {
                    // The part parameters and the geometry its graph reads.
                    let body = |feature: FeatureId| {
                        let home = out.home(feature);
                        bodies
                            .iter()
                            .find(|b| b.0 == home)
                            .and_then(|b| b.1.clone())
                    };
                    let ready = crate::artisan::ready_in(doc, &out, &body, a);
                    h.u64(crate::artisan::stamp(doc, f.id, a));
                    h.u64(ready.inputs_key());
                    graph = Some(super::graph_step::GraphStep::new(doc, f.id, a, ready));
                }
                let key = h.finish();
                if graph.is_some() {
                    cache.keep_only_graph(f.id, key);
                }
                let step = if broken {
                    Some(Step::Geometry(
                        Err(Failure::from("err_ref_missing")),
                        None,
                        None,
                        None,
                    ))
                } else if let Some(lost) = doc.lost_link(f.id) {
                    // Curves or a face of another component whose source is
                    // gone (in-context.md).
                    Some(Step::Geometry(Err(Failure::from(lost)), None, None, None))
                } else {
                    cache.try_step(f.id, key, || {
                        if let Some(graph) = &graph {
                            return graph.run();
                        }
                        let body = |feature: FeatureId| {
                            let home = out.home(feature);
                            bodies
                                .iter()
                                .find(|b| b.0 == home)
                                .and_then(|b| b.1.clone())
                        };
                        // An implicit result has no B-rep: its shape is
                        // its mesh (the tessellation below).
                        if let Some(made) = crate::implicit::step(doc, &out, kind, &body) {
                            return Some(match made {
                                Ok((m, note)) => Step::Geometry(
                                    Ok(Arc::new(Body::new(Solid::default(), Vec::new()))),
                                    note,
                                    None,
                                    Some(Arc::new(m)),
                                ),
                                Err(e) => Step::Geometry(Err(e), None, None, None),
                            });
                        }
                        // A freeform result comes with a warning and a
                        // reading.
                        if let Some(made) =
                            crate::freeform::make(doc, &out, kind, f.id, &body)
                        {
                            return Some(match made {
                                Ok(m) => Step::Geometry(
                                    Ok(Arc::new(m.body)),
                                    m.note,
                                    Some(m.reading),
                                    None,
                                ),
                                Err(e) => Step::Geometry(Err(e), None, None, None),
                            });
                        }
                        Some(Step::Geometry(match kind {
                            FeatureKind::Extract(x) => crate::extract::extract(&out, x, f.id, &body),
                            FeatureKind::SurfaceExtrude(x) => crate::surface_sweep::extrude(
                                doc,
                                &out,
                                x,
                                f.id,
                                Some(f.id),
                                &body,
                            ),
                            FeatureKind::SurfaceRevolve(r) => {
                                crate::surface_sweep::revolve(doc, &out, r, f.id, &body)
                            }
                            FeatureKind::Circle(x) => crate::wireframe::circle(doc, &out, x, f.id, &body),
                            FeatureKind::Polyline(x) => {
                                crate::wireframe::polyline(doc, &out, x, f.id, &body)
                            }
                            FeatureKind::Helix(x) => {
                                crate::gsd_curve::helix(doc, &out, x, f.id, Some(f.id), &body)
                            }
                            FeatureKind::Spline(x) => {
                                crate::gsd_curve::spline(doc, &out, x, f.id, Some(f.id), &body)
                            }
                            FeatureKind::Parallel(x) => {
                                crate::gsd_curve::parallel(doc, &out, x, f.id, &body)
                            }
                            FeatureKind::Sphere(x) => {
                                crate::gsd_primitive::sphere(doc, &out, x, f.id, &body)
                            }
                            FeatureKind::Sweep(x) => {
                                crate::gsd_surface::sweep(doc, &out, x, f.id, &body)
                            }
                            FeatureKind::MultiSectionsSurface(x) => {
                                crate::gsd_surface::multi_sections(doc, &out, x, f.id, &body)
                            }
                            FeatureKind::Fill(x) => crate::gsd_surface::fill(doc, &out, x, f.id, &body),
                            FeatureKind::SurfaceOffset(x) => {
                                crate::surface_ops::offset(doc, &out, x, f.id, &body)
                            }
                            FeatureKind::Extrapolate(x) => {
                                crate::surface_ops::extrapolate(doc, &out, x, f.id, &body)
                            }
                            FeatureKind::Blend(x) => crate::surface_ops::blend(doc, &out, x, f.id, &body),
                            FeatureKind::SurfaceFillet(x) => {
                                crate::surface_fillet::surface_fillet(doc, &out, x, f.id, &body)
                            }
                            FeatureKind::SkinFillet(x) => {
                                crate::skin_fillet::skin_fillet(doc, &out, x, f.id, &body)
                            }
                            FeatureKind::Develop(x) => {
                                crate::develop::develop(doc, &out, x, f.id, &body)
                            }
                            FeatureKind::CurveSmooth(x) => {
                                crate::curve_smooth::curve_smooth(doc, &out, x, f.id, &body)
                            }
                            FeatureKind::TableCurve(x) => {
                                crate::table_curve::table_curve(doc, &out, x, f.id, &body)
                                    .map(|made| made.0)
                            }
                            FeatureKind::FormFinding(x) => {
                                crate::form_finding::form_finding(doc, &out, x, f.id, &body)
                            }
                            k @ (FeatureKind::PointRepetition(_)
                            | FeatureKind::ConnectCurve(_)) => {
                                crate::law::build(doc, &out, k, f.id, &body)
                            }
                            k @ (FeatureKind::Network(_)
                            | FeatureKind::Corner(_)
                            | FeatureKind::Deform(_)
                            | FeatureKind::Near(_)
                            | FeatureKind::Untrim(_)
                            | FeatureKind::SurfacePattern(_)) => {
                                crate::shaping::build(doc, &out, k, f.id, &body)
                            }
                            FeatureKind::CageSkin(x) => {
                                crate::cage_skin::cage_skin(doc, &out, x, f.id, &body)
                            }
                            k @ (FeatureKind::CurveOffset3D(_)
                            | FeatureKind::Combine(_)
                            | FeatureKind::ReflectLine(_)
                            | FeatureKind::Spine(_)
                            | FeatureKind::IsoCurve(_)
                            | FeatureKind::Spiral(_)
                            | FeatureKind::Extremum(_)
                            | FeatureKind::ExtremumPolar(_)) => {
                                crate::gsd_wire::build(doc, &out, k, f.id, &body)
                            }
                            FeatureKind::Cylinder(x) => {
                                crate::gsd_primitive::cylinder(doc, &out, x, f.id, Some(f.id), &body)
                            }
                            FeatureKind::Intersection(x) => {
                                crate::wireframe::intersection(doc, &out, x, f.id, &body)
                            }
                            FeatureKind::Projection(x) => {
                                crate::wireframe::projection(doc, &out, x, f.id, &body)
                            }
                            FeatureKind::Boundary(x) => {
                                crate::wireframe::boundary(doc, &out, x, f.id, &body)
                            }
                            FeatureKind::Join(x) => crate::operations::join(doc, &out, x, f.id, &body),
                            FeatureKind::Healing(x) => {
                                crate::operations::healing(doc, &out, x, f.id, &body)
                            }
                            FeatureKind::Invert(x) => {
                                crate::operations::invert(doc, &out, x, f.id, &body)
                            }
                            FeatureKind::Disassemble(x) => {
                                crate::operations::disassemble(doc, &out, x, f.id, &body)
                            }
                            FeatureKind::Moved(x) => {
                                crate::operations::moved(doc, &out, x, Some(f.id), &body)
                            }
                            FeatureKind::SurfaceSplit(x) => {
                                crate::cutting::surface_split(doc, &out, x, Some(f.id), &body)
                            }
                            FeatureKind::Trim(x) => {
                                crate::cutting::trim(doc, &out, x, Some(f.id), &body)
                            }
                            FeatureKind::DatumShape(x) => crate::import::stored::shape(x, f.id),
                            // No B-rep: its shape is its own triangles
                            // (the tessellation below).
                            FeatureKind::Mesh(_) => Ok(Body::new(Solid::default(), Vec::new())),
                            _ => Err(Failure::from("err_bool_input")),
                        }
                        .map(Arc::new), None, None, None))
                    })
                };
                let Some(step) = step else {
                    walk.interrupt(&mut out, &mut keys, f.id, body_of);
                    if let Some(graph) = &graph {
                        graph.say_why(&mut out, cache);
                    }
                    continue;
                };
                let step = match graph {
                    Some(graph) => graph.take(step, &mut out),
                    None => step,
                };
                if let Step::Geometry(result, note, reading, made) = step {
                    match result {
                        Ok(result) => {
                            bodies.push((f.id, Some(result)));
                            states.push(key);
                            out.members.push((f.id, f.id));
                            out.geometry.push(f.id);
                            if let Some(reading) = reading {
                                out.freeform.push((f.id, reading));
                            }
                            if let Some(made) = made {
                                let made = bound::again(doc, &out, &bodies, cache, f, made);
                                out.implicit.push((f.id, made));
                            }
                            // Made, but stale: said as its failure, the
                            // result kept.
                            if let Some(note) = note {
                                out.fail(f.id, note);
                            }
                        }
                        Err(e) => out.fail(f.id, e),
                    }
                }
                keys.insert(f.id, key);
            }
            FeatureKind::Body
            | FeatureKind::Plane(_)
            | FeatureKind::GeometricalSet(_)
            | FeatureKind::AxisSystems
            | FeatureKind::SheetMetalParameters(_)
            | FeatureKind::Measure(_)
            | FeatureKind::SurfaceCheck(_)
            | FeatureKind::Law(_) => {}
        }
        // A failure with no result stops its body. A result kept with a note (a
        // solid made without something), or a sketch whose lost links keep
        // their last geometry, goes on.
        let stops = match out.error(id) {
            None | Some("err_p3d_lost") => false,
            Some(_) => !out.members.iter().any(|m| m.0 == id),
        };
        if stops {
            walk.failed.insert(id);
            walk.stopped.extend(doc.body_of(id));
        }
        if let Some(sketch) = moved {
            let d = patched.get_or_insert_with(|| given.without_history());
            if let Some(s) = d.sketch_mut(id) {
                *s = (*sketch).clone();
            }
        }
    }
    if bound::lacked(given, &out, cache, timing.as_ref().map(|t| (t.0, t.2))) {
        return None;
    }
    close(&mut timing, cache.runs());
    cache.remember_times(&mut times);
    out.timings.features = times;
    out.timings.stages.push(("features", clock.ms()));
    let doc: &Document = patched.as_ref().unwrap_or(given);
    // Features caught in a reference cycle cannot be updated.
    for &id in &order.cyclic {
        let Some(f) = doc.feature(id) else { continue };
        match &f.kind {
            FeatureKind::Body => {
                bodies.push((id, None));
                states.push(definition_key(f));
            }
            FeatureKind::Plane(_)
            | FeatureKind::GeometricalSet(_)
            | FeatureKind::AxisSystems
            | FeatureKind::SheetMetalParameters(_) => {}
            kind => {
                if let Some((_, operated)) = kind.boolean() {
                    out.absorbed.push((operated, doc.body_of(id).unwrap_or(id)));
                }
                out.fail(id, "err_cycle".into());
            }
        }
    }
    let tessellate = Stopwatch::start();
    for ((id, body), state) in bodies.iter().zip(&states) {
        let Some(body) = body else { continue };
        // An operated body is shown in its target, never on its own.
        if out.absorbed.iter().any(|a| a.0 == *id) {
            continue;
        }
        let kind = doc.feature(*id).map(|f| &f.kind);
        // A graph that publishes no point has nothing to show: no shape.
        let made = crate::implicit::made_of(&out, *id);
        if matches!(kind, Some(FeatureKind::Artisan(_)))
            && body.solid.vertices.is_empty()
            && made.is_none()
        {
            continue;
        }
        let imported = match kind {
            Some(FeatureKind::Mesh(m)) => Some(m),
            _ => None,
        };
        out.shapes.push(cache.shape(*state, || {
            // An imported mesh is drawn and picked by its own triangles,
            // an implicit result by its mesh.
            let mesh = match (imported, &made) {
                (Some(m), _) => m.display(),
                (None, Some(made)) => made.display(),
                (None, None) => tess::tessellate(&body.solid),
            };
            let form = Form::new(mesh, &body.solid.vertices);
            Shape::new(ShapeData {
                feature: *id,
                solid: body.solid.clone(),
                mesh: form.mesh(),
                faces: body.faces.clone(),
                merged: body.merged.clone(),
                lone: body.lone.clone(),
                moved: None,
                index: form.index(),
                from: None,
            })
        }));
    }
    out.timings.stages.push(("tessellate", tessellate.ms()));
    out.reads.clear();
    out.bodies = bodies;
    // A failure taken from the cache names features as they were called
    // then: the names of now.
    for d in &mut out.details {
        d.1 = std::mem::take(&mut d.1).with_names(doc);
    }
    cache.end();
    Some(out)
}
