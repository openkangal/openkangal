# ADR-0013: One feature may make several bodies

- **Status:** Accepted (2026-12-30). Built for Split and Mould Halves; frames
- **Status:** Accepted (2026-12-30). Built for Split and Frame; mould halves
  and boxes of sheet are to follow the same form.

## Context

A feature belonged to one body and changed that one. A Split that keeps both
halves, a frame of beams or a pair of mould halves makes several. Parts list,
studies, drawings and exports read bodies; none of them should have to learn of a
new kind of thing. A body may carry later features, a material, a colour and
constraints, so it must stay the same body when the feature changes.

## Decision

1. **Every result is a true body**, with an id, a name, a colour, a material and
   a place in the tree of its own.
2. **The body the feature stands in goes on as one of the results.** It is never
   counted beside its own halves, and what stands on it stays. Every other
   result is a body that begins with a feature **Piece** (`FeatureKind::Piece`):
   the id of the maker and the key of the result. The piece is updated after its
   maker, like all that reads a feature.
3. **The key says what a result is, from the maker alone**, never its number in a
   list, which jumps when one goes away. For Split: the cutting elements it lies
   behind, by their ids in the feature; in front of all of them the list is
   empty. An element that touches the body nowhere still counts, so moving it out
   of the body and back changes no key. For Frame: the number of the line of a bar in
   the feature, with the number of its curve in the sketch behind it.
4. **An update makes no bodies and deletes none.** A result with no body is told as
   a warning of the maker, and OK in its dialog gives it one. A body whose result
   is no longer made stays, with the piece in error: later features and
   constraints hang on it, and it fills again when the result returns.
5. **The maker remembers for which keys it has made a body.** One deleted by hand
   is not made again, and is not warned about.
6. **The sum is checked.** Volumes of the results together are the volume of the
   whole, or less where the cut has a width.

## What else was looked at

- *A table of results in the maker, the cut body used up.* It needs a state "used
  up" that every reader of bodies must know, or lists count twice. A body would
  begin without a feature, which no body does. The table and the bodies could
  contradict each other.
- *One body per lump, found again by volume and middle.* A bent surface may
  leave two lumps on one side. They stay one body, as Split has always kept them;
  Remove Lump parts them. Telling lumps apart by measure would be a guess.
- *New bodies at an update.* An update would then change the list of features, and
  undo, scripts and formulas would meet bodies nobody asked for.

## Consequences

- Undo and redo bring back the same ids: they are part of the document.
- Files with a Split read and look as before; the new fields are optional and
  belong to version 1. An older program refuses a file with a Piece by the name of
  the feature it does not know.
- A piece starts with the faces of the maker's result, copied by the piece, so a
  pick on it belongs to its own body.
- A placed copy of a body (one result for each place) has the same form with the
  number of the place as key. It is not built.
