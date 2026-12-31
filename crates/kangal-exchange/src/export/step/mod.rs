// SPDX-License-Identifier: AGPL-3.0-or-later
//! STEP writer (ISO 10303-21 physical file; AP214 `AUTOMOTIVE_DESIGN` or
//! AP242): parts and assemblies as exact B-rep (docs/design/step-export.md).
//!
//! - this file: the model to write ([`Model`]: products, their bodies and
//!   their placed children), the file around it (header, units, contexts),
//!   the product structure and the colours.
//! - [`brep`]: the bodies: solids as `MANIFOLD_SOLID_BREP` /
//!   `BREP_WITH_VOIDS`, sheets as `SHELL_BASED_SURFACE_MODEL`, wires and
//!   points as `GEOMETRIC_CURVE_SET`, meshes as faceted B-rep.
//! - [`text`]: numbers, strings and the entity list.
//!
//! The file round-trips with our reader ([`crate::import::step`]): the same
//! solids (volume, area, centre of gravity and the face, edge and vertex
//! counts within 1e-6 relative), the same colours, the same product
//! structure (flattened to the root, as the reader does).

pub mod brep;
mod check_values;
pub mod notes;
pub mod text;

use kangal_kernel::brep::Solid;
use kangal_kernel::geom::Mesh;
use kangal_kernel::transform::Transform;
use std::collections::HashMap;
use text::{real, refs, string, Writer};

/// The application protocol the file is written for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Schema {
    /// AP214 (`AUTOMOTIVE_DESIGN`): read by every CAD system.
    Ap214,
    /// AP242 (managed model based 3D engineering), edition 1.
    Ap242,
}

impl Schema {
    fn file_schema(self) -> &'static str {
        match self {
            Schema::Ap214 => "AUTOMOTIVE_DESIGN { 1 0 10303 214 1 1 1 1 }",
            Schema::Ap242 => {
                "AP242_MANAGED_MODEL_BASED_3D_ENGINEERING_MIM_LF { 1 0 10303 442 1 1 4 }"
            }
        }
    }

    fn application(self) -> (&'static str, &'static str, i64) {
        match self {
            Schema::Ap214 => (
                "core data for automotive mechanical design processes",
                "automotive_design",
                2001,
            ),
            Schema::Ap242 => (
                "managed model based 3d engineering",
                "ap242_managed_model_based_3d_engineering",
                2011,
            ),
        }
    }
}

/// One body of a product.
#[derive(Clone, Debug)]
pub struct Body {
    pub name: String,
    /// The B-rep: a solid, a sheet, a wire or points (empty for a mesh).
    pub solid: Solid,
    /// A body that is only triangles (an imported mesh, a texture result):
    /// written as a faceted B-rep, one planar face per triangle.
    pub mesh: Option<Mesh>,
    /// The body's colour (red, green, blue 0-255).
    pub colour: Option<[u8; 3]>,
    /// Faces painted otherwise than the body: (face index, colour).
    pub face_colours: Vec<(usize, [u8; 3])>,
    /// The name of its material (`material::export_material`), written as
    /// a `MATERIAL_DESIGNATION` of its product.
    pub material: Option<String>,
}

impl Body {
    /// A body of `solid` without colours.
    pub fn of(name: impl Into<String>, solid: Solid) -> Body {
        Body {
            name: name.into(),
            solid,
            mesh: None,
            colour: None,
            face_colours: Vec::new(),
            material: None,
        }
    }
}

/// A placed child of a product.
#[derive(Clone, Debug)]
pub struct Occurrence {
    /// The instance name (`Bracket.1`).
    pub name: String,
    /// The index of the child in [`Model::products`].
    pub product: usize,
    /// From the child's frame to the parent's (a rigid motion).
    pub placement: Transform,
}

/// A part or an assembly.
#[derive(Clone, Debug, Default)]
pub struct Product {
    /// The part number: the product's id and name in the file.
    pub part_number: String,
    pub description: String,
    pub bodies: Vec<Body>,
    pub children: Vec<Occurrence>,
    /// Its sizes, tolerances and datums; AP242 alone can hold them.
    pub notes: Vec<notes::StepNote>,
}

/// What a file holds: products, the first the root.
#[derive(Clone, Debug, Default)]
pub struct Model {
    pub products: Vec<Product>,
}

