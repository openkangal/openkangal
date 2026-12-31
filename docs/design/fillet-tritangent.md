# Design note: Tritangent Fillet

- **Code:** `crates/kangal-kernel/src/fillet/tritangent.rs` (`fillet_tritangent`),
  `crates/kangal-model/src/dress_up.rs` (`tritangent_fillet`),
  `crates/kangal-cmd-part/src/commands/tritangent_fillet.rs` (the dialog). Tests:
  `fillet/tests_tritangent.rs`,
  `crates/kangal-commands/tests/fillet/session_tritangent_fillet_tests.rs`.
- **Frame:** [fillet-variable.md](fillet-variable.md) §7 (the kernel part),
  [fillet.md](fillet.md).
- **Stored:** the feature kind `TritangentFillet` (`faces`, the two faces to
  fillet, and `removed`, the face to remove, by name in the body before the
  feature).

## 1. Behaviour

TriTangent Fillet removes one face and puts a round in its place
that touches the two faces to fillet and the removed face's support. The
radius is not an input: it follows from the faces. The classic use is the
full round over the top of a rib or a wall: the two sides are the faces
to fillet, the top is the face to remove, and the radius is half the
wall's thickness. The feature is named `TritangentFillet.N`.

The dialog has two selection boxes:

- **Faces to fillet:** two faces. A third pick takes the place of the
  second (the box holds two).
- **Face to remove:** one face. A new pick takes the place of the old one.

A click on a face already in a box takes it out. A face is in one box
only: picking it into the other box moves it. Empty boxes are no error;
OK says what is missing.

## 2. What the kernel builds

The three faces are planes that run in one direction: the faces to fillet
face away from each other (the sides of a rib or a wall, parallel or
drafted), the face to remove runs from one to the other (the top, square to
them or not). The round is part of a cylinder about the centre of the circle
that touches all three; for parallel sides its radius is half the width. It is
made with a prism tool (what lies between the sides above the round) and a
subtraction. Free rib ends and a rib running into a wall both work; where a
free end leans out under the top the tool runs on over it, and the end face
cuts the round off.

Refused with the reason, never a broken solid:

- faces that are not planes, planes that do not run in one direction, a
  removed face that does not span the whole width;
- a rib lower than the round (`DoesNotFit`, naming the side that is too
  short);
- a tool that would cut something else in the way (`DoesNotFit`).

## 3. Names

The faces to fillet keep their names (they are trimmed). The removed face
is gone. The round is `Fillet` element 1 of the feature, so an Edge Fillet
or a Draft later can pick it and survives rebuilds.

## 4. Not built

Planes that do not run in one direction (a rib that gets thinner along its
length: the round's radius varies), cylinders (the rim of a tube wall: a
torus) and free-form faces.
