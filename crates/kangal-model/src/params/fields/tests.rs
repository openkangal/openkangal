// SPDX-License-Identifier: AGPL-3.0-or-later

use super::*;
use serde_json::Value;

/// Every number leaf below `v`, by its JSON path; references (ids,
/// topological names) are not values and are left out.
fn number_leaves(v: &Value, path: String, out: &mut Vec<(String, f64)>) {
    const IDS: &[&str] = &[
        "sketch",
        "axis",
        "objects",
        "skipped",
        "positions",
        "body",
        "axis_line",
        "system",
        "removed",
        // A Shell's faces to ignore: face names.
        "ignored",
        "face",
        // Which of a sweep's possible sheets: a choice, not a measure.
        "solution",
        // A multi-section's closing point: a vertex number.
        "closing",
        "edges",
        // The edge or point a value of its own belongs to: a name.
        "edge",
        "vertex",
        // A Variable Offset's faces with their own distances: edited in
        // the dialog's face list, one row per face.
        "parts",
        "keep",
        // The edges a Face-Face Fillet is held on: names.
        "hold",
        // A Union Trim's faces of the pieces that go: face names.
        "remove",
        // What a wheel was sized for: input of the sizing, not a
        // dimension of the feature.
        "duty",
        // The running state its tip clearance was found from: the same.
        "running",
        "of",
        // What a kept analysis compares with: feature ids.
        "against",
        // What a kept analysis looks at (feature ids), the quantity its
        // colours show and the reading of a connection: choices.
        "elements",
        "colours",
        "reading",
        // new-tool: reference fields
        // The stored geometry of an import: no values to edit.
        "solid",
        "mesh",
        "faces",
        // A Disassemble's piece: which one, not a dimension.
        "index",
        // A spline's inner tangent or a polyline's corner: at which of
        // its points (an index).
        "point",
        // A Multi-Pad's region: the element that names it.
        "region",
        // A pattern's copies left out: which ones.
        "left_out",
        // An external reference: ids and names of another document.
        "link",
        // An explicit point, line or plane (isolated, or the last place
        // of an external reference): stored geometry, no parameters,
        // as is usual.
        "Explicit",
        // A nested geometrical set's parent: a feature id.
        "father",
        // A fill's keep-out bodies: feature ids.
        "bodies",
        // The control net counts Control Points edits are keyed to.
        "net",
        // A Generative Texture feature's inputs and a conversion's
        // source: feature ids.
        "inputs",
        "source",
        // What a law's formula read of the document parameters, kept
        // beside it and refreshed (law/mod.rs): their values, not its.
        "values",
        // A Chamfer's flipped edges: element ids of the dialog's list.
        "flipped",
        // A variable fillet's radii at its vertices: rows of the dialog
        // (one per picked vertex), not parameters of the table yet.
        "variable",
        // The limiting elements of a fillet or chamfer: what was picked
        // and, for a spot on an edge, where; projected onto the edge at
        // every rebuild, no dimension (as a variable fillet's points).
        "limits",
        // Where on an edge its setback was picked: which end is meant.
        "at",
        // The surface of a lens row that is the stop: which one.
        "stop",
        // The fitted terms of an aspheric face: no row edits them.
        "terms",
        // The sketch elements a profile was narrowed to: element ids.
        "Elements",
    ];
    // A reference: a plane id, a topological name, an element, a frame.
    if v.is_object()
        && (serde_json::from_value::<crate::doc::Reference>(v.clone()).is_ok()
            || serde_json::from_value::<crate::sketch::Support>(v.clone()).is_ok())
    {
        return;
    }
    match v {
        Value::Number(n) => out.push((path, n.as_f64().unwrap())),
        Value::Array(items) => {
            for (i, item) in items.iter().enumerate() {
                number_leaves(item, format!("{path}/{i}"), out);
            }
        }
        Value::Object(map) => {
            for (k, item) in map {
                if !IDS.contains(&k.as_str()) {
                    number_leaves(item, format!("{path}/{k}"), out);
                }
            }
        }
        _ => {}
    }
}

