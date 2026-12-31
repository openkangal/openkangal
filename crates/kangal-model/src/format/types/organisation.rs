// SPDX-License-Identifier: AGPL-3.0-or-later
//! The format of the selection sets, groups and saved searches of a document
//! (docs/design/selection.md).

use super::super::{opt, req, Shape, Ty, TypeDef};
use super::UINT;

pub(super) const ORGANISATION: &[TypeDef] = &[
    TypeDef {
        name: "Organisation",
        doc: "How the user has put the document in order. Nothing in it changes the geometry.",
        shape: Shape::Object(&[
            opt("sets", Ty::Arr(&Ty::Obj("SelectionSet")), "The selection sets, in the order they were made. Written only when not empty."),
            opt("groups", Ty::Arr(&Ty::Obj("Group")), "The groups of the tree. Written only when not empty."),
            opt("last_group", Ty::Uint, "The id of the last group made; ids are never reused. Absent when no group was ever made."),
            opt("searches", Ty::Arr(&Ty::Obj("SavedSearch")), "The saved searches. Written only when not empty."),
            opt("templates", Ty::Arr(&Ty::Obj("Template")), "The templates. Written only when not empty."),
        ]),
    },
    TypeDef {
        name: "Template",
        doc: "Features kept to be made again elsewhere (docs/design/feature-templates.md). It changes no geometry.",
        shape: Shape::Object(&[
            req("name", Ty::Str, "The name, unique among the templates without regard to case."),
            opt("comment", Ty::Str, "What it is for. Written only when not empty."),
            opt("id", Ty::Str, "A UUID made at the first saving, the same for every later version. Absent in a template saved before there were ids."),
            opt("words", Ty::Str, "Words it is found by. Written only when not empty."),
            opt("version", Ty::Uint, "Counted up at every saving with another mark; 1 the first time."),
            opt("mark", Ty::Str, "The mark at the last saving: the hex SHA-256 of its features, inputs and values with the places of the features in place of their ids."),
            req("features", Ty::Arr(UINT), "The ids of the features, in the order of the update."),
            opt("inputs", Ty::Arr(&Ty::Obj("TemplateInput")), "The names of the elements the features refer to outside themselves. What they refer to is read from the features; an element without an entry gets a name of its own. Written only when not empty."),
            opt("values", Ty::Arr(&Ty::Obj("TemplateValue")), "The values asked for while inserting. Written only when not empty."),
        ]),
    },
    TypeDef {
        name: "TemplateInput",
        doc: "The name of an element a template stands on. Elements of one name are picked once.",
        shape: Shape::Object(&[
            req("name", Ty::Str, "The name shown."),
            req("element", Ty::Obj("Reference"), "The element."),
        ]),
    },
    TypeDef {
        name: "TemplateValue",
        doc: "A number of a template that may be changed while inserting.",
        shape: Shape::Object(&[
            req("name", Ty::Str, "The name shown."),
            req("param", Ty::Obj("ParamRef"), "The number of one of its features."),
        ]),
    },
    TypeDef {
        name: "SelectionSet",
        doc: "A selection kept by name. It may be empty: the objects it held were deleted.",
        shape: Shape::Object(&[
            req("name", Ty::Str, "The name, unique among the sets without regard to case."),
            req("items", Ty::Arr(&Ty::Obj("SetItem")), "The objects, in the order they were selected."),
        ]),
    },
    TypeDef {
        name: "SetItem",
        doc: "One object of a selection set. An object the document no longer has is ignored.",
        shape: Shape::Object(&[
            req("feature", Ty::Uint, "The feature, or the one the face, edge or vertex belongs to."),
            opt("sub", Ty::Obj("SubName"), "The face, edge or vertex, by topological name. Absent for the whole feature."),
        ]),
    },
    TypeDef {
        name: "Group",
        doc: "Features of one body or geometrical set shown under one row of the tree. A feature is in one group at most; the order of the update is not changed.",
        shape: Shape::Object(&[
            req("id", Ty::Uint, "The group's id, unique among the groups."),
            req("name", Ty::Str, "The name shown in the tree."),
            req("members", Ty::Arr(UINT), "The ids of the features. An id no feature has is ignored."),
            opt("closed", Ty::Bool, "The tree shows one row for it, a block. Written only when true."),
            opt("origins", Ty::Arr(&Ty::Obj("Origin")), "The places a template was inserted at, when one made the group. Written only when not empty."),
        ]),
    },
    TypeDef {
        name: "Origin",
        doc: "What an inserted template remembers of the template, to tell a newer one and take it over. The features are ordinary ones and follow nothing by themselves.",
        shape: Shape::Object(&[
            req("template", Ty::Str, "The id of the template; empty when it had none."),
            req("name", Ty::Str, "Its name then."),
            req("version", Ty::Uint, "Its version then."),
            req("mark", Ty::Str, "Its mark then."),
            req("frame", Ty::Str, "Its mark with the usual values left out."),
            opt("inputs", Ty::Arr(&Ty::Obj("OriginInput")), "What was picked for each input. Written only when not empty."),
            opt("values", Ty::Arr(&Ty::Obj("OriginValue")), "The numbers its values drive. Written only when not empty."),
            req("features", Ty::Arr(&Ty::Obj("OriginFeature")), "The features made, in the order of the template."),
        ]),
    },
    TypeDef {
        name: "OriginInput",
        doc: "What was picked for an input.",
        shape: Shape::Object(&[
            req("name", Ty::Str, "The name of the input."),
            req("element", Ty::Obj("Reference"), "The element picked."),
        ]),
    },
    TypeDef {
        name: "OriginValue",
        doc: "A value of an inserted template.",
        shape: Shape::Object(&[
            req("name", Ty::Str, "Its name in the template."),
            req("param", Ty::Obj("ParamRef"), "The number here."),
        ]),
    },
    TypeDef {
        name: "OriginFeature",
        doc: "A feature made from one of a template.",
        shape: Shape::Object(&[
            req("id", Ty::Uint, "Its id here."),
            req("was", Ty::Uint, "The id in the document of the template."),
            req("as_inserted", Ty::Obj("FeatureKind"), "Its settings when it was made."),
        ]),
    },
    TypeDef {
        name: "SavedSearch",
        doc: "A search kept by name.",
        shape: Shape::Object(&[
            req("name", Ty::Str, "The name, unique among the searches without regard to case."),
            req("text", Ty::Str, "The condition as written in the Search box (docs/design/selection.md)."),
        ]),
    },
];