impl Model {
    /// A model of one part.
    pub fn part(part_number: &str, description: &str, bodies: Vec<Body>) -> Model {
        Model {
            products: vec![Product {
                part_number: part_number.to_owned(),
                description: description.to_owned(),
                bodies,
                children: Vec::new(),
                notes: Vec::new(),
            }],
        }
    }
}

/// How to write.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Options {
    pub schema: Schema,
    /// Curves without an exact STEP form (intersection curves) are fitted
    /// within this distance, mm.
    pub tolerance: f64,
    /// The most triangles of mesh bodies the file takes; the mesh bodies
    /// past it are left out ([`Written::skipped`]).
    pub mesh_budget: usize,
}

/// Triangles of mesh bodies one file takes by default: a faceted face
/// costs about a kilobyte, so this is a file of about 100 MB.
pub const MESH_BUDGET: usize = 100_000;

impl Default for Options {
    fn default() -> Self {
        Options {
            schema: Schema::Ap214,
            tolerance: kangal_kernel::tol::LINEAR,
            mesh_budget: MESH_BUDGET,
        }
    }
}

/// A written file.
#[derive(Clone, Debug)]
pub struct Written {
    pub bytes: Vec<u8>,
    /// Mesh bodies left out because they did not fit the budget, by name.
    pub skipped: Vec<String>,
}

/// Why a file could not be written.
#[derive(Clone, Debug, PartialEq)]
pub enum StepError {
    /// The model has no product, or a child points past the products.
    BadModel(&'static str),
    /// The product structure has a cycle.
    Cycle,
    /// A body could not be written (a curve with no form, a bad surface).
    Body { name: String, why: String },
}

impl std::fmt::Display for StepError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            StepError::BadModel(why) => write!(f, "bad model: {why}"),
            StepError::Cycle => write!(f, "the product structure has a cycle"),
            StepError::Body { name, why } => write!(f, "{name}: {why}"),
        }
    }
}

impl std::error::Error for StepError {}

/// The ids every product shares.
struct Shared {
    context: u64,
    product_context: u64,
    definition_context: u64,
    origin: u64,
    styled: Vec<u64>,
}

/// The ids of one written product.
struct Written1 {
    definition: u64,
    shape_rep: u64,
}

