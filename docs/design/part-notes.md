# Notes on the faces of a part

Sizes, tolerance frames, datums, surface textures and texts that stand on the
part itself. `kangal-notes` holds what a note is and the check of frames; the
drawing uses the same crate, so a frame means the same in both.

## The data

`DocState.notes` (`NoteTable`): the notes and the planes they are written in.
It lies beside the features like the graphic properties: a note shapes nothing
and makes nothing old. A note names its faces by their lasting names. What it
says of the solid is read again after every update
(`kangal_model::part_notes::shown`).

## Sizes

A size is measured and never stored: the diameter of a round face, or the
distance of two parallel faces, axes or centres. Faces that are not parallel
have none, and the window says so. On the bore of a hole that has a tolerance
the note says the hole's: one truth, not two.

## A face that is gone

The note stays where it was, in red, with its reason. It is never deleted by
the program, never put on another face, and goes neither into a drawing nor
into a file for others.

## What datums hold

A plane, an axis or a point as datum takes motions from the part: three each of
moving and turning (`motions.rs`). A plane takes three, an axis four, a point
three. The rank of what the datums take together says how much is held, and
whether a further datum adds anything. For a direction only the turns that
would tilt the zone count; for a place, every motion that would move it.

## What a frame is checked for

The worst first (`frame_check.rs`): a datum is missing or not lawful for the
characteristic; a single feature is placed without a datum (several may be
placed to each other, so a position alone does not ask for one); a letter no
datum has; one named twice; a material modifier where nothing has a size; a
round zone for a characteristic that has none; no value; a datum that adds
nothing; datums that leave the zone free to move. Only a value that is no
number is refused. The others warn, for the program may know less than the
person. What is not known (the geometry of a drawing's datums) is not judged.

A drawing asks the same check in the frame's window and in Check Dimensions.

## Planes

A note lies parallel to one of the three main planes or to its flat face, moved
to the point it is about. The plane most square to the sight is taken, and for a
distance one that holds its direction, else one made for it. In the picture the
letters are turned so that they are never mirrored and never upside down; the
stored plane does not change by looking. A part may show only the notes whose
plane the view looks at, up to 45 degrees off (`NoteTable.facing`).

## In the view

The strokes are those of the drafting symbols, letters as outlines, so part and
drawing look alike. Letters keep 14 points on the screen, or a height on the
part in mm. Notes are drawn over the solid. Orange: the frame needs a look. Red:
the face is gone.

## In a drawing

Notes of the Part offers each note once, to the view that shows it: a size when
it lies in the sheet within half a degree, a flat face when it is seen as an
edge, a round one from its end, else from its side. The note on the sheet
(`Attach::Part`) keeps the id of the part's note and its own place; the words
come from the part at every update. A note marked to stay in the part is not
offered.

## In a STEP file

AP242 only. Faces a note is about are one aspect, whatever else refers to them;
datums in the same order are one system. A class of ISO 286 is written as such.
Surface textures, texts and the picture of a note are not written. The check
values of a solid are described in [step-export.md](step-export.md).

## Left out

- A note does not stand back behind the solid.
- Notes of the drawing are not compared with sizes drawn there already.
- Notes in a STEP file are not read.