/// The values a feature keeps for its other kinds: they have no say in
/// the kind it is, so they are no parameters of it. And its numbers that
/// say which one, not how much, and tables edited as a whole. A member of a
/// member is written with a `/` between them.
fn idle(kind: &FeatureKind) -> &'static [&'static str] {
    use crate::form_finding::FormKind;
    use crate::mould_holes::HolesFor;
    use crate::shaping::DeformKind;
    use crate::skin_check::LightKind;
    use crate::surface_check::CheckKind;
    use crate::surface_fillet::RoundSize;
    use crate::table_curve::TableWay;
    use crate::workshop::StampForm;
    match kind {
        // Columns, lines and points of the table.
        // The rows of a cam, a table edited as a whole; a plate has no way
        // beside the axis.
        FeatureKind::TableCurve(x) if x.cam.is_some() => {
            match x.cam.as_ref().is_some_and(|c| c.roller.is_some()) {
                true => &["columns", "corners", "skip", "tolerance", "cam/rows"],
                false => &[
                    "columns",
                    "corners",
                    "skip",
                    "tolerance",
                    "cam/rows",
                    "cam/beside",
                ],
            }
        }
        FeatureKind::TableCurve(x) => match x.way {
            TableWay::Smoothed => &["columns", "corners", "skip", "sheet"],
            _ => &["columns", "corners", "skip", "tolerance", "sheet"],
        },
        FeatureKind::FormFinding(x) => match x.kind {
            FormKind::Film if x.has_free_edges() => &["across", "rise"],
            FormKind::Film => &["across", "rise", "cable"],
            FormKind::Membrane if x.has_free_edges() => &["rise"],
            FormKind::Membrane => &["rise", "cable"],
            FormKind::Hanging | FormKind::Standing => &["tension", "across", "pressure", "cable"],
        },
        // The points a blade is shaped by: a table of any length, edited in
        // its chart and its table.
        FeatureKind::BladedWheel(_) => &["spec/hand"],
        // Which wall of the line stays flat, and the lines with an angle of
        // their own.
        FeatureKind::SmWall(_) => &["line/stays"],
        FeatureKind::SmBendFromFlat(_) => &["angles"],
        // How many folds, a whole number, and which sketches.
        FeatureKind::SmTransition(_) => &["folds", "ends"],
        FeatureKind::SmFromSolid(_) => &["base", "open"],
        FeatureKind::SmStamp(x) => match x.form {
            StampForm::Dimple => &["length"],
            StampForm::Tab => &["depth"],
            StampForm::Collar | StampForm::PartWay => &["length", "angle"],
            _ => &[],
        },
        FeatureKind::Spline(_) => &["degree"],
        FeatureKind::MouldHoles(x) => match x.makes {
            HolesFor::Water => &[
                "play",
                "guided",
                "relief",
                "behind",
                "foot_diameter",
                "foot_height",
            ],
            HolesFor::Pins => &["wall", "behind", "foot_diameter", "foot_height"],
            HolesFor::PinBodies => &["diameter", "wall", "apart", "play", "guided", "relief"],
        },
        // Three tables edited in their rows.
        FeatureKind::CableBundle(_) => &["points", "runs", "wires"],
        // Tables too; the radius of a bend goes with the choice of the corner.
        FeatureKind::PipeRun(_) => &["points", "items", "class", "corners"],
        // Two rows, a table, a place of it, and what follows the diameter.
        FeatureKind::Hose(_) => &["ends", "places", "shown", "straight"],
        // The points of a cage, moved in its dialog, and how fine it is made.
        FeatureKind::CageSkin(_) => &["cage", "rounds"],
        // The points of a path, a table edited as a whole.
        FeatureKind::Rib(x) | FeatureKind::Slot(x) => match x.more.section {
            // A section without a sketch has walls of its own.
            Some(_) => &["more/points", "thickness1", "thickness2"],
            None => &["more/points"],
        },
        // The table of the bends.
        FeatureKind::SheetMetalParameters(_) => &["bends/rows"],
        // Names of what is meant: bodies, edges, bars, plates, pieces.
        FeatureKind::Split(_) => &["more"],
        FeatureKind::Piece(_) => &["behind"],
        FeatureKind::SmCorners(_) => &["corners"],
        FeatureKind::SmClose(_) => &["ends"],
        FeatureKind::Trim(_) => &["pieces"],
        FeatureKind::MultiSectionsSurface(_) => &["unrolls/pieces"],
        FeatureKind::Frame(_) => &[
            "lines/*/id",
            "own",
            "corners/*/bar",
            "corners/*/order",
            "others/*/bar",
            "others/*/section",
            "plates/*/id",
            "plates/*/bar",
            "plates/*/kind/Gusset/other",
        ],
        // Where the flat sheet lies, found by the program.
        FeatureKind::SmCutout(_) => &["flat"],
        // What grows from copy to copy, a table edited in its rows.
        FeatureKind::UserPattern(_) => &["rules/sizes"],
        // Kept geometry.
        FeatureKind::DatumShape(_) => &["shape"],
        // A place has an angle or a radius, as the kind of sweep has.
        FeatureKind::Sweep(x) => match x.placed_kind() {
            Some(Angle) => &["places/*/radius"],
            Some(_) => &["places/*/angle"],
            None => &["places"],
        },
        // The numbers of the ways to edit it is not of, the points it names,
        // and the levels below the shown one, which their own rows edit when
        // they are gone back to.
        FeatureKind::ControlPoints(_) => &[
            "edits/*/angle",
            "edits/*/factors",
            "edits/*/rounds",
            "edits/*/also",
            "edits/*/held",
            "stages",
        ],
        // What the kept supports were made with, made anew in their dialog,
        // and the faces left open.
        FeatureKind::Implicit(_) => &["support", "keep_out/open"],
        FeatureKind::SurfaceFillet(x) => match x.size {
            RoundSize::Width => &["end_radius"],
            RoundSize::TwoRadii => &["width"],
            RoundSize::Radius | RoundSize::HoldCurve => &["width", "end_radius"],
        },
        // The row and the margin are those of the lens it belongs to.
        FeatureKind::Lens(x) if x.of.is_some() => &["piece", "row", "margin"],
        FeatureKind::Lens(_) => &["piece"],
        // The line parts the walls at a height, or runs along an end of them.
        FeatureKind::MouldHalves(x) if x.walls != crate::mould_halves::Walls::Height => &["height"],
        FeatureKind::Deform(x) => match x.kind {
            // Nothing is held, so nothing fades within a radius.
            DeformKind::Cage if x.held.is_empty() => &[
                "angle",
                "factor",
                "distance",
                "radius",
                "sizes",
                "cage_sides",
                "soft",
            ],
            DeformKind::Carry if !x.fades => &[
                "angle",
                "factor",
                "distance",
                "radius",
                "sizes",
                "cage",
                "cage_sides",
                "soft",
            ],
            DeformKind::Size => &[
                "angle",
                "factor",
                "distance",
                "radius",
                "cage",
                "cage_sides",
                "soft",
            ],
            DeformKind::Cage => &["angle", "factor", "distance", "sizes", "cage_sides", "soft"],
            DeformKind::Carry => &[
                "angle",
                "factor",
                "distance",
                "sizes",
                "cage",
                "cage_sides",
                "soft",
            ],
            DeformKind::Bulge => &[
                "angle",
                "factor",
                "radius",
                "sizes",
                "cage",
                "cage_sides",
                "soft",
            ],
            DeformKind::Raise => &["angle", "factor", "radius", "sizes", "cage", "cage_sides"],
            DeformKind::Cure => &[
                "angle",
                "factor",
                "distance",
                "radius",
                "sizes",
                "cage",
                "cage_sides",
                "soft",
            ],
            _ => &["sizes", "cage", "cage_sides", "soft"],
        },
        FeatureKind::SurfaceCheck(x) => match x.kind {
            CheckKind::Draft => &[
                "radius",
                "low",
                "high",
                "comb_scale",
                "comb_density",
                "max_gap",
                "from_distance",
                "from_angle",
                "from_jump",
                "limit_distance",
                "limit_angle",
                "limit_jump",
            ],
            CheckKind::Curvature => &[
                "limit",
                "max_gap",
                "from_distance",
                "from_angle",
                "from_jump",
                "limit_distance",
                "limit_angle",
                "limit_jump",
            ],
            CheckKind::Connect => &[
                "limit",
                "radius",
                "low",
                "high",
                "comb_scale",
                "comb_density",
            ],
            CheckKind::Distance => &[
                "limit",
                "radius",
                "low",
                "high",
                "comb_scale",
                "comb_density",
                "max_gap",
                "from_distance",
                "from_angle",
                "from_jump",
                "limit_distance",
                "limit_angle",
                "limit_jump",
                "skin/step_angle",
                "skin/spacing",
                "skin/count",
                "skin/offset",
                "skin/bend_scale",
                "skin/rules",
            ],
            CheckKind::Light if x.skin.light == LightKind::Isophotes => &[
                "limit",
                "radius",
                "low",
                "high",
                "comb_scale",
                "comb_density",
                "max_gap",
                "from_distance",
                "from_angle",
                "from_jump",
                "limit_distance",
                "limit_angle",
                "limit_jump",
                "skin/reach",
                "skin/allowed",
                "skin/spike_scale",
                "skin/spacing",
                "skin/count",
                "skin/offset",
                "skin/bend_scale",
                "skin/rules",
            ],
            CheckKind::Light => &[
                "limit",
                "radius",
                "low",
                "high",
                "comb_scale",
                "comb_density",
                "max_gap",
                "from_distance",
                "from_angle",
                "from_jump",
                "limit_distance",
                "limit_angle",
                "limit_jump",
                "skin/reach",
                "skin/allowed",
                "skin/spike_scale",
                "skin/step_angle",
                "skin/offset",
                "skin/bend_scale",
                "skin/rules",
            ],
            CheckKind::Cuts => &[
                "limit",
                "radius",
                "low",
                "high",
                "comb_scale",
                "max_gap",
                "from_distance",
                "from_angle",
                "from_jump",
                "limit_distance",
                "limit_angle",
                "limit_jump",
                "skin/reach",
                "skin/allowed",
                "skin/spike_scale",
                "skin/step_angle",
                "skin/rules",
            ],
            CheckKind::List => &[
                "limit",
                "radius",
                "low",
                "high",
                "comb_scale",
                "comb_density",
                "max_gap",
                "from_distance",
                "from_angle",
                "from_jump",
                "limit_distance",
                "limit_angle",
                "limit_jump",
                "skin/reach",
                "skin/allowed",
                "skin/spike_scale",
                "skin/step_angle",
                "skin/spacing",
                "skin/count",
                "skin/offset",
                "skin/bend_scale",
                "skin/rules",
            ],
            CheckKind::Heights => &[
                "limit",
                "radius",
                "low",
                "high",
                "comb_scale",
                "comb_density",
                "max_gap",
                "from_distance",
                "from_angle",
                "from_jump",
                "limit_distance",
                "limit_angle",
                "limit_jump",
                "skin/reach",
                "skin/allowed",
                "skin/spike_scale",
                "skin/step_angle",
                "skin/count",
                "skin/offset",
                "skin/bend_scale",
                "skin/rules",
            ],
        },
        _ => &[],
    }
}

