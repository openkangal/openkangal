// SPDX-License-Identifier: AGPL-3.0-or-later
//! Products of a bracket, a shaft and a bolt, and the files they are saved in
//! and read from: the helpers of the tests of products and of file management.

use crate::command::{FieldValue, FileRequest};
use crate::doc::FeatureId;
use crate::naming::SubRef;
use crate::product::{self, view_id, ComponentId};
use crate::session::Session;
use crate::workbench::WorkbenchId;
use crate::workspace::{DocumentId, Workspace};
use glam::{DVec2, DVec3};
use std::collections::BTreeMap;

pub(crate) fn id_of(s: &Session, name: &str) -> FeatureId {
    s.cx.doc
        .state
        .features
        .iter()
        .find(|f| f.name == name)
        .unwrap_or_else(|| panic!("no feature {name}"))
        .id
}

/// The face of the main body facing +z, highest.
pub(crate) fn top_face(s: &Session) -> (FeatureId, usize) {
    let shape = &s.cx.build.shapes[0];
    let mut best: Option<(usize, f64)> = None;
    for (i, f) in shape.solid.faces.iter().enumerate() {
        if let Some(p) = f.plane() {
            if p.x.cross(p.y).z > 0.99 && best.is_none_or(|b| p.origin.z > b.1 + 1e-9) {
                best = Some((i, p.origin.z));
            }
        }
    }
    (shape.feature, best.expect("a face up").0)
}

/// A sketch on the xy plane (or the top face), a profile drawn by `draw`,
/// padded `length`.
pub(crate) fn pad(s: &mut Session, on_top: bool, draw: impl FnOnce(&mut Session), length: f64) {
    assert!(s.run("sketch"));
    if on_top {
        let (f, face) = top_face(s);
        s.click_sub(f, SubRef::Face(face), false);
    } else {
        s.click(id_of(s, "xy plane"), false);
    }
    assert_eq!(s.cx.workbench, WorkbenchId::Sketcher);
    draw(s);
    assert!(s.run("exit_sketch"));
    assert!(s.run("pad"));
    s.set_field("f_length", FieldValue::Length(length));
    s.ok();
    assert!(s.error.is_none(), "{:?}", s.error);
}

pub(crate) fn rectangle(a: DVec2, b: DVec2) -> impl FnOnce(&mut Session) {
    move |s: &mut Session| {
        assert!(s.run("rectangle"));
        s.point(a, 0.0);
        s.point(b, 0.0);
    }
}

pub(crate) fn circle(c: DVec2, r: f64) -> impl FnOnce(&mut Session) {
    move |s: &mut Session| {
        assert!(s.run("circle"));
        s.point(c, 0.0);
        s.point(c + DVec2::new(r, 0.0), 0.0);
    }
}

/// An L bracket: a 60 x 40 x 8 plate with a 8 x 40 x 30 upright.
pub(crate) fn bracket(s: &mut Session) {
    pad(
        s,
        false,
        rectangle(DVec2::ZERO, DVec2::new(60.0, 40.0)),
        8.0,
    );
    pad(s, true, rectangle(DVec2::ZERO, DVec2::new(8.0, 40.0)), 30.0);
}

/// A shaft: 10 mm diameter, 80 long, with a 16 mm collar 5 long.
pub(crate) fn shaft(s: &mut Session) {
    pad(s, false, circle(DVec2::ZERO, 8.0), 5.0);
    pad(s, true, circle(DVec2::ZERO, 5.0), 80.0);
}

/// A bolt: a 16 mm head 6 high and an 8 mm shank 30 long.
pub(crate) fn bolt(s: &mut Session) {
    pad(s, false, circle(DVec2::ZERO, 8.0), 6.0);
    pad(s, true, circle(DVec2::ZERO, 4.0), 30.0);
}

pub(crate) fn bounds(shapes: &[crate::build::Shape]) -> (DVec3, DVec3) {
    shapes
        .iter()
        .filter_map(|s| s.mesh.bounds())
        .reduce(|(lo, hi), (l, h)| (lo.min(l), hi.max(h)))
        .expect("something shown")
}

