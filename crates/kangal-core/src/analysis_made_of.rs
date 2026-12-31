// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a solution was computed from, one by one, and what of it changed
//! since (docs/design/analysis-document.md, "What changed"). Whether a
//! solution holds is a matter of its stamp alone (analysis_stamp.rs): this
//! only finds the words for it, and says nothing where it finds none.

use crate::analysis::{Analysis, ItemId, MadeKind, MadeOf, Study, Support};
use crate::analysis_bodies as bodies;
use crate::analysis_item_words as words;
use crate::analysis_source::{Source, Sources};
use crate::analysis_stamp::{by_itself, material_values, mesh_details, mesh_values, stamp};
use crate::analysis_stamp::{laid_values, own_state, passes_in_flow};
use crate::analysis_state::{material, Status};
use crate::drawing::fingerprint;
use crate::i18n::{tr, Lang};
use crate::material::Material;
use crate::units::NumberFormat;
use serde::Serialize;

/// So many changes are named; of more it is said how many.
const NAMED: usize = 5;

/// Something a solution was computed from that is another now.
#[derive(Clone, Debug, PartialEq)]
pub struct Change {
    pub what: MadeKind,
    /// The restraint, load, connection, body or study it is.
    pub item: Option<ItemId>,
    /// `Pressure.1 (was 1 MPa, is 2 MPa)`.
    pub text: String,
}

fn print(what: &impl Serialize) -> String {
    fingerprint(&serde_json::to_string(what).unwrap_or_default())
}

/// The faces and edges `supports` and the groups `groups` stand on.
fn on(a: &Analysis, supports: &[Support], groups: &[ItemId]) -> impl Serialize {
    let of = |s: &Support| (s.shown(), s.face, s.edge.clone());
    let all = a.with_groups(supports, groups);
    all.iter().map(of).collect::<Vec<_>>()
}

fn of_material(
    a: &Analysis,
    study: &Study,
    m: Option<&Material>,
    item: Option<ItemId>,
    of: &str,
) -> MadeOf {
    MadeOf {
        what: MadeKind::Material,
        item,
        name: of.to_owned(),
        print: fingerprint(&material_values(study, m, a.temperature)),
        value: m.map_or_else(String::new, |m| m.name.clone()),
    }
}

/// The shape, the material and the mesh of what `study` is computed on.
fn of_bodies(a: &Analysis, study: &Study, source: &Source, out: &mut Vec<MadeOf>) {
    let sized = study.kind.is_sized() && (study.needs_mesh() || study.slice.is_some());
    let reads = study.kind.reads_material();
    let mesh = |m: &crate::analysis::MeshPart, item| MadeOf {
        what: MadeKind::Mesh,
        item,
        name: m.name.clone(),
        print: fingerprint(&(print(&mesh_values(a, m)) + &mesh_details(m))),
        value: String::new(),
    };
    if !bodies::is_structure(a) {
        let own = a.mesh_of(study);
        let body = source.solid(own.body).map(|s| s.feature);
        let name = source.link.name.clone();
        out.push(MadeOf {
            what: MadeKind::Geometry,
            item: None,
            name: name.clone(),
            print: fingerprint(&format!("{} {body:?}", source.fingerprint)),
            value: String::new(),
        });
        if reads {
            let m = material(a, study, source);
            out.push(of_material(a, study, m.as_deref(), None, &name));
        }
        out.extend(sized.then(|| mesh(own, None)));
        return;
    }
    for t in bodies::taking(a, source) {
        let (item, name) = (Some(t.entry.id), &t.entry.name);
        let placed = source.placed_as(t.solid.feature).map(|p| &p.fingerprint);
        out.push(MadeOf {
            what: MadeKind::Geometry,
            item,
            name: name.clone(),
            print: fingerprint(&format!("{placed:?}")),
            value: String::new(),
        });
        if reads {
            let m = bodies::material_of_body(a, study, source, t.entry);
            let mut made = of_material(a, study, m.as_deref(), item, name);
            let laid = laid_values(a, study, source, t.entry);
            if !laid.is_empty() {
                made.print = fingerprint(&(made.print + &laid));
            }
            if study.kind.takes_own_state() && t.entry.has_own_state() {
                made.print = fingerprint(&(made.print + &own_state(t.entry)));
            }
            out.push(made);
        }
        out.extend(sized.then(|| mesh(&bodies::mesh_of_body(a, study, t.entry), item)));
    }
}

