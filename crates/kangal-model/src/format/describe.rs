// SPDX-License-Identifier: AGPL-3.0-or-later
//! The language the format is described in: types, fields, variants.

/// The type of a JSON value.
#[derive(Clone, Copy, Debug)]
pub enum Ty {
    Bool,
    /// Integer, 0 or more.
    Uint,
    /// Integer, may be negative.
    Int,
    /// Any finite JSON number (an `f64`).
    Num,
    Str,
    /// Any JSON value, kept as it is.
    Any,
    /// `[x, y]`, two numbers.
    Vec2,
    /// `[x, y, z]`, three numbers.
    Vec3,
    /// A described type, by name.
    Obj(&'static str),
    Arr(&'static Ty),
    /// The value, or `null`.
    Opt(&'static Ty),
    /// An object with any string keys and values of one type.
    Map(&'static Ty),
    /// A value of any one of these types (they differ in JSON kind).
    Either(&'static [Ty]),
}

/// One key of a JSON object.
pub struct Field {
    pub key: &'static str,
    pub ty: Ty,
    /// Must a reader find the key? A key that is not required is optional:
    /// when it is absent the reader uses the default stated in `doc`.
    pub required: bool,
    /// `mm`, `rad` or empty.
    pub unit: &'static str,
    pub doc: &'static str,
}

pub enum Payload {
    /// The variant has no data; it is written as the string `"Name"`.
    Unit,
    /// `{"Name": value}`.
    Value(Ty),
    /// `{"Name": {fields}}`.
    Fields(&'static [Field]),
}

/// One alternative of a choice; the JSON form is externally tagged.
pub struct Variant {
    pub name: &'static str,
    pub payload: Payload,
    pub doc: &'static str,
}

#[derive(Clone, Copy)]
pub enum Shape {
    Object(&'static [Field]),
    Choice(&'static [Variant]),
}

#[derive(Clone, Copy)]
pub struct TypeDef {
    pub name: &'static str,
    pub doc: &'static str,
    pub shape: Shape,
}

pub const fn f(
    key: &'static str,
    ty: Ty,
    required: bool,
    unit: &'static str,
    doc: &'static str,
) -> Field {
    Field {
        key,
        ty,
        required,
        unit,
        doc,
    }
}

pub(crate) const fn req(key: &'static str, ty: Ty, doc: &'static str) -> Field {
    f(key, ty, true, "", doc)
}

pub(crate) const fn opt(key: &'static str, ty: Ty, doc: &'static str) -> Field {
    f(key, ty, false, "", doc)
}

pub const fn unit(name: &'static str, doc: &'static str) -> Variant {
    Variant {
        name,
        payload: Payload::Unit,
        doc,
    }
}

pub const fn value(name: &'static str, ty: Ty, doc: &'static str) -> Variant {
    Variant {
        name,
        payload: Payload::Value(ty),
        doc,
    }
}

pub const fn fields(name: &'static str, fields: &'static [Field], doc: &'static str) -> Variant {
    Variant {
        name,
        payload: Payload::Fields(fields),
        doc,
    }
}