/// The paths of the numbers a feature writes that are no parameter:
/// every parameter gets a value of its own, then every number of the
/// written feature is looked for among them.
fn numbers_beside_the_table(kind: &FeatureKind) -> Vec<String> {
    let mut kind = kind.clone();
    let ps = params(&kind);
    for (i, p) in ps.iter().enumerate() {
        assert!(set(&mut kind, &p.path, 1000.0 + i as f64), "{}", p.path);
    }
    let mut after = Vec::new();
    number_leaves(
        &serde_json::to_value(&kind).unwrap(),
        String::new(),
        &mut after,
    );
    (after.into_iter())
        .filter(|(_, now)| !(1000.0..1000.0 + ps.len() as f64).contains(now))
        .map(|(path, _)| path)
        // `/Deform/sizes/0`: the member of the feature is the second.
        .filter(|path| {
            let inside = path.splitn(3, '/').nth(2).unwrap_or_default();
            // `*` stands for any place in a list.
            let holds = |member: &&str| {
                let mut at = inside.split('/');
                (member.split('/')).all(|m| at.next().is_some_and(|own| m == "*" || m == own))
            };
            !idle(&kind).iter().any(holds)
        })
        .collect()
}

/// The curves and surfaces on their own, whatever other kinds lack.
#[test]
fn every_number_of_the_surface_tools_is_a_parameter() {
    let doc = crate::test_support::all_features();
    let mut seen = 0;
    for f in &doc.state.features {
        if matches!(
            f.kind,
            FeatureKind::SurfaceExtrude(_)
                | FeatureKind::SurfaceRevolve(_)
                | FeatureKind::Sweep(_)
                | FeatureKind::Parallel(_)
                | FeatureKind::Projection(_)
                | FeatureKind::ConnectCurve(_)
                | FeatureKind::Network(_)
                | FeatureKind::Corner(_)
                | FeatureKind::Deform(_)
                | FeatureKind::Near(_)
                | FeatureKind::Untrim(_)
                | FeatureKind::SurfacePattern(_)
        ) {
            seen += 1;
            assert_eq!(
                numbers_beside_the_table(&f.kind),
                Vec::<String>::new(),
                "{}",
                f.name
            );
        }
    }
    assert!(seen >= 12, "{seen}");
}