/// Writes `model` as a STEP file named `file_name`.
pub fn write(model: &Model, options: &Options, file_name: &str) -> Result<Written, StepError> {
    if model.products.is_empty() {
        return Err(StepError::BadModel("no product"));
    }
    for p in &model.products {
        if p.children.iter().any(|c| c.product >= model.products.len()) {
            return Err(StepError::BadModel("a child points past the products"));
        }
    }
    check_acyclic(model)?;
    let mut w = Writer::default();
    let (ac_name, apd_name, year) = options.schema.application();
    let app = w.add(format!("APPLICATION_CONTEXT({})", string(ac_name)));
    w.add(format!(
        "APPLICATION_PROTOCOL_DEFINITION('international standard',{},{year},#{app})",
        string(apd_name)
    ));
    let product_context = w.add(format!("PRODUCT_CONTEXT('',#{app},'mechanical')"));
    let definition_context = w.add(format!(
        "PRODUCT_DEFINITION_CONTEXT('part definition',#{app},'design')"
    ));
    // A body whose faces meet with a gap is written as it is: the file says so.
    let accuracy = (model.products.iter().flat_map(|p| &p.bodies))
        .map(|b| b.solid.accuracy())
        .fold(kangal_kernel::tol::LINEAR, f64::max);
    let (context, mm) = units(&mut w, accuracy);
    let origin = w.placement(glam::DVec3::ZERO, glam::DVec3::Z, glam::DVec3::X);
    let mut shared = Shared {
        context,
        product_context,
        definition_context,
        origin,
        styled: Vec::new(),
    };
    // Mesh bodies within the budget, in order.
    let mut budget = options.mesh_budget;
    let mut skipped = Vec::new();
    let mut take: HashMap<(usize, usize), bool> = HashMap::new();
    for (i, p) in model.products.iter().enumerate() {
        for (k, b) in p.bodies.iter().enumerate() {
            if let Some(m) = &b.mesh {
                let fits = m.tris.len() <= budget;
                if fits {
                    budget -= m.tris.len();
                } else {
                    skipped.push(b.name.clone());
                }
                take.insert((i, k), fits);
            }
        }
    }
    let mut done: Vec<Option<Written1>> = (0..model.products.len()).map(|_| None).collect();
    let mut all_products = Vec::new();
    // Children before their parents: a product's shape representation
    // lists the placements of its children.
    for i in post_order(model) {
        let p = &model.products[i];
        let product = w.add(format!(
            "PRODUCT({},{},{},(#{}))",
            string(&p.part_number),
            string(&p.part_number),
            string(&p.description),
            shared.product_context
        ));
        all_products.push(product);
        let formation = match options.schema {
            Schema::Ap214 => w.add(format!(
                "PRODUCT_DEFINITION_FORMATION_WITH_SPECIFIED_SOURCE('','',#{product},.NOT_KNOWN.)"
            )),
            Schema::Ap242 => w.add(format!("PRODUCT_DEFINITION_FORMATION('','',#{product})")),
        };
        let definition = w.add(format!(
            "PRODUCT_DEFINITION('design','',#{formation},#{})",
            shared.definition_context
        ));
        let pds = w.add(format!("PRODUCT_DEFINITION_SHAPE('','',#{definition})"));
        // The materials of its bodies, each once (the CAx-IF practice for
        // material names: a MATERIAL_DESIGNATION of the product definition
        // and a 'material property' that names it).
        let mut materials: Vec<&str> = Vec::new();
        for m in p.bodies.iter().filter_map(|b| b.material.as_deref()) {
            if !materials.contains(&m) {
                materials.push(m);
            }
        }
        for m in materials {
            w.add(format!(
                "MATERIAL_DESIGNATION({},(#{definition}))",
                string(m)
            ));
            let property = w.add(format!(
                "PROPERTY_DEFINITION('material property','material name',#{pds})"
            ));
            let item = w.add(format!(
                "DESCRIPTIVE_REPRESENTATION_ITEM({},{})",
                string(m),
                string(m)
            ));
            let rep = w.add(format!(
                "REPRESENTATION('material name',(#{item}),#{})",
                shared.context
            ));
            w.add(format!(
                "PROPERTY_DEFINITION_REPRESENTATION(#{property},#{rep})"
            ));
        }
        check_values::write(&mut w, &p.bodies, pds, shared.context, mm);
        let shape_rep = w.reserve();
        w.add(format!(
            "SHAPE_DEFINITION_REPRESENTATION(#{pds},#{shape_rep})"
        ));
        let mut items = vec![shared.origin];
        // The bodies.
        let mut bodies = Vec::new();
        // The same by the numbers of the bodies.
        let mut written = Vec::new();
        for (k, b) in p.bodies.iter().enumerate() {
            if b.mesh.is_some() && take.get(&(i, k)) == Some(&false) {
                written.push(None);
                continue;
            }
            let made = brep::body(&mut w, b, options.tolerance).map_err(|why| StepError::Body {
                name: b.name.clone(),
                why,
            })?;
            style_body(&mut w, &mut shared, b, &made);
            written.push(Some(made.clone()));
            bodies.push(made);
        }
        let solids: Vec<u64> = bodies
            .iter()
            .flat_map(|b| b.solids.iter().copied())
            .collect();
        let sheets: Vec<u64> = bodies
            .iter()
            .flat_map(|b| b.sheets.iter().copied())
            .collect();
        let wires: Vec<u64> = bodies
            .iter()
            .flat_map(|b| b.wires.iter().copied())
            .collect();
        let mut related = Vec::new();
        if !solids.is_empty() {
            let mut its = solids.clone();
            its.push(shared.origin);
            related.push(w.add(format!(
                "ADVANCED_BREP_SHAPE_REPRESENTATION('',{},#{})",
                refs(&its),
                shared.context
            )));
        }
        if !sheets.is_empty() {
            let mut its = sheets.clone();
            its.push(shared.origin);
            related.push(w.add(format!(
                "MANIFOLD_SURFACE_SHAPE_REPRESENTATION('',{},#{})",
                refs(&its),
                shared.context
            )));
        }
        if !wires.is_empty() {
            let mut its = wires.clone();
            its.push(shared.origin);
            related.push(w.add(format!(
                "GEOMETRICALLY_BOUNDED_WIREFRAME_SHAPE_REPRESENTATION('',{},#{})",
                refs(&its),
                shared.context
            )));
        }
        // The representation of the solids, else of the skins.
        let host = related.first().copied();
        if let (Schema::Ap242, Some(shape)) = (options.schema, host) {
            let host = notes::Host {
                pds,
                shape,
                context: shared.context,
                mm,
                bodies: &written,
            };
            notes::write(&mut w, &p.notes, host);
        }
        for r in related {
            w.add(format!(
                "SHAPE_REPRESENTATION_RELATIONSHIP('','',#{shape_rep},#{r})"
            ));
        }
        // The children, placed.
        for c in &p.children {
            let child = done[c.product]
                .as_ref()
                .expect("children are written before their parents");
            let t = &c.placement;
            let at = w.placement(
                t.point(glam::DVec3::ZERO),
                t.direction(glam::DVec3::Z),
                t.direction(glam::DVec3::X),
            );
            items.push(at);
            let nauo = w.add(format!(
                "NEXT_ASSEMBLY_USAGE_OCCURRENCE({},{},'',#{definition},#{},$)",
                string(&c.name),
                string(&c.name),
                child.definition
            ));
            let npds = w.add(format!("PRODUCT_DEFINITION_SHAPE('','',#{nauo})"));
            let idt = w.add(format!(
                "ITEM_DEFINED_TRANSFORMATION('','',#{},#{at})",
                shared.origin
            ));
            let rel = w.add(format!(
                "(REPRESENTATION_RELATIONSHIP('','',#{},#{shape_rep})\
                 REPRESENTATION_RELATIONSHIP_WITH_TRANSFORMATION(#{idt})\
                 SHAPE_REPRESENTATION_RELATIONSHIP())",
                child.shape_rep
            ));
            w.add(format!(
                "CONTEXT_DEPENDENT_SHAPE_REPRESENTATION(#{rel},#{npds})"
            ));
        }
        w.set(
            shape_rep,
            format!(
                "SHAPE_REPRESENTATION('',{},#{})",
                refs(&items),
                shared.context
            ),
        );
        done[i] = Some(Written1 {
            definition,
            shape_rep,
        });
    }
    if !all_products.is_empty() {
        w.add(format!(
            "PRODUCT_RELATED_PRODUCT_CATEGORY('part',$,{})",
            refs(&all_products)
        ));
    }
    if !shared.styled.is_empty() {
        w.add(format!(
            "MECHANICAL_DESIGN_GEOMETRIC_PRESENTATION_REPRESENTATION('',{},#{})",
            refs(&shared.styled),
            shared.context
        ));
    }
    let header = header(options.schema, file_name);
    Ok(Written {
        bytes: w.finish(&header).into_bytes(),
        skipped,
    })
}

