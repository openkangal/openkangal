// SPDX-License-Identifier: AGPL-3.0-or-later
//! The conditions of a face group that finds its faces by a rule
//! (docs/design/analysis-bodies.md, "Groups"): a list of them, of which all or
//! any have to hold, each also turned round. The rows are those of the one
//! chosen in the list.

use super::analysis_cases::text_row;
use crate::analysis::selection::{EntityKind, EntityRef, Rule, SurfaceShape, Test};
use crate::analysis::ItemId;
use crate::command::{Field, FieldValue, ListRow};

const LIST: &str = "f_ana_rule_conditions";
const ADD: &str = "f_ana_rule_add";
const REMOVE: &str = "f_ana_rule_remove";
const TOGETHER: &str = "f_ana_rule_together";
const TOGETHER_KEYS: &[&str] = &["ana_rule_all_hold", "ana_rule_any_holds"];
const KIND: &str = "f_ana_rule_kind";
const NOT: &str = "f_ana_rule_not";
const SHAPE: &str = "f_ana_rule_shape";
const HOLE: &str = "f_ana_rule_hole";
const HOLE_KEYS: &[&str] = &["ana_rule_hole_or_pin", "ana_rule_hole", "ana_rule_pin"];
const NAME: &str = "f_ana_rule_name";
const MATERIAL: &str = "f_ana_rule_material";
const TOUCHED: &str = "f_ana_rule_touched";
const GROUP: &str = "f_ana_rule_group";

const SHAPES: [SurfaceShape; 6] = [
    SurfaceShape::Plane,
    SurfaceShape::Cylinder,
    SurfaceShape::Cone,
    SurfaceShape::Sphere,
    SurfaceShape::Torus,
    SurfaceShape::Free,
];
const SHAPE_KEYS: &[&str] = &[
    "ana_rule_plane",
    "ana_rule_cylinder",
    "ana_rule_cone",
    "ana_rule_sphere",
    "ana_rule_torus",
    "ana_rule_free_form",
];

/// In the order of [`usual`].
const KINDS: &[&str] = &[
    "ana_rule_is_shape",
    "ana_rule_is_radius",
    "ana_rule_is_facing",
    "ana_rule_is_size",
    "ana_rule_is_on_plane",
    "ana_rule_is_beyond",
    "ana_rule_is_in_box",
    "ana_rule_is_within",
    "ana_rule_is_named",
    "ana_rule_is_of_material",
    "ana_rule_is_touching",
    "ana_rule_is_smooth",
    "ana_rule_is_in_group",
    "ana_rule_is_unused",
];

const UP: [f64; 3] = [0.0, 0.0, 1.0];

/// The condition of kind `index` as it starts.
fn usual(index: usize) -> Test {
    match index {
        0 => Test::Shape {
            shape: SurfaceShape::Plane,
        },
        1 => Test::RadiusBetween {
            min: 0.0,
            max: 5.0,
            hole: Some(true),
        },
        2 => Test::Facing {
            direction: UP,
            angle: 1.0,
        },
        3 => Test::Size {
            min: 0.0,
            max: Some(100.0),
        },
        4 => Test::OnPlane {
            point: [0.0; 3],
            normal: UP,
            tolerance: 1e-3,
        },
        5 => Test::Beyond {
            point: [0.0; 3],
            normal: UP,
        },
        6 => Test::InBox {
            min: [0.0; 3],
            max: [100.0; 3],
        },
        7 => Test::Within {
            point: [0.0; 3],
            axis: UP,
            inner: 0.0,
            outer: 50.0,
            from: 0.0,
            to: 100.0,
        },
        8 => Test::Name {
            pattern: "*".into(),
        },
        9 => Test::Material { name: "*".into() },
        10 => Test::Touching {
            body: "*".into(),
            gap: 0.01,
        },
        11 => Test::TangentTo {
            seeds: Vec::new(),
            angle: 1.0,
        },
        12 => Test::InGroup {
            group: String::new(),
        },
        _ => Test::Free,
    }
}