/// The connections that count for `study`.
fn of_connections(a: &Analysis, study: &Study, source: &Source, out: &mut Vec<MadeOf>) {
    // How bodies hold on to each other does not count in a flow, only what lets its
    // heat through.
    let flows = study.kind.flowing().is_some();
    if (flows && !passes_in_flow(study)) || !bodies::is_structure(a) {
        return;
    }
    let taking = bodies::taking(a, source);
    let joins = bodies::joining(a, &taking).into_iter();
    for j in joins.filter(|j| !flows || !j.connection.heat.is_usual()) {
        let c = j.connection;
        let sides = [&c.first, &c.second].map(|s| on(a, &s.faces, &s.groups));
        let line = on(a, &c.line, &[]);
        let how = (c.behaviour, c.start, c.reach, c.has_same_size());
        out.push(MadeOf {
            what: MadeKind::Connection,
            item: Some(c.id),
            name: c.name.clone(),
            print: match (c.most_friction, c.wear, c.enters) {
                (most, None, None) if c.has_same_mesh() => {
                    let rest = (c.heat, c.contact_resistance, most, "same mesh");
                    print(&(sides, line, how, rest))
                }
                (None, None, None) => print(&(sides, line, how, c.heat, c.contact_resistance)),
                (most, None, None) => {
                    print(&(sides, line, how, c.heat, c.contact_resistance, most))
                }
                more if c.has_same_mesh() => {
                    let rest = (c.heat, c.contact_resistance, more, "same mesh");
                    print(&(sides, line, how, rest))
                }
                more => print(&(sides, line, how, c.heat, c.contact_resistance, more)),
            },
            value: String::new(),
        });
    }
}

/// What `study` is computed from now, its values in the units of `f`.
#[doc(hidden)]
pub fn made_of(
    a: &Analysis,
    study: &Study,
    source: &Source,
    lang: Lang,
    f: &NumberFormat,
) -> Vec<MadeOf> {
    let mut out = Vec::new();
    if study.needs_bodies() {
        of_bodies(a, study, source, &mut out);
        of_connections(a, study, source, &mut out);
    }
    out.extend(study.restraints.iter().map(|i| MadeOf {
        what: MadeKind::Restraint,
        item: Some(i.id),
        name: i.name.clone(),
        print: print(&(on(a, &i.supports, &i.groups), i.what, &i.over_time)),
        value: words::restraint(lang, &i.what, f),
    }));
    out.extend(study.loads.iter().map(|i| MadeOf {
        what: MadeKind::Load,
        item: Some(i.id),
        name: i.name.clone(),
        print: match &i.varies {
            None => print(&(on(a, &i.supports, &i.groups), i.what, &i.over_time)),
            own => print(&(on(a, &i.supports, &i.groups), i.what, own)),
        },
        value: words::load_item(lang, i, f),
    }));
    let form = study.kind.form().and_then(|f| f.of.list.as_ref());
    let mut entries = form.map_or_else(String::new, |l| l.stamp(&study.entries));
    if let Some(r) = study.refine.filter(|r| r.has_more()) {
        entries += &format!("{r:?}");
    }
    let refine = study.refine.map(|r| (r.target, r.passes));
    let own =
        (study.kind.about().settings)(study.kind) + &study.steps_print(a) + &study.swings_print();
    let own = own + &study.scheme_print();
    let sliced = study.slice.map_or_else(String::new, |s| s.stamp());
    out.push(MadeOf {
        what: MadeKind::Settings,
        item: None,
        name: study.name.clone(),
        print: print(&(own + &sliced, refine, &study.curve, entries)),
        value: String::new(),
    });
    for input in &study.inputs {
        let Some(from) = a.study(input.from) else {
            continue;
        };
        let mut how = format!("{:?} {:?}", input.moment, input.free_at);
        if input.by_place {
            how += " by place";
        }
        let now = stamp(a, from, source);
        out.push(MadeOf {
            what: MadeKind::Input,
            item: Some(from.id),
            name: from.name.clone(),
            print: print(&(&input.what, now, input.factor, how, input.both_ways)),
            value: String::new(),
        });
    }
    if !study.back.is_empty() {
        let alone = a.without_back();
        for b in &study.back {
            let now = by_itself(&alone, b.from, source);
            let how = (b.limit, b.most, b.way, b.part);
            out.push(MadeOf {
                what: MadeKind::Input,
                item: Some(b.from),
                name: a.study(b.from).map_or_else(String::new, |s| s.name.clone()),
                print: print(&(&b.what, now, how)),
                value: String::new(),
            });
        }
    }
    out
}