pub(crate) fn near(a: DVec3, b: DVec3) {
    assert!((a - b).length() < 1e-6, "{a} vs {b}");
}

/// Plays the front end over a set of files in memory: saves where asked
/// (`save_as` for a document never saved), finds linked documents by
/// their candidates, then by the files in the folder.
pub(crate) struct Disk {
    pub(crate) files: BTreeMap<String, String>,
    pub(crate) save_as: Vec<String>,
    /// The vaults by their folder (the stores share their contents).
    pub(crate) vaults: BTreeMap<String, kangal_vault::MemoryStore>,
    /// The folders asked for, and one that cannot be made.
    pub(crate) folders: Vec<String>,
    pub(crate) refused: Option<String>,
}

impl Disk {
    /// Files and folders in `folder`, as a disk lists them.
    fn inside(&self, folder: &str) -> Vec<String> {
        let keys = self.files.keys();
        let mut inside: Vec<String> = keys
            .filter_map(|k| {
                let rest = k.strip_prefix(folder)?.strip_prefix('/')?;
                let end = rest.find('/').unwrap_or(rest.len());
                Some(k[..folder.len() + 1 + end].to_owned())
            })
            .collect();
        inside.dedup();
        inside
    }

    pub(crate) fn new() -> Disk {
        Disk {
            files: BTreeMap::new(),
            save_as: Vec::new(),
            vaults: BTreeMap::new(),
            folders: Vec::new(),
            refused: None,
        }
    }

    pub(crate) fn serve(&mut self, ws: &mut Workspace) {
        for _ in 0..64 {
            match ws.take_file_request() {
                None => return,
                Some(FileRequest::Save { location }) => {
                    let own = location.as_ref().and_then(|l| self.files.get(l));
                    if !ws.may_save(own.map(|t| t.clone().into_bytes())) {
                        continue;
                    }
                    let at = location.unwrap_or_else(|| self.save_as.remove(0));
                    let text = ws.file_session().document_text();
                    self.files.insert(at.clone(), text);
                    ws.saved(at);
                }
                Some(FileRequest::SaveNew { location }) => {
                    let at = product::free_location(&location, |l| self.files.contains_key(l));
                    let text = ws.file_session().document_text();
                    self.files.insert(at.clone(), text);
                    ws.saved(at);
                }
                Some(FileRequest::Find {
                    candidates, folder, ..
                }) => {
                    let files = &self.files;
                    ws.find_with(
                        &candidates,
                        folder.as_deref(),
                        |l| files.get(l).cloned(),
                        |f| self.inside(f),
                    );
                }
                Some(FileRequest::BlockLibrary { folder }) => {
                    let files = &self.files;
                    ws.read_block_library(&folder, |l| files.get(l).cloned(), |f| self.inside(f));
                }
                Some(FileRequest::OwnParts { folder }) => {
                    let files = &self.files;
                    ws.read_own_parts(&folder, |l| files.get(l).cloned(), |f| self.inside(f));
                }
                Some(FileRequest::LookAt { location }) => {
                    let there = self.files.get(&location).cloned();
                    ws.looked_at(&location, there.as_deref());
                }
                Some(FileRequest::DrawingsBeside { folder }) => {
                    let files = &self.files;
                    ws.read_drawings(&folder, |l| files.get(l).cloned(), |f| self.inside(f));
                }
                Some(FileRequest::ReadComponents { locations }) => {
                    let read = |l: String| Some((self.files.get(&l)?.clone(), Some(l)));
                    let files = locations.into_iter().filter_map(read).collect();
                    ws.component_files(files);
                }
                Some(FileRequest::WriteFiles { files }) => {
                    for (at, text) in files {
                        self.files.insert(at, text);
                    }
                }
                Some(FileRequest::PrepareFolders { folders }) => {
                    let refused = folders.iter().find(|f| self.refused.as_ref() == Some(f));
                    let ready = refused.map_or(Ok(()), |f| Err(format!("{f}: access denied")));
                    if ready.is_ok() {
                        self.folders.extend(folders);
                    }
                    ws.folders_ready(ready);
                }
                Some(FileRequest::OpenVault { directory, create }) => {
                    if !create && !self.vaults.contains_key(&directory) {
                        ws.vault_failed("not a folder");
                    } else {
                        let store = self.vaults.entry(directory.clone()).or_default().clone();
                        let _ = ws.attach_vault(Box::new(store), &directory, create);
                    }
                }
                Some(other) => panic!("unexpected request {other:?}"),
            }
        }
        panic!("the front end was asked for work without end");
    }
}