/// The header section.
fn header(schema: Schema, file_name: &str) -> String {
    let stamp = crate::platform::now_utc().unwrap_or_else(|| "1970-01-01T00:00:00Z".into());
    let program = kangal_base::name::SHOWN;
    let version = format!("{program} {}", env!("CARGO_PKG_VERSION"));
    format!(
        "FILE_DESCRIPTION(('{program} STEP export'),'2;1');\n\
         FILE_NAME({},{},(''),(''),{},'{program}','');\n\
         FILE_SCHEMA(({}));\n",
        string(file_name),
        string(stamp.trim_end_matches('Z')),
        string(&version),
        string(schema.file_schema())
    )
}

/// Millimetres, radians and steradians, with the uncertainty (mm): the
/// geometric context every representation shares, and its millimetre.
fn units(w: &mut Writer, accuracy: f64) -> (u64, u64) {
    let mm = w.add("(LENGTH_UNIT()NAMED_UNIT(*)SI_UNIT(.MILLI.,.METRE.))".into());
    let rad = w.add("(NAMED_UNIT(*)PLANE_ANGLE_UNIT()SI_UNIT($,.RADIAN.))".into());
    let sr = w.add("(NAMED_UNIT(*)SI_UNIT($,.STERADIAN.)SOLID_ANGLE_UNIT())".into());
    let u = w.add(format!(
        "UNCERTAINTY_MEASURE_WITH_UNIT(LENGTH_MEASURE({}),#{mm},'distance_accuracy_value','confusion accuracy')",
        real(accuracy)
    ));
    let context = w.add(format!(
        "(GEOMETRIC_REPRESENTATION_CONTEXT(3)GLOBAL_UNCERTAINTY_ASSIGNED_CONTEXT((#{u}))\
         GLOBAL_UNIT_ASSIGNED_CONTEXT((#{mm},#{rad},#{sr}))REPRESENTATION_CONTEXT('',''))"
    ));
    (context, mm)
}

