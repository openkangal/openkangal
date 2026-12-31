// SPDX-License-Identifier: AGPL-3.0-or-later
//! Speed of large documents (docs/design/large-documents.md): a product
//! and its parts read from the folder `KANGAL_SPEED_DIR` (the only product
//! there), its opening and its Clash timed. With `KANGAL_SPEED_KEPT`, a folder
//! of kept geometry (that of the program, or a copy), its parts are read from
//! there instead of being computed at each run.

use crate::clash;
use crate::common::products::Disk;
use crate::kept_geometry::{KeptGeometry, Store};
use crate::workspace::Workspace;
use std::time::{Duration, Instant};

/// The files of the folder, and the location of its product.
fn folder() -> Option<(Disk, String)> {
    let dir = std::env::var("KANGAL_SPEED_DIR").ok()?;
    let mut disk = Disk::new();
    let mut product = None;
    for e in std::fs::read_dir(dir).ok()?.flatten() {
        let name = e.file_name().into_string().ok()?;
        let at = format!("/work/{name}");
        let ext = name.rsplit('.').next().unwrap_or("");
        if ext == "kpart" || ext == "kproduct" {
            disk.files
                .insert(at.clone(), std::fs::read_to_string(e.path()).ok()?);
        }
        if ext == "kproduct" {
            product = Some(at);
        }
    }
    Some((disk, product?))
}

/// The time limit of a pair in seconds: `KANGAL_SPEED_LIMIT`, 20 by default.
fn limit() -> u64 {
    std::env::var("KANGAL_SPEED_LIMIT")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(20)
}

/// Kept geometry in a folder, named as the program names it.
struct Folder(std::path::PathBuf);

impl Store for Folder {
    fn read(&self, document: &str, variant: &str, _largest: u64) -> Option<Vec<u8>> {
        let own = self.0.join(format!("{document}-{variant}.kgeom"));
        std::fs::read(own).ok().or_else(|| {
            let all = std::fs::read_dir(&self.0).ok()?.flatten();
            let of_it = all.filter(|e| e.file_name().to_string_lossy().starts_with(document));
            let newest = of_it.max_by_key(|e| e.metadata().and_then(|m| m.modified()).ok())?;
            std::fs::read(newest.path()).ok()
        })
    }

    fn write(
        &self,
        document: &str,
        variant: &str,
        bytes: &[u8],
        _limit: u64,
    ) -> std::io::Result<()> {
        std::fs::write(self.0.join(format!("{document}-{variant}.kgeom")), bytes)
    }

    fn remove(&self, _document: &str) {}

    fn clear(&self) {}
}

fn opened() -> Option<Workspace> {
    let (mut disk, at) = folder()?;
    let mut ws = Workspace::empty();
    if let Ok(dir) = std::env::var("KANGAL_SPEED_KEPT") {
        ws.set_kept_geometry(Some(KeptGeometry::new(Folder(dir.into()))));
    }
    let text = disk.files[&at].clone();
    let t = Instant::now();
    assert!(ws.opened(&text, Some(at)), "{:?}", ws.error);
    disk.serve(&mut ws);
    eprintln!(
        "open: {:.2?}, {} shapes",
        t.elapsed(),
        ws.cx.build.shapes.len()
    );
    Some(ws)
}

#[test]
#[ignore = "timing: needs KANGAL_SPEED_DIR and an optimized build"]
fn large_doc_open() {
    opened();
}

/// Every pair of the product on its own, each with a time limit
/// (`KANGAL_SPEED_LIMIT` seconds, 20 by default).
#[test]
#[ignore = "timing: needs KANGAL_SPEED_DIR and an optimized build"]
fn large_doc_clash_pairs() {
    let Some(ws) = opened() else { return };
    let limit = limit();
    let shapes = std::sync::Arc::new(ws.cx.build.shapes.clone());
    let p = ws.cx.doc.product().unwrap();
    let all = clash::parts_below(p, &shapes, crate::product::root_item().0);
    let name = |c: u64| {
        p.component(c)
            .map_or_else(String::new, |k| k.instance.clone())
    };
    for s in shapes.iter() {
        eprintln!(
            "{}: {} faces, {} edges, {} triangles",
            name(crate::product::part_of(s.feature)),
            s.solid.faces.len(),
            s.solid.edges.len(),
            s.mesh.tris.len()
        );
    }
    let start = Instant::now();
    for (a, b) in clash::pairs(&all, clash::Scope::BetweenAll, &[], &[]) {
        let (tx, rx) = std::sync::mpsc::channel();
        let s = shapes.clone();
        let t = Instant::now();
        std::thread::spawn(move || {
            let _ = tx.send(clash::compute(&s, &[(a, b)], &clash::Options::default()));
        });
        let r = rx.recv_timeout(Duration::from_secs(limit));
        let said = match r {
            Ok(k) => k.first().map_or("-".to_owned(), |k| {
                format!("{:?} {:.6} volume {:.6}", k.kind, k.value, k.volume)
            }),
            Err(_) => "NO RESULT".to_owned(),
        };
        eprintln!("{:>9.2?} {} - {}: {said}", t.elapsed(), name(a), name(b));
    }
    eprintln!("all pairs: {:.2?}", start.elapsed());
}

