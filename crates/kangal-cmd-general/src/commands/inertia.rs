// SPDX-License-Identifier: AGPL-3.0-or-later
//! Measure Inertia (INSPECT; SPACE ANALYSIS in a product):
//! the dialog opens at once with its selection box and shows the whole
//! part (or product) until a body (or component) is picked. Volume, area,
//! mass, centre of gravity, the inertia matrix at the centre of gravity and
//! the principal moments and axes; the view shows the centre of gravity
//! and the principal axes. What is computed is `crate::mass`; this is the
//! dialog around it. Under More: several bodies together, another density,
//! and the values about a point, an axis or an axis system
//! (docs/design/general-options.md). Nothing is stored.

use super::absent_rows::{AbsentRows, ABSENT};
use crate::command::{
    more_heading, Command, Cx, Field, FieldValue, Flow, ListRow, Overlay, Pick, Request, SelFilter,
    SelItem, Unit,
};
use crate::doc::FeatureId;
use crate::mass::{self, Inertia};
use crate::material::DEFAULT_DENSITY;
use crate::measure;
use crate::product::{component_at, component_of, is_root_item, view_id};
use crate::welds::Metal;
use glam::{DMat3, DVec3};
use kangal_kernel::geom::Frame;
use kangal_kernel::measure::Unbounded;

/// What the moments are given about, besides the centre of gravity.
#[derive(Clone, Copy, Debug, PartialEq)]
enum About {
    Point(DVec3),
    Axis { origin: DVec3, dir: DVec3 },
    System(Frame),
}

/// The box that holds it.
#[derive(Default)]
struct AboutBox {
    item: Option<SelItem>,
    pick: Option<Pick>,
    about: Option<About>,
    active: bool,
}

const ABOUT: &str = "f_mi_about";

impl AboutBox {
    fn set(&mut self, cx: &Cx, item: Option<SelItem>) {
        self.item = item;
        self.update(cx);
    }

    /// Reads the element again as the model is now; what is no point, axis
    /// or axis system leaves the box empty.
    fn update(&mut self, cx: &Cx) {
        let item = self.item.as_ref();
        self.about = item.and_then(|i| about_of(cx, i));
        self.pick = item
            .filter(|_| self.about.is_some())
            .and_then(|i| measure::pick_of(cx, i));
        if self.pick.is_none() {
            self.item = None;
            self.about = None;
        }
    }
}

fn about_of(cx: &Cx, item: &SelItem) -> Option<About> {
    // An axis system in the tree; its arrows and points are axes and points.
    if let SelItem::Feature(_) = item {
        if let Some(f) = measure::axes_of(&cx.doc, &cx.build, item) {
            return Some(About::System(f));
        }
    }
    match measure::infinite(&measure::element_of(cx, item)?)? {
        Unbounded::Point(p) => Some(About::Point(p)),
        Unbounded::Line { origin, dir } => Some(About::Axis {
            origin,
            dir: dir.try_normalize()?,
        }),
        Unbounded::Plane(_) => None,
    }
}

#[derive(Default)]
pub struct MeasureInertia {
    product: bool,
    /// The body (in a part) or the component or product (in a product)
    /// measured; none: everything shown.
    targets: Vec<FeatureId>,
    /// A pick adds to the ones before (or takes one out) instead of taking
    /// their place.
    several: bool,
    /// Weighed with this density, kg/m³, whatever the materials.
    density: Option<f64>,
    about: AboutBox,
    result: Option<Inertia>,
    /// What of a product the values are without.
    absent: AbsentRows,
    /// Half the size of the measured solids, for the length of the axes.
    size: f64,
}

fn reading(key: &'static str, value: f64, unit: Unit, approx: bool) -> Field {
    Field {
        key,
        value: FieldValue::Reading {
            value,
            unit,
            approx,
        },
    }
}

fn point(key: &'static str, v: glam::DVec3, approx: bool) -> Field {
    Field {
        key,
        value: FieldValue::ReadingPoint {
            v: v.to_array(),
            approx,
        },
    }
}