/// Every number every feature of the all-features document writes is a
/// parameter of this table (sketch geometry aside: it follows the
/// solver; its dimensions are parameters).
#[test]
fn every_stored_number_of_a_feature_is_a_parameter() {
    let doc = crate::test_support::all_features();
    let mut seen = std::collections::HashSet::new();
    // All of them in one run: a new field is often not alone.
    let mut missing = Vec::new();
    for f in &doc.state.features {
        // An Artisan graph's numbers (node ids, constants, layout) are
        // graph data edited in the graph; what it gives the part are
        // the read-only parameters it publishes (artisan-core.md §6).
        // A Solid Combine stores only its two profiles' sketch ids. The
        // plies and materials of a Layup are a table edited in its
        // dialog (its slope has a test of its own below). What a kept
        // measure read is told by `measure::readings`.
        if matches!(
            f.kind,
            FeatureKind::Sketch(_)
                | FeatureKind::Plane(_)
                | FeatureKind::Artisan(_)
                | FeatureKind::SolidCombine(_)
                | FeatureKind::Layup(_)
                | FeatureKind::Measure(_)
        ) {
            continue;
        }
        let of = |n: String| format!("{}: {n}", f.name);
        missing.extend(numbers_beside_the_table(&f.kind).into_iter().map(of));
        let ps = params(&f.kind);
        for p in &ps {
            let back = get(&f.kind, &p.path).unwrap();
            assert_eq!(back.0, p.kind);
        }
        seen.insert(std::mem::discriminant(&f.kind));
    }
    assert!(missing.is_empty(), "{}", missing.join("\n"));
    assert!(seen.len() > 15, "the document has most feature kinds");
}