/// Where the time of one pair goes (`KANGAL_SPEED_PAIR`, two instance names
/// with a comma): the checks, the boolean, the distance, each with the
/// time limit.
#[test]
#[ignore = "timing: needs KANGAL_SPEED_DIR, KANGAL_SPEED_PAIR and an optimized build"]
fn large_doc_pair_steps() {
    use kangal_kernel::{boolean, interrupt, measure};
    let Some(ws) = opened() else { return };
    let Ok(pair) = std::env::var("KANGAL_SPEED_PAIR") else {
        return;
    };
    let p = ws.cx.doc.product().unwrap();
    let solid = |name: &str| {
        let s = ws.cx.build.shapes.iter().find(|s| {
            p.component(crate::product::part_of(s.feature))
                .is_some_and(|c| c.instance == name)
        });
        s.expect("an instance").solid.clone()
    };
    let (a, b) = pair.split_once(',').expect("two names");
    let (a, b) = (solid(a), solid(b));
    let timed = |what: &str, f: &dyn Fn() -> String| {
        let t = Instant::now();
        let end = t + Duration::from_secs(limit());
        let late: interrupt::Check = std::sync::Arc::new(move || Instant::now() > end);
        let said = interrupt::run(Some(late), f).unwrap_or_else(|_| "STOPPED".to_owned());
        eprintln!("{:>9.2?} {what}: {said}", t.elapsed());
    };
    for s in [&a, &b] {
        timed("sags", &|| {
            let mesh = kangal_kernel::tess::tessellate(s);
            let sags = measure::triangle_sags(s, &mesh, kangal_kernel::CIRCLE_SEGMENTS);
            let most = sags.iter().copied().fold(0.0, f64::max);
            let sum: f64 = sags.iter().sum();
            format!("at most {most:.4}, mean {:.5}", sum / sags.len() as f64)
        });
    }
    for _ in 0..2 {
        timed("distance", &|| {
            format!("{:?}", measure::solids_within(&a, &b, 0.4))
        });
    }
    for s in [&a, &b] {
        timed("check", &|| {
            format!("{:?}", kangal_kernel::check_solid(s).is_ok())
        });
    }
    timed("boolean", &|| match boolean::intersect(&a, &b) {
        Ok(r) => format!("{:?}", r.solid().and_then(measure::solid_properties)),
        Err(e) => format!("{e:?}"),
    });
}

/// Apply of the Check Clash dialog on the whole product.
#[test]
#[ignore = "timing: needs KANGAL_SPEED_DIR and an optimized build"]
fn large_doc_clash() {
    use crate::command::FieldValue;
    let Some(mut ws) = opened() else { return };
    assert!(ws.run("asm_clash"));
    let t = Instant::now();
    ws.set_field("f_clash_apply", FieldValue::Button { enabled: true });
    eprintln!("clash of the product: {:.2?}", t.elapsed());
    for r in ws.list_rows("f_clash_results") {
        eprintln!("  {}", ws.list_row_text(&r));
    }
}

/// Every part of the folder opened alone, longest first: what bounds the
/// opening of the product however many threads there are.
#[test]
#[ignore = "timing: needs KANGAL_SPEED_DIR and an optimized build"]
fn large_doc_parts() {
    let Some((disk, product)) = folder() else {
        return;
    };
    let mut times: Vec<(Duration, String)> = disk
        .files
        .iter()
        .filter(|(at, _)| **at != product)
        .map(|(at, text)| {
            let mut ws = Workspace::empty();
            let t = Instant::now();
            assert!(ws.opened(text, Some(at.clone())), "{:?}", ws.error);
            (t.elapsed(), at.clone())
        })
        .collect();
    times.sort();
    for (t, at) in times.iter().rev() {
        eprintln!("{t:>9.2?} {at}");
    }
}

/// The length of a projected piece.
fn length(p: &kangal_kernel::draw2d::Prim) -> f64 {
    use kangal_kernel::draw2d::Prim;
    match p {
        Prim::Line { a, b } => a.distance(*b),
        Prim::Circle { radius, .. } => std::f64::consts::TAU * radius,
        Prim::Arc {
            radius, start, end, ..
        } => radius * (end - start).rem_euclid(std::f64::consts::TAU),
        Prim::Polyline { points, .. } => points.windows(2).map(|w| w[0].distance(w[1])).sum(),
        _ => 0.0,
    }
}

/// Four views (front, top, side, isometric, with hidden lines) of every
/// part, each solid once.
#[test]
#[ignore = "timing: needs KANGAL_SPEED_DIR and an optimized build"]
fn large_doc_views() {
    use glam::DVec3;
    use kangal_kernel::hlr::{project, HlrOptions, ViewFrame};
    let Some(ws) = opened() else { return };
    let p = ws.cx.doc.product().unwrap();
    let mut seen = std::collections::BTreeSet::new();
    for s in &ws.cx.build.shapes {
        let c = p.component(crate::product::part_of(s.feature));
        let name = c.map_or_else(String::new, |c| c.instance.clone());
        if !seen.insert(name.split('.').next().unwrap_or("").to_owned()) {
            continue;
        }
        for (look, up) in [
            (DVec3::Y, DVec3::Z),
            (-DVec3::Z, DVec3::Y),
            (-DVec3::X, DVec3::Z),
            (DVec3::new(-1.0, 1.0, -1.0).normalize(), DVec3::Z),
        ] {
            let x = look.cross(up).normalize();
            let frame = ViewFrame {
                origin: DVec3::ZERO,
                x,
                y: x.cross(look),
            };
            let t = Instant::now();
            let said = match project(
                &[&s.solid],
                &frame,
                &HlrOptions {
                    hidden: true,
                    smooth: false,
                },
            ) {
                Ok(e) => {
                    let seen = e.iter().filter(|e| e.visible).count();
                    let length: f64 = e
                        .iter()
                        .filter(|e| e.visible)
                        .map(|e| length(&e.prim))
                        .sum();
                    format!("{} edges, {seen} seen, {length:.6} mm", e.len())
                }
                Err(e) => format!("{e:?}"),
            };
            eprintln!("{:>9.2?} {name} {look}: {said}", t.elapsed());
        }
    }
}