fn index(test: &Test) -> Option<usize> {
    Some(match test {
        Test::Shape { .. } => 0,
        Test::RadiusBetween { .. } => 1,
        Test::Facing { .. } => 2,
        Test::Size { max: Some(_), .. } => 3,
        Test::OnPlane { .. } => 4,
        Test::Beyond { .. } => 5,
        Test::InBox { .. } => 6,
        Test::Within { .. } => 7,
        Test::Name { .. } => 8,
        Test::Material { .. } => 9,
        Test::Touching { .. } => 10,
        Test::TangentTo { .. } => 11,
        Test::InGroup { .. } => 12,
        Test::Free => 13,
        _ => return None,
    })
}

/// How a number is typed.
#[derive(Clone, Copy)]
enum Typed {
    Length,
    /// Kept in degrees, typed as an angle.
    Angle,
    Number,
}

const FIRST: [&str; 3] = ["f_ana_rule_x1", "f_ana_rule_y1", "f_ana_rule_z1"];
const SECOND: [&str; 3] = ["f_ana_rule_x2", "f_ana_rule_y2", "f_ana_rule_z2"];
const PLACE: [&str; 3] = [
    "f_ana_rule_place_x",
    "f_ana_rule_place_y",
    "f_ana_rule_place_z",
];
const ALONG: [&str; 3] = [
    "f_ana_rule_along_x",
    "f_ana_rule_along_y",
    "f_ana_rule_along_z",
];

type Numbers<'t> = Vec<(&'static str, Typed, &'t mut f64)>;

fn three<'t>(keys: [&'static str; 3], typed: Typed, v: &'t mut [f64; 3], out: &mut Numbers<'t>) {
    out.extend(keys.into_iter().zip(v).map(|(k, v)| (k, typed, v)));
}

/// The numbers of `test` with their rows.
fn numbers(test: &mut Test) -> Numbers<'_> {
    use Typed::{Angle, Length, Number};
    let mut out: Numbers = Vec::new();
    match test {
        Test::RadiusBetween { min, max, .. } => out.extend([
            ("f_ana_rule_radius_min", Length, min),
            ("f_ana_rule_radius_max", Length, max),
        ]),
        Test::Facing { direction, angle } => {
            three(ALONG, Number, direction, &mut out);
            out.push(("f_ana_rule_angle", Angle, angle));
        }
        Test::Size {
            min,
            max: Some(max),
        } => out.extend([
            ("f_ana_rule_area_min", Number, min),
            ("f_ana_rule_area_max", Number, max),
        ]),
        Test::OnPlane {
            point,
            normal,
            tolerance,
        } => {
            three(PLACE, Length, point, &mut out);
            three(ALONG, Number, normal, &mut out);
            out.push(("f_ana_rule_off", Length, tolerance));
        }
        Test::Beyond { point, normal } => {
            three(PLACE, Length, point, &mut out);
            three(ALONG, Number, normal, &mut out);
        }
        Test::InBox { min, max } => {
            three(FIRST, Length, min, &mut out);
            three(SECOND, Length, max, &mut out);
        }
        Test::Within {
            point,
            axis,
            inner,
            outer,
            from,
            to,
        } => {
            three(PLACE, Length, point, &mut out);
            three(ALONG, Number, axis, &mut out);
            out.extend([
                ("f_ana_rule_radius_min", Length, inner),
                ("f_ana_rule_radius_max", Length, outer),
                ("f_ana_rule_from", Length, from),
                ("f_ana_rule_to", Length, to),
            ]);
        }
        Test::Touching { gap, .. } => out.push(("f_ana_rule_gap", Length, gap)),
        Test::TangentTo { angle, .. } => out.push(("f_ana_rule_angle", Angle, angle)),
        _ => {}
    }
    out
}

