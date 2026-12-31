# Union Trim

The dialog is
`crates/kangal-cmd-part/src/commands/union_trim.rs`, the operation
`crates/kangal-model/src/union_trim.rs`.

## What it does

Two bodies cross. Outside the other one, each is left in one or more separate
**pieces**. Union Trim unites the bodies and leaves out the pieces the user
chooses by a face:

- **Faces to remove**: every piece one of these faces bounds goes.
- **Faces to keep**: of a body with such a face, every other piece goes.

The part common to both bodies stays, because it belongs to the other body too,
unless "The piece both share goes" is on (`without_middle`, see
[pattern-copies.md](pattern-copies.md)).
A face that runs along several pieces stands for all of them (the side of a bar
through a plate: both ends). A face wholly inside the other body bounds no
piece and is refused, as is a piece both to remove and to keep.

## How

For each body with a chosen face: `body - other`, its lumps are the pieces,
found by the history of the boolean (a lump is bounded by the faces its own
faces come from). The pieces that go are subtracted from the body, and the
results united. When nothing of a body stands out any more it lies within the
other one, so the other one is the result and no union is run; when that holds
for both, the result is what they have in common.

Faces keep their names: every step is a boolean between named bodies. The face
where a piece was cut off lies on the other body's face and has its name.

The feature lies in the target body like an Add (`FeatureKind::boolean` gives
`Add` for it), so the tree, the update order and the checks of the operated
body are those of the booleans. It stores the operated body and the names of
the faces. A body of negative material (one that begins with a pocket) is
refused.

## Dialog

Trim (the operated body), With (the target, the body in work by default),
Faces to remove, Faces to keep. The first click takes the body, the next ones
faces to remove. The preview is what goes, drawn over the two bodies, so the
faces of both stay in reach.
