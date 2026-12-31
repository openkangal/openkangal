# Drafted Filleted Pad and Pocket

Drafted Filleted Pad and Drafted Filleted Pocket make, from one
dialog, the features a user would otherwise make in four steps: the
extrusion, a draft of its walls, and fillets of its edges. The usual way is to put them in the tree as separate features (Pad, Draft, EdgeFillet...) that are redefined
one by one afterwards; OpenKangal does the same, so nothing of its own is
stored (`commands::drafted_pad`).

## Dialog

Rows: Length, Profile (a sketch, a planar face or a planar curve,
part-options.md §2), Reverse Direction, Second Limit
(selection box: a plane or planar face, empty = the sketch plane), Draft
angle (default 5 degrees, 0 = no draft, below 90), Neutral element (First
limit / Second limit, default Second), Lateral radius, First limit radius,
Second limit radius (default 1 mm each, 0 = no fillet), Note. The Profile
box waits first; after a pick the Second Limit box waits. An empty box is
no error: OK says what is missing. The preview is the extrusion's tool.

## What OK makes

In one undo step (`checkpoint_from` the state before the first feature):

1. A Pad / Pocket of the profile: first limit Dimension `length`, second
   limit Up to plane on the Second Limit when one is given. The sketch is
   hidden.
2. A Draft (`DraftAngle`) when the angle is not 0: faces = the side faces
   the extrusion made (`Role::Side`), neutral = the Second Limit (or the
   sketch support) or the extrusion's end face (`Role::EndCap`), pulling
   direction = the sketch support's normal (turned over by Reverse
   Direction), as a mould opens: a pad's walls narrow toward its end, a
   pocket's toward its floor.
   On a face or a curve in place of a sketch there is no such feature: what
   stands on a whole face covers it, and walls flush with those below are one
   face with them, so a Draft would find neither its neutral element nor its
   faces. The extrusion has the angle itself (`Extrusion::draft`), about the
   plane of the profile; the first limit as neutral element and a second
   limit are refused there (`err_dfp_face_neutral`).
3. Up to three Edge Fillets, one per radius, on the sharp edges of
   the extrusion's faces as the draft left them: lateral (side with side),
   first limit (side with the end face), second limit (side with any other
   face: the start face, or the body face the pad stands on or the pocket
   cuts into). Smooth junctions (a line running into a tangent arc) are no
   edges to round. Groups with the same radius go into one fillet, so its
   corners are blended in one go (not one fillet per group; two
   fillets one after the other cannot always meet at a corner here).

Each step is updated before the next is added; when one fails, the
document is put back as it was, the dialog stays open and the note names the
failure. The edges are named with `Body::edge_name`, so the fillets follow
later edits of the pad as any fillet does.

## Not built

- The neutral element cannot be chosen independently of the limits; here it is one of the two limits, which covers the usual cases.
- Mixed fillet radii that meet at a vertex depend on the kernel's corner
  blends (fillet-corners.md); when the kernel cannot blend them the step
  fails with its message. A second limit radius on a pad standing on the
  body (a closed concave loop around its foot) is refused by the kernel
  (fillet-corners.md section 5).