fn text_of(test: &mut Test) -> Option<(&'static str, &mut String)> {
    match test {
        Test::Name { pattern } => Some((NAME, pattern)),
        Test::Material { name } => Some((MATERIAL, name)),
        Test::Touching { body, .. } => Some((TOUCHED, body)),
        _ => None,
    }
}

#[derive(Clone, Debug)]
struct Condition {
    turned_round: bool,
    test: Test,
}

/// The conditions of a group.
#[derive(Clone, Debug)]
pub(super) struct Conditions {
    any: bool,
    list: Vec<Condition>,
    chosen: usize,
    /// A rule of another make, from a file or a script: kept as it is until a
    /// condition is added.
    other: Option<Rule>,
    /// The groups a condition can name: those without a rule of their own.
    groups: Vec<(ItemId, String)>,
}

impl Default for Conditions {
    fn default() -> Self {
        let small_hole = Condition {
            turned_round: false,
            test: usual(1),
        };
        Conditions {
            any: false,
            list: vec![small_hole],
            chosen: 0,
            other: None,
            groups: Vec::new(),
        }
    }
}

fn condition(rule: &Rule) -> Option<Condition> {
    let (turned_round, rule) = match rule {
        Rule::Except(all, but) if **all == Rule::Test(Test::All) => (true, &**but),
        rule => (false, rule),
    };
    let Rule::Test(test) = rule else {
        return None;
    };
    index(test)?;
    Some(Condition {
        turned_round,
        test: test.clone(),
    })
}

impl Conditions {
    pub fn of(rule: &Rule) -> Conditions {
        let (any, parts) = match rule {
            Rule::AllOf(parts) => (false, parts.as_slice()),
            Rule::AnyOf(parts) => (true, parts.as_slice()),
            one => (false, std::slice::from_ref(one)),
        };
        let list: Option<Vec<Condition>> = parts.iter().map(condition).collect();
        let known = list.is_some();
        Conditions {
            any,
            list: list.unwrap_or_default(),
            chosen: 0,
            other: (!known).then(|| rule.clone()),
            groups: Vec::new(),
        }
    }

    /// The rule; `picked` are the faces a smooth chain sets out from.
    pub fn rule(&self, picked: &[EntityRef]) -> Option<Rule> {
        if let Some(other) = &self.other {
            return Some(other.clone());
        }
        let of = |c: &Condition| {
            let test = match &c.test {
                Test::TangentTo { angle, .. } => Test::TangentTo {
                    seeds: picked.to_vec(),
                    angle: *angle,
                },
                test => test.clone(),
            };
            match c.turned_round {
                true => Rule::Except(Box::new(Rule::Test(Test::All)), Box::new(Rule::Test(test))),
                false => Rule::Test(test),
            }
        };
        let mut parts: Vec<Rule> = self.list.iter().map(of).collect();
        Some(match (parts.len(), self.any) {
            (0, _) => return None,
            (1, _) => parts.remove(0),
            (_, true) => Rule::AnyOf(parts),
            (_, false) => Rule::AllOf(parts),
        })
    }

    pub fn set_groups(&mut self, groups: Vec<(ItemId, String)>) {
        self.groups = groups;
    }

    fn chosen(&self) -> Option<&Condition> {
        self.list.get(self.chosen)
    }