#[test]
fn the_slope_of_a_layup_is_a_parameter() {
    let layup = crate::layup::Layup {
        slope: 12.0,
        ..Default::default()
    };
    let kind = FeatureKind::Layup(Box::new(layup));
    assert_eq!(get(&kind, "Slope"), Some((Real, 12.0)));
}

/// A rectangular direction reports what its mode derives.
#[test]
fn a_rectangular_direction_reports_its_derived_values() {
    use crate::doc::{RectPattern, SpacingMode};
    let mut p = RectPattern::new();
    p.first.instances = 4;
    p.first.spacing = 15.0;
    p.first.length = 999.0;
    p.second.mode = SpacingMode::InstancesLength;
    p.second.instances = 5;
    p.second.length = 40.0;
    p.second.spacing = 999.0;
    let kind = FeatureKind::RectPattern(p.clone());
    assert_eq!(get(&kind, "FirstDirection\\Length"), Some((Length, 45.0)));
    assert_eq!(get(&kind, "SecondDirection\\Spacing"), Some((Length, 10.0)));
    p.first.mode = SpacingMode::SpacingLength;
    p.first.length = 50.0;
    p.first.instances = 999;
    let kind = FeatureKind::RectPattern(p);
    assert_eq!(
        get(&kind, "FirstDirection\\Instances"),
        Some((Integer, 4.0))
    );
    // The stored inputs are untouched.
    let FeatureKind::RectPattern(stored) = &kind else {
        unreachable!()
    };
    assert_eq!(stored.first.instances, 999);
}

#[test]
fn every_parameter_key_is_listed() {
    let doc = crate::test_support::all_features();
    let all = doc.state.features.iter().flat_map(|f| params(&f.kind));
    let mut missing: Vec<&str> = all.map(|p| p.key).collect();
    // Yes or no written as a number: their rows are ticks, which take no
    // formula. And what a graph gives, which nothing drives.
    let ticks = [
        "f_gt_one_side",
        "f_gt_run",
        "f_gt_ends",
        "f_gt_once",
        "f_gt_inverted",
        ARTISAN_KEY,
    ];
    missing.retain(|key| !PARAM_KEYS.contains(key) && !ticks.contains(key));
    missing.sort_unstable();
    missing.dedup();
    assert!(missing.is_empty(), "not in PARAM_KEYS: {missing:?}");
}

#[test]
fn dialog_keys_and_paths_map_both_ways() {
    let doc = crate::test_support::all_features();
    for f in &doc.state.features {
        // A sketch's dimensions share the row of the dimension dialog.
        if matches!(f.kind, FeatureKind::Sketch(_)) {
            continue;
        }
        let all = params(&f.kind);
        for p in &all {
            assert_eq!(key_of_path(&f.kind, &p.path), Some(p.key));
            // A row shared by list items (Control Points' edits) edits
            // the last item: the key maps to the last path with it.
            let last = all
                .iter()
                .rev()
                .find(|q| q.key == p.key)
                .map(|q| q.path.as_str());
            assert_eq!(path_of_key(&f.kind, p.key).as_deref(), last);
            assert_eq!(path_of_shown(&f.kind, &p.shown), Some(p.path.clone()));
            assert_eq!(shown_of_path(&f.kind, &p.path), Some(p.shown.clone()));
        }
    }
}