pub(crate) fn instances(ws: &Workspace, doc: DocumentId) -> Vec<String> {
    ws.components(doc).into_iter().map(|c| c.instance).collect()
}

/// The parts made one by one, saved in /work/parts.
pub(crate) fn saved_parts(disk: &mut Disk) -> Workspace {
    let mut ws = Workspace::empty();
    for (name, make) in [
        ("Bracket", bracket as fn(&mut Session)),
        ("Shaft", shaft),
        ("Bolt", bolt),
    ] {
        ws.new_document();
        make(&mut ws);
        disk.save_as.push(format!("/work/parts/{name}.kpart"));
        assert!(ws.run("save"));
        disk.serve(&mut ws);
        assert_eq!(ws.cx.doc.state.name, name);
    }
    ws
}

/// Runs New Part, New Product or New Component into the product itself
/// unless something is selected; the component made.
pub(crate) fn new_in(ws: &mut Workspace, id: &str) -> product::ComponentId {
    if ws.cx.selection.is_empty() {
        ws.click(product::root_item(), false);
    }
    assert!(ws.run(id));
    assert!(ws.error.is_none(), "{:?}", ws.error);
    let doc = ws.active_document().unwrap();
    ws.components(doc).iter().map(|c| c.id).max().expect("made")
}

pub(crate) fn insert(ws: &mut Workspace, disk: &Disk, files: &[&str]) -> usize {
    // Into the product itself unless something is selected.
    if ws.cx.selection.is_empty() {
        ws.click(crate::product::root_item(), false);
    }
    assert!(ws.run("asm_existing_component"));
    assert_eq!(ws.take_file_request(), Some(FileRequest::OpenComponents));
    ws.component_files(
        files
            .iter()
            .map(|f| (disk.files[*f].clone(), Some(f.to_string())))
            .collect(),
    )
}

/// A 20 x 20 x 10 block.
pub(crate) fn block(s: &mut Session) {
    pad(
        s,
        false,
        rectangle(DVec2::ZERO, DVec2::new(20.0, 20.0)),
        10.0,
    );
}

/// A product of the parts `files` (made by `parts`), each moved to its
/// position in `at`.
pub(crate) fn product_of(
    parts: &[(&str, fn(&mut Session))],
    files: &[&str],
    at: &[DVec3],
) -> (Workspace, Vec<ComponentId>) {
    let mut disk = Disk::new();
    let mut ws = Workspace::empty();
    for (name, make) in parts {
        ws.new_document();
        make(&mut ws);
        disk.save_as.push(format!("/work/parts/{name}.kpart"));
        assert!(ws.run("save"));
        disk.serve(&mut ws);
    }
    assert!(ws.run("new_product"));
    let p = ws.active_document().unwrap();
    assert_eq!(insert(&mut ws, &disk, files), files.len());
    let ids: Vec<ComponentId> = ws.components(p).iter().map(|c| c.id).collect();
    for (c, to) in ids.iter().zip(at) {
        move_to(&mut ws, *c, *to);
    }
    ws.sync_products();
    (ws, ids)
}

/// Puts component `c` of the active product at `to` with the compass.
pub(crate) fn move_to(ws: &mut Workspace, c: ComponentId, to: DVec3) {
    ws.click_empty();
    assert!(ws.run("compass_edit"));
    ws.click(view_id(c, 0), false);
    ws.set_field("f_compass_x", FieldValue::Length(to.x));
    ws.set_field("f_compass_y", FieldValue::Length(to.y));
    ws.set_field("f_compass_z", FieldValue::Length(to.z));
    ws.set_field("f_compass_apply", FieldValue::Button { enabled: true });
    assert!(ws.error.is_none(), "{:?}", ws.error);
    ws.ok();
    ws.click_empty();
}