    pub fn push_rows(&self, out: &mut Vec<Field>) {
        let mut push = |key, value| out.push(Field { key, value });
        let rows = self.rows(LIST).map_or(0, |r| r.len());
        push(
            LIST,
            FieldValue::List {
                rows,
                selected: Some(self.chosen).filter(|_| self.other.is_none()),
            },
        );
        push(ADD, FieldValue::Button { enabled: true });
        let enabled = rows > 1 || self.other.is_some();
        push(REMOVE, FieldValue::Button { enabled });
        if self.list.len() > 1 {
            push(
                TOGETHER,
                FieldValue::Choice {
                    options: TOGETHER_KEYS,
                    selected: usize::from(self.any),
                },
            );
        }
        let Some(own) = self.chosen() else {
            return;
        };
        push(
            KIND,
            FieldValue::Choice {
                options: KINDS,
                selected: index(&own.test).unwrap_or(0),
            },
        );
        match &own.test {
            Test::Shape { shape } => push(
                SHAPE,
                FieldValue::Choice {
                    options: SHAPE_KEYS,
                    selected: SHAPES.iter().position(|s| s == shape).unwrap_or(0),
                },
            ),
            Test::RadiusBetween { hole, .. } => push(
                HOLE,
                FieldValue::Choice {
                    options: HOLE_KEYS,
                    selected: match hole {
                        None => 0,
                        Some(true) => 1,
                        Some(false) => 2,
                    },
                },
            ),
            Test::InGroup { group } => push(
                GROUP,
                FieldValue::List {
                    rows: self.groups.len(),
                    selected: self.groups.iter().position(|g| g.0.to_string() == *group),
                },
            ),
            _ => {}
        }
        let mut test = own.test.clone();
        if let Some((key, _)) = text_of(&mut test) {
            push(key, FieldValue::Edit);
        }
        for (key, typed, v) in numbers(&mut test) {
            push(
                key,
                match typed {
                    Typed::Length => FieldValue::Length(*v),
                    Typed::Angle => FieldValue::Angle(v.to_radians()),
                    Typed::Number => FieldValue::Number(*v),
                },
            );
        }
        push(NOT, FieldValue::Bool(own.turned_round));
    }

    /// The rows of the lists; `None`: it is no list of these.
    pub fn rows(&self, key: &str) -> Option<Vec<ListRow>> {
        match key {
            LIST => Some(match &self.other {
                Some(rule) => vec![text_row(rule.describe(EntityKind::Face))],
                None => {
                    let all = self.list.iter().map(|c| {
                        let rule = Rule::Test(c.test.clone());
                        let text = match &c.test {
                            // Its number says nothing to a person.
                            Test::InGroup { group } => {
                                let own = self.groups.iter().find(|g| g.0.to_string() == *group);
                                format!("all faces of {}", own.map_or("...", |g| g.1.as_str()))
                            }
                            Test::TangentTo { .. } => {
                                "all faces that go on smoothly from the picked ones".to_owned()
                            }
                            _ => rule.describe(EntityKind::Face),
                        };
                        text_row(match c.turned_round {
                            true => format!("not {text}"),
                            false => text,
                        })
                    });
                    all.collect()
                }
            }),
            GROUP => Some(self.groups.iter().map(|g| text_row(g.1.clone())).collect()),
            _ => None,
        }
    }

    /// A click on a row; false: the list is none of these.
    pub fn select_row(&mut self, key: &str, row: Option<usize>) -> bool {
        match (key, row) {
            (LIST, Some(row)) if row < self.list.len() => self.chosen = row,
            (LIST, _) => {}
            (GROUP, row) => {
                let id = row
                    .and_then(|i| self.groups.get(i))
                    .map(|g| g.0.to_string());
                let own = self.list.get_mut(self.chosen);
                if let (Some(id), Some(Test::InGroup { group })) = (id, own.map(|c| &mut c.test)) {
                    *group = id;
                }
            }
            _ => return false,
        }
        true
    }

    /// A button; false: it is none of these.
    pub fn press(&mut self, key: &str) -> bool {
        match key {
            ADD => {
                self.other = None;
                self.list.push(Condition {
                    turned_round: false,
                    test: usual(0),
                });
                self.chosen = self.list.len() - 1;
            }
            REMOVE if self.other.is_some() => {
                *self = Conditions {
                    groups: std::mem::take(&mut self.groups),
                    ..Conditions::default()
                }
            }
            REMOVE if self.list.len() > 1 => {
                self.list.remove(self.chosen);
                self.chosen = self.chosen.min(self.list.len() - 1);
            }
            REMOVE => {}
            _ => return false,
        }
        true
    }