/// The colours of a written body: the body's on each of its solids,
/// sheets and wires, a face painted otherwise on that face.
fn style_body(w: &mut Writer, shared: &mut Shared, b: &Body, made: &brep::Made) {
    let mut colours: HashMap<[u8; 3], u64> = HashMap::new();
    let mut style = |w: &mut Writer, c: [u8; 3]| -> u64 {
        *colours.entry(c).or_insert_with(|| {
            let rgb = w.add(format!(
                "COLOUR_RGB('',{},{},{})",
                real(f64::from(c[0]) / 255.0),
                real(f64::from(c[1]) / 255.0),
                real(f64::from(c[2]) / 255.0)
            ));
            let fill = w.add(format!("FILL_AREA_STYLE_COLOUR('',#{rgb})"));
            let area = w.add(format!("FILL_AREA_STYLE('',(#{fill}))"));
            let surface = w.add(format!("SURFACE_STYLE_FILL_AREA(#{area})"));
            let side = w.add(format!("SURFACE_SIDE_STYLE('',(#{surface}))"));
            let usage = w.add(format!("SURFACE_STYLE_USAGE(.BOTH.,#{side})"));
            let curve_font = w.add("DRAUGHTING_PRE_DEFINED_CURVE_FONT('continuous')".into());
            let curve = w.add(format!(
                "CURVE_STYLE('',#{curve_font},POSITIVE_LENGTH_MEASURE(0.1),#{rgb})"
            ));
            w.add(format!(
                "PRESENTATION_STYLE_ASSIGNMENT((#{usage},#{curve}))"
            ))
        })
    };
    if let Some(c) = b.colour {
        let psa = style(w, c);
        for &item in made.solids.iter().chain(&made.sheets).chain(&made.wires) {
            shared
                .styled
                .push(w.add(format!("STYLED_ITEM('color',(#{psa}),#{item})")));
        }
    }
    for &(face, c) in &b.face_colours {
        if Some(c) == b.colour {
            continue;
        }
        let Some(&item) = made.faces.get(face) else {
            continue;
        };
        let psa = style(w, c);
        shared
            .styled
            .push(w.add(format!("STYLED_ITEM('color',(#{psa}),#{item})")));
    }
}

/// Refuses a product structure with a cycle.
fn check_acyclic(model: &Model) -> Result<(), StepError> {
    // 0 unseen, 1 on the path, 2 done.
    fn visit(model: &Model, i: usize, mark: &mut [u8]) -> Result<(), StepError> {
        match mark[i] {
            1 => return Err(StepError::Cycle),
            2 => return Ok(()),
            _ => {}
        }
        mark[i] = 1;
        for c in &model.products[i].children {
            visit(model, c.product, mark)?;
        }
        mark[i] = 2;
        Ok(())
    }
    let mut mark = vec![0u8; model.products.len()];
    for i in 0..model.products.len() {
        visit(model, i, &mut mark)?;
    }
    Ok(())
}

/// The products in an order that has every child before its parents (the
/// structure has no cycle).
fn post_order(model: &Model) -> Vec<usize> {
    fn visit(model: &Model, i: usize, seen: &mut [bool], out: &mut Vec<usize>) {
        if seen[i] {
            return;
        }
        seen[i] = true;
        for c in &model.products[i].children {
            visit(model, c.product, seen, out);
        }
        out.push(i);
    }
    let mut seen = vec![false; model.products.len()];
    let mut out = Vec::new();
    for i in 0..model.products.len() {
        visit(model, i, &mut seen, &mut out);
    }
    out
}

#[cfg(test)]
mod notes_tests;
#[cfg(test)]
pub(crate) mod tests;
