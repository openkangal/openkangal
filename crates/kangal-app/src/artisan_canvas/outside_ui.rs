// SPDX-License-Identifier: AGPL-3.0-or-later
//! The window Ports and Settings of a cluster (docs/design/artisan-core.md
//! §19): what the closed block shows of the blocks inside, by which name and
//! in which order. Every change is one `ClusterEdit::Outside`.

use super::inspector::{text_cell, Buffers};
use super::*;
use eframe::egui::RichText;
use kangal_core::artisan_cluster::{ClusterEdit, Definition, Inner, Outlet, Setting};

const NAME: f32 = 150.0;
const ROW: f32 = 24.0;

/// The open window.
#[derive(Debug)]
pub(super) struct Outside {
    node: NodeId,
    bufs: Buffers,
}

/// What a row does to its list.
enum Change {
    Name(usize, String),
    Up(usize),
    Out(usize),
}

/// A list of what is shown: a line for each with its name, and where it is
/// inside.
fn list(
    ui: &mut egui::Ui,
    lang: Lang,
    bufs: &mut Buffers,
    title: &str,
    rows: &[(String, String)],
) -> Option<Change> {
    let mut change = None;
    let heading = ui.label(RichText::new(tr(lang, title)).strong()).id;
    if rows.is_empty() {
        ui.weak(tr(lang, "ak_none"));
    }
    for (k, (name, inside)) in rows.iter().enumerate() {
        ui.horizontal(|ui| {
            ui.allocate_ui(egui::vec2(NAME, ROW), |ui| {
                let key = format!("{title}:{k}:{inside}");
                let new = text_cell(ui, bufs, key, name, heading);
                if let Some(new) = new {
                    change = Some(Change::Name(k, new.trim().to_owned()));
                }
            });
            let up = ui.add_enabled(k > 0, egui::Button::new("\u{2191}").small());
            if up.on_hover_text(tr(lang, "ak_up")).clicked() {
                change = Some(Change::Up(k));
            }
            let out = ui.small_button("\u{d7}");
            if out.on_hover_text(tr(lang, "ak_out")).clicked() {
                change = Some(Change::Out(k));
            }
            ui.weak(inside);
        });
    }
    change
}

/// Does `change` to `all`.
fn apply<T>(all: &mut Vec<T>, change: Change, name: fn(&mut T) -> &mut String) {
    match change {
        Change::Name(k, new) => *name(&mut all[k]) = new,
        Change::Up(k) => all.swap(k - 1, k),
        Change::Out(k) => {
            all.remove(k);
        }
    }
}

/// A drop-down of what can be shown too; the place of the one chosen.
fn add(ui: &mut egui::Ui, lang: Lang, id: &str, offered: Vec<String>) -> Option<usize> {
    let mut chosen = None;
    ui.add_enabled_ui(!offered.is_empty(), |ui| {
        egui::ComboBox::from_id_salt(("artisan_outside", id))
            .selected_text(tr(lang, "ak_add"))
            .show_ui(ui, |ui| {
                for (k, name) in offered.iter().enumerate() {
                    if ui.selectable_label(false, name).clicked() {
                        chosen = Some(k);
                    }
                }
            });
    });
    chosen
}

/// Where in the cluster something is: `Circle #3 radius`.
fn place(d: &Definition, node: NodeId, what: &str) -> String {
    let title = d.node(node).map_or_else(String::new, |n| d.title(n));
    format!("{title} #{node} {what}")
}

fn what(of: &Inner) -> &str {
    match of {
        Inner::Option(name) | Inner::Input(name) => name,
    }
}

/// The three lists; the definition with what was changed.
fn lists(ui: &mut egui::Ui, lang: Lang, bufs: &mut Buffers, d: &Definition) -> Option<Definition> {
    let mut new = d.clone();
    let mut changed = false;
    let offered = d.offered();
    let names = |l: &[Outlet]| l.iter().map(|o| o.name.clone()).collect::<Vec<_>>();
    let ports = |l: &[Outlet]| -> Vec<(String, String)> {
        let row = |o: &Outlet| (o.name.clone(), place(d, o.port.node, &o.port.port));
        l.iter().map(row).collect()
    };
    let sides = [
        ("ac_inputs", &mut new.inputs, &d.inputs, offered.inputs),
        ("ac_outputs", &mut new.outputs, &d.outputs, offered.outputs),
    ];
    for (title, own, shown, free) in sides {
        if let Some(change) = list(ui, lang, bufs, title, &ports(shown)) {
            apply(own, change, |o| &mut o.name);
            changed = true;
        }
        if let Some(k) = add(ui, lang, title, names(&free)) {
            own.push(free[k].clone());
            changed = true;
        }
        ui.separator();
    }
    let rows: Vec<(String, String)> = (d.settings.iter())
        .map(|s| (s.name.clone(), place(d, s.node, what(&s.of))))
        .collect();
    if let Some(change) = list(ui, lang, bufs, "ak_settings", &rows) {
        apply(&mut new.settings, change, |s: &mut Setting| &mut s.name);
        changed = true;
    }
    let free = offered.settings;
    let names = free.iter().map(|s| s.name.clone()).collect();
    if let Some(k) = add(ui, lang, "ak_settings", names) {
        new.settings.push(free[k].clone());
        changed = true;
    }
    changed.then_some(new)
}

impl ArtisanCanvas {
    pub(super) fn open_outside(&mut self, node: NodeId) {
        self.outside = Some(Outside {
            node,
            bufs: Buffers::default(),
        });
    }

    /// The window, while it is open.
    pub(super) fn show_outside(
        &mut self,
        ui: &egui::Ui,
        lang: Lang,
        graph: &GraphDoc,
        batches: &mut Vec<Vec<ArtisanEdit>>,
    ) {
        let Some(window) = &mut self.outside else {
            return;
        };
        let node = window.node;
        let Some(d) = graph.graph.node(node).and_then(Definition::of) else {
            self.outside = None;
            return;
        };
        let (mut open, mut new) = (true, None);
        egui::Window::new(tr(lang, "ak_outside"))
            .id(egui::Id::unique("artisan_outside"))
            .open(&mut open)
            .default_size([420.0, 460.0])
            .default_pos(self.rect.left_top() + egui::vec2(40.0, 40.0))
            .show(ui.ctx(), |ui| {
                ui.weak(tr(lang, "ak_outside_tip"));
                let scroll = egui::ScrollArea::vertical();
                scroll.show(ui, |ui| new = lists(ui, lang, &mut window.bufs, &d));
            });
        if let Some(d) = new {
            let change = ClusterEdit::Outside {
                node,
                inputs: d.inputs,
                outputs: d.outputs,
                settings: d.settings,
            };
            batches.push(vec![ArtisanEdit::Cluster { change }]);
        }
        if !open {
            self.outside = None;
        }
    }
}