fn info(key: &'static str, text: &'static str) -> Field {
    Field {
        key,
        value: FieldValue::Info(text),
    }
}

fn heading(key: &'static str) -> Field {
    Field {
        key,
        value: FieldValue::Heading,
    }
}

const MATRIX_KEYS: [&str; 6] = [
    "f_mi_ixx", "f_mi_iyy", "f_mi_izz", "f_mi_ixy", "f_mi_iyz", "f_mi_ixz",
];
const ABOUT_KEYS: [&str; 6] = [
    "f_mi_pxx", "f_mi_pyy", "f_mi_pzz", "f_mi_pxy", "f_mi_pyz", "f_mi_pxz",
];

/// The six values of a symmetric tensor.
fn matrix_rows(keys: &[&'static str; 6], m: &DMat3, approx: bool) -> Vec<Field> {
    let values = [
        m.x_axis.x, m.y_axis.y, m.z_axis.z, m.y_axis.x, m.z_axis.y, m.z_axis.x,
    ];
    keys.iter()
        .zip(values)
        .map(|(key, v)| reading(key, v, Unit::Inertia, approx))
        .collect()
}

impl MeasureInertia {
    fn recompute(&mut self, cx: &Cx) {
        self.absent = AbsentRows::of(cx, &self.targets);
        let result = if self.product {
            let Some(p) = cx.doc.product() else {
                self.result = None;
                return;
            };
            let targets = &self.targets;
            let weights = &cx.constraints.weights;
            let take = |id: FeatureId| {
                let own = component_of(id);
                targets.is_empty()
                    || targets.iter().any(|t| {
                        let c = component_of(*t);
                        is_root_item(*t) || own == c || p.child_in(Some(c), own).is_some()
                    })
            };
            let mut sum = mass::of_product(&cx.build, weights, self.density, take);
            // A weld counts where all that it joins is measured.
            let whole = |m: &&Metal| m.components.iter().all(|c| take(view_id(*c, 0)));
            for metal in cx.constraints.metal.iter().filter(whole) {
                sum.add_metal(metal, self.density);
            }
            sum
        } else {
            let shown = |id: FeatureId| {
                cx.doc
                    .feature(id)
                    .is_some_and(|f| !f.hidden && !f.deactivated)
            };
            mass::of_part(&cx.doc, &cx.build, &self.targets, self.density, shown)
        };
        // The size of the solids measured, for the overlay's axes.
        let (mut lo, mut hi) = (glam::DVec3::splat(f64::MAX), glam::DVec3::splat(f64::MIN));
        for s in &cx.build.shapes {
            if let Some((l, h)) = s.mesh.bounds() {
                (lo, hi) = (lo.min(l), hi.max(h));
            }
        }
        self.size = if lo.x <= hi.x {
            0.5 * (hi - lo).length()
        } else {
            10.0
        };
        self.result = (result.bodies > 0).then_some(result);
    }

    /// The pick that names the target in the box.
    fn filled(&self) -> Option<Pick> {
        match self.targets.as_slice() {
            [] => None,
            [one] => Some(Pick::Feature(*one)),
            several => Some(Pick::Several(several.len())),
        }
    }

    /// The rows under More. In a product nothing but its parts is picked.
    fn option_rows(&self) -> Vec<Field> {
        let mut rows = vec![
            more_heading(),
            Field {
                key: "f_mi_several",
                value: FieldValue::Bool(self.several),
            },
            Field {
                key: "f_mi_own_density",
                value: FieldValue::Bool(self.density.is_some()),
            },
            Field {
                key: "f_mi_density_kg",
                value: FieldValue::Number(self.density.unwrap_or(DEFAULT_DENSITY)),
            },
        ];
        if !self.product {
            rows.push(Field {
                key: ABOUT,
                value: FieldValue::Slot {
                    filled: self.about.pick,
                    active: self.about.active,
                },
            });
        }
        rows
    }

    /// The rows about the chosen point, axis or axis system.
    fn about_rows(&self, r: &Inertia, approx: bool) -> Vec<Field> {
        let inertia = |key, v| reading(key, v, Unit::Inertia, approx);
        match self.about.about {
            None => Vec::new(),
            Some(About::Point(p)) => {
                let mut rows = vec![heading("f_mi_about_point")];
                rows.extend(matrix_rows(&ABOUT_KEYS, &r.matrix_at(p), approx));
                rows
            }
            Some(About::System(f)) => {
                let mut rows = vec![heading("f_mi_about_system")];
                if let Some(g) = r.cog() {
                    let v = g - f.origin;
                    let g = DVec3::new(v.dot(f.x), v.dot(f.y), v.dot(f.z));
                    rows.push(point("f_mi_cog_system", g, approx));
                }
                rows.extend(matrix_rows(&ABOUT_KEYS, &r.matrix_in(&f), approx));
                rows
            }
            Some(About::Axis { origin, dir }) => {
                let moment = r.about_axis(origin, dir);
                let mut rows = vec![
                    heading("f_mi_about_axis"),
                    inertia("f_mi_axis_moment", moment),
                ];
                let length = |key, v| reading(key, v, Unit::Length, approx);
                if r.sum.mass > 0.0 {
                    let k = (moment / r.sum.mass).max(0.0).sqrt();
                    rows.push(length("f_mi_gyration", k));
                }
                if let Some(g) = r.cog() {
                    let off = (g - origin).reject_from_normalized(dir).length();
                    rows.push(length("f_mi_axis_offset", off));
                }
                rows
            }
        }
    }
}

impl Command for MeasureInertia {
    fn id(&self) -> &'static str {
        "measure_inertia"
    }

    fn prompt(&self) -> &'static str {
        "prompt_measure_inertia"
    }

    fn request(&self) -> Request {
        Request {
            pick: Some(if self.about.active {
                SelFilter::Measurable
            } else if self.product {
                SelFilter::Component
            } else {
                SelFilter::Body
            }),
            point: false,
            dialog: true,
        }
    }

    fn begin(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        if cx.doc.is_drawing() {
            return Err("err_inertia_3d_only");
        }
        self.product = cx.doc.is_product();
        self.recompute(cx);
        Ok(Flow::Continue)
    }

    fn fields(&self) -> Vec<Field> {
        let mut rows = vec![Field {
            key: "f_mi_target",
            value: FieldValue::Slot {
                filled: self.filled(),
                active: !self.about.active,
            },
        }];
        if self.targets.is_empty() {
            rows.push(info(
                "f_mi_note",
                if self.product {
                    "mi_whole_product"
                } else {
                    "mi_whole_part"
                },
            ));
        }
        rows.extend(self.absent.field());
        let Some(r) = &self.result else {
            rows.push(info("f_mi_result", "mi_no_volume"));
            rows.extend(self.option_rows());
            return rows;
        };
        let approx = !r.sum.exact;
        rows.push(reading("f_mi_volume", r.sum.volume, Unit::Volume, approx));
        rows.push(reading("f_mi_area", r.sum.area, Unit::Area, approx));
        rows.push(reading("f_mi_mass", r.sum.mass, Unit::Mass, approx));
        if let Some(d) = r.density {
            rows.push(reading("f_mi_density", d, Unit::Density, false));
        }
        if r.default_density {
            rows.push(info("f_mi_material", "mi_default_density"));
        }
        if let Some(g) = r.cog() {
            rows.push(point("f_mi_cog", g, approx));
        }
        rows.push(heading("f_mi_matrix"));
        rows.extend(matrix_rows(&MATRIX_KEYS, &r.matrix(), approx));
        rows.push(heading("f_mi_principal"));
        let (moments, axes) = r.principal();
        for (i, key) in ["f_mi_m1", "f_mi_m2", "f_mi_m3"].into_iter().enumerate() {
            rows.push(reading(key, moments[i], Unit::Inertia, approx));
        }
        for (i, key) in ["f_mi_a1", "f_mi_a2", "f_mi_a3"].into_iter().enumerate() {
            rows.push(point(key, axes[i], approx));
        }
        rows.extend(self.about_rows(r, approx));
        rows.extend(self.option_rows());
        rows
    }

    fn field_enabled(&self, key: &str) -> bool {
        key != "f_mi_density_kg" || self.density.is_some()
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        match (key, value) {
            ("f_mi_target", FieldValue::Slot { filled, active }) => {
                if active {
                    self.about.active = false;
                }
                if filled.is_none() {
                    self.targets.clear();
                    self.result = None;
                }
            }
            (ABOUT, FieldValue::Slot { filled, active }) => {
                self.about.active = active;
                if filled.is_none() {
                    self.about.item = None;
                }
            }
            ("f_mi_several", FieldValue::Bool(on)) => self.several = on,
            ("f_mi_own_density", FieldValue::Bool(on)) => {
                self.density = on.then_some(DEFAULT_DENSITY);
            }
            ("f_mi_density_kg", FieldValue::Number(v)) if v.is_finite() && v > 0.0 => {
                self.density = Some(v);
            }
            _ => {}
        }
    }

    fn set_field_in(&mut self, cx: &mut Cx, key: &str, value: FieldValue) {
        self.set_field(key, value);
        self.about.update(cx);
        self.recompute(cx);
    }

    fn pick(&mut self, cx: &mut Cx, item: &SelItem) -> Flow {
        if self.about.active {
            self.about.set(cx, Some(item.clone()));
            // The next click chooses a body again.
            self.about.active = self.about.item.is_none();
            return Flow::Continue;
        }
        let SelItem::Feature(id) = item else {
            return Flow::Continue;
        };
        let target = if self.product {
            let known = is_root_item(*id)
                || cx
                    .doc
                    .product()
                    .is_some_and(|p| component_at(p, *id).is_some());
            if !known {
                return Flow::Continue;
            }
            *id
        } else {
            // A feature stands for the body whose solid holds it.
            cx.build.shape(*id).map_or(*id, |s| s.feature)
        };
        match self.targets.iter().position(|t| *t == target) {
            _ if !self.several => self.targets = vec![target],
            Some(at) => {
                self.targets.remove(at);
            }
            None => self.targets.push(target),
        }
        self.recompute(cx);
        Flow::Continue
    }

    fn sync(&mut self, cx: &mut Cx) {
        let product = self.product;
        self.targets.retain(|t| {
            if product {
                let p = cx.doc.product();
                is_root_item(*t) || p.is_some_and(|p| component_at(p, *t).is_some())
            } else {
                cx.doc.feature(*t).is_some()
            }
        });
        self.about.update(cx);
        self.recompute(cx);
    }

    fn rows(&self, key: &str) -> Vec<ListRow> {
        match key {
            ABSENT => self.absent.rows(),
            _ => Vec::new(),
        }
    }

    fn ok(&mut self, _cx: &mut Cx) -> Result<Flow, &'static str> {
        Ok(Flow::Finish)
    }

    fn held(&self) -> Vec<SelItem> {
        self.targets.iter().copied().map(SelItem::Feature).collect()
    }

    /// The centre of gravity and the three principal axes through it.
    fn overlay(&self) -> Overlay {
        let mut o = Overlay::default();
        let Some(r) = &self.result else {
            return o;
        };
        let Some(g) = r.cog() else {
            return o;
        };
        o.points.push(g);
        o.labels.push((g, "G".into()));
        let (_, axes) = r.principal();
        let len = 0.6 * self.size.max(1.0);
        for (i, a) in axes.iter().enumerate() {
            o.curves.push([g - *a * len, g + *a * len]);
            o.labels.push((g + *a * len, format!("A{}", i + 1)));
        }
        o
    }
}