/// What changed from `then` to `now`, in words.
pub fn between(then: &[MadeOf], now: &[MadeOf], lang: Lang) -> Vec<Change> {
    let find = |all: &[MadeOf], m: &MadeOf| all.iter().find(|o| m.is_same_thing(o)).cloned();
    // Its material, mesh and settings come and go with a body or a study.
    let alone = |m: &&MadeOf| {
        !matches!(
            m.what,
            MadeKind::Material | MadeKind::Mesh | MadeKind::Settings
        )
    };
    let change = |m: &MadeOf, text| Change {
        what: m.what,
        item: m.item,
        text,
    };
    let with = |key, name: &str| tr(lang, key).replacen("{}", name, 1);
    let mut out = Vec::new();
    for m in now {
        let Some(was) = find(then, m) else {
            continue;
        };
        if was.print == m.print {
            continue;
        }
        let mut text = match m.what {
            MadeKind::Material => with("ana_changed_material", &m.name),
            MadeKind::Settings => with("ana_changed_settings", &m.name),
            _ => m.name.clone(),
        };
        if was.value != m.value && !was.value.is_empty() && !m.value.is_empty() {
            text += " ";
            text += &with("ana_changed_from", &was.value).replacen("{}", &m.value, 1);
        }
        out.push(change(m, text));
    }
    let new = now.iter().filter(alone);
    let new = new.filter(|m| find(then, m).is_none());
    out.extend(new.map(|m| change(m, with("ana_changed_new", &m.name))));
    let gone = then.iter().filter(alone);
    let gone = gone.filter(|m| find(now, m).is_none());
    out.extend(gone.map(|m| change(m, with("ana_changed_gone", &m.name))));
    out
}

/// What changed since the solution of `study` was computed; nothing when it
/// holds, was never computed or was kept without what it was made of.
pub fn changes(
    a: &Analysis,
    study: &Study,
    source: &Source,
    lang: Lang,
    f: &NumberFormat,
) -> Vec<Change> {
    let solution = study.solution.as_ref();
    let Some(s) = solution.filter(|s| !s.made_of.is_empty()) else {
        return Vec::new();
    };
    if s.stamp == stamp(a, study, source) {
        return Vec::new();
    }
    // Kept with a point, so compared with one.
    let now = made_of(a, study, source, lang, &f.with_point());
    between(&s.made_of, &now, lang)
}

/// `status` of `study` in words, with what changed when it is out of date.
pub fn status_text(
    a: &Analysis,
    study: &Study,
    sources: &Sources,
    status: &Status,
    lang: Lang,
    f: &NumberFormat,
) -> String {
    let source = sources.source.as_ref();
    let source = source.filter(|_| *status == Status::OutOfDate { computed: true });
    let all = source.map_or_else(Vec::new, |s| changes(a, study, s, lang, f));
    if all.is_empty() {
        return status.text(lang);
    }
    let named = all.iter().take(NAMED).map(|c| c.text.as_str());
    let mut list = named.collect::<Vec<_>>().join("; ");
    if let Some(more) = all.len().checked_sub(NAMED).filter(|n| *n > 0) {
        list += "; ";
        list += &tr(lang, "ana_changed_more").replace("{}", &more.to_string());
    }
    tr(lang, "ana_status_changed_by").replace("{}", &list)
}