    /// Takes a row; false: it is none of these.
    pub fn set(&mut self, key: &str, value: FieldValue) -> bool {
        if let (TOGETHER, FieldValue::Choice { selected, .. }) = (key, value) {
            self.any = selected == 1;
            return true;
        }
        let Some(own) = self.list.get_mut(self.chosen) else {
            return false;
        };
        match (key, value) {
            (KIND, FieldValue::Choice { selected, .. }) => {
                if index(&own.test) != Some(selected) && selected < KINDS.len() {
                    own.test = usual(selected);
                }
            }
            (NOT, FieldValue::Bool(on)) => own.turned_round = on,
            (SHAPE, FieldValue::Choice { selected, .. }) => {
                if let (Test::Shape { shape }, Some(new)) = (&mut own.test, SHAPES.get(selected)) {
                    *shape = *new;
                }
            }
            (HOLE, FieldValue::Choice { selected, .. }) => {
                if let Test::RadiusBetween { hole, .. } = &mut own.test {
                    *hole = [None, Some(true), Some(false)][selected.min(2)];
                }
            }
            (key, FieldValue::Length(new) | FieldValue::Angle(new) | FieldValue::Number(new))
                if new.is_finite() =>
            {
                let row = numbers(&mut own.test).into_iter().find(|n| n.0 == key);
                let Some((_, typed, v)) = row else {
                    return false;
                };
                *v = match typed {
                    Typed::Angle => new.to_degrees(),
                    _ => new,
                };
            }
            _ => return false,
        }
        true
    }

    pub fn text(&self, key: &str) -> Option<String> {
        let mut test = self.chosen()?.test.clone();
        let (own, text) = text_of(&mut test)?;
        (own == key).then(|| std::mem::take(text))
    }

    /// Takes a typed text; false: it is none of these.
    pub fn set_text(&mut self, key: &str, new: &str) -> bool {
        let own = self.list.get_mut(self.chosen);
        match own.and_then(|c| text_of(&mut c.test)) {
            Some((own, text)) if own == key => {
                *text = new.trim().to_owned();
                true
            }
            _ => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Each kind has its words, and every number row takes a number and shows
    /// it again.
    #[test]
    fn every_condition_takes_its_rows() {
        for kind in 0..KINDS.len() {
            assert_eq!(index(&usual(kind)), Some(kind));
            let mut own = Conditions::default();
            assert!(own.set(
                KIND,
                FieldValue::Choice {
                    options: KINDS,
                    selected: kind,
                }
            ));
            let mut rows = Vec::new();
            own.push_rows(&mut rows);
            for row in rows {
                let new = match row.value {
                    FieldValue::Length(_) => FieldValue::Length(7.5),
                    FieldValue::Angle(_) => FieldValue::Angle(0.25),
                    FieldValue::Number(_) => FieldValue::Number(2.5),
                    _ => continue,
                };
                assert!(own.set(row.key, new), "{}", row.key);
                let mut now = Vec::new();
                own.push_rows(&mut now);
                let shown = now.iter().find(|f| f.key == row.key).unwrap().value;
                let close = match (shown, new) {
                    (FieldValue::Angle(a), FieldValue::Angle(b)) => (a - b).abs() < 1e-12,
                    (a, b) => a == b,
                };
                assert!(close, "{}: {shown:?}", row.key);
            }
        }
    }

    #[test]
    fn a_rule_goes_through_the_dialog_unchanged() {
        let small = Rule::Test(usual(1));
        let named = Rule::Except(
            Box::new(Rule::Test(Test::All)),
            Box::new(Rule::Test(usual(8))),
        );
        for rule in [
            small.clone(),
            named.clone(),
            Rule::AllOf(vec![small.clone(), named.clone()]),
            Rule::AnyOf(vec![named.clone(), small.clone()]),
            // One the rows cannot show is kept.
            Rule::Except(Box::new(small.clone()), Box::new(named)),
        ] {
            assert_eq!(Conditions::of(&rule).rule(&[]), Some(rule));
        }
    }
}
