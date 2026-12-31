# Design note: Stiffener (Part Design sketch-based feature)

- **Code:** `crates/kangal-kernel/src/stiffener/` (`mod.rs` the fill, `tests.rs`),
  `crates/kangal-model/src/stiffener.rs` (profile chains, prisms, names,
  messages), `crates/kangal-cmd-part/src/commands/stiffener.rs` (dialog).
- **Behaviour:** Stiffener. The profile of a sketch (lines and
  arcs joined end to end, open or closed, one or more chains) is thickened
  and extruded until it meets the material of the body; the result is
  added to the body. The open ends of a chain are prolonged along their
  end tangents until they meet the material.
- **Rule:** a stiffener returns a solid that passes `check_solid`, or a
  one-line reason. Never a broken solid, never a rib hanging in the air.

## 1. Method: the fill

The rib is not computed by finding where each ray meets the body. The
caller builds a *tool* that is larger than the rib on every side where the
rib must stop at the material, and lets booleans cut it back:

1. The tool reaches *past* the body (a distance `reach` larger than the
   body's bounding box seen from the profile). Its faces that lie beyond
   the material are flagged **far**: the far cap or offset, and the end
   faces of prolonged chains.
2. Points of the original profile on the tool's boundary are the
   **anchors** (8 per element, inside the element).
3. `kangal_kernel::stiffener::fill(tool, far, anchors, body)` subtracts the
   body from the tool and splits the air into lumps (`up_to::lumps_of`):
   - when no lump holds an anchor, the profile lies in the material (a
     From Top sketch on the outer face of a floor):
     `StartsInMaterial`, `err_stiffener_in_material`, which says to sketch
     where the stiffener's top is, in the air;
   - when no lump holding an anchor meets the body: `NoMaterial`;
   - when a lump holding an anchor reaches a far face: `Through` (part of
     the rib would run on beyond the material);
   - otherwise the anchored lumps that meet the body are the rib.
4. Every face of the fill is mapped back to the tool face or the body
   face it comes from (boolean history), which gives the names.

So the prolonged ends stop at the material they first meet, the extrusion
stops where every part of it meets material, exactly, with booleans only.
Air reached only through a prolonged end beyond the first wall is a
separate lump without anchors and is dropped.

## 2. The tools

Let `plane` be the sketch plane, `n` its normal, `(t1, t2)` the two side
thicknesses (`Stiffener::sides`: with Neutral Fiber `t1/2` each, swapped
by Reverse direction (thickness)).

### 2.1 From Top

- Depth direction: `sign((centroid − plane origin)·n)` of the body's
  centre of gravity, flipped by Reverse direction (depth). The depth is
  the farthest corner of the body's bounding box along it; a body wholly
  on the other side gives `NoMaterial`.
- Each chain is offset in the sketch plane by `+t1` (left of travel) and
  `−t2`, the offsets joined by square ends, prolonged ends included; a
  failed offset or a region that is not simple gives
  `err_stiffener_self`.
- The region is extruded from the sketch plane (h = 0) to beyond the
  body. Far: the cap beyond the body and the square ends of prolonged
  ends. Anchors on the middle line at h = 0.

### 2.2 From Side

- Material side: the side of the profile (left of travel = +1) where the
  centre of gravity lies, seen from the profile point nearest to it;
  flipped by Reverse direction (depth).
- A closed chain whose inside is on the material side uses its inside
  region; otherwise the region between the chain and its offset by
  `reach` to the material side (halved up to 6 times if the offset
  fails, then `err_stiffener_side`). Far: the far offset and the end
  lines of prolonged ends.
- The region is extruded from `−t2` to `+t1` along `n`. Anchors at
  mid-height on the profile faces.

Chains of one sketch are united before the fill (crossing ribs).

## 3. Dialog

Stiffener Definition: Mode (From Side / From Top), Thickness1,
Thickness2 (shown only without Neutral Fiber),
Neutral Fiber, Reverse direction (thickness), Reverse direction (depth),
the Profile box (a sketch; the sketch selected before the command fills
it), the note row. Sketch Analysis rows appear only when the sketch holds
nothing a stiffener can use. The preview is the rib. OK commits one undo
step and hides the sketch, like Pad.

## 4. Names

| Face | Name |
|------|------|
| From Side: face swept by an element (or its prolongation) | `Side`, the element |
| From Side: flat faces | `StartCap` (against `n`) and `EndCap` (along `n`), element: the smallest element id of the chain |
| From Top: first and second thickness side of an element | `Side` and `OtherSide`, the element |
| From Top: the top on the sketch plane | `StartCap`, chain element; it merges with a coplanar body face (a box rim) as any union does |
| Where the rib meets the body | no face of its own (the body's faces are cut) |

Faces are numbered in pieces (`number_pieces`) when one name has several
faces (a rib crossing another).

## 5. Patterns and parameters

`pattern::tool_sign` is `Some(true)`: a pattern or Mirror copies the
rib's tool, moved, and unites it (as for Shaft and Groove). Parameters:
`Thickness1`, `Thickness2`.

## 6. Messages

`err_stiffener_no_profile`, `err_stiffener_empty` (no lines or arcs),
`err_stiffener_profile` (branches, or a curve type other than lines and
arcs), `err_stiffener_thickness`, `err_stiffener_self`,
`err_stiffener_side`, `err_stiffener_no_material`,
`err_stiffener_in_material`, `err_stiffener_through`, `err_stiffener_no_body`.

## 7. Limits

- A From Top profile in the material is refused with where to
  sketch. Whether such a stiffener should start where the profile leaves
  the material (it would then rise from the floor's inner face) is not
  confirmed; until it is, the sketch goes where the top of the rib is.
- Lean needs a direction the part leaves the mould in: From Side has none.
- The rounds are no part of what a pattern copies.
- The thickness at the foot is held at the highest place found below eight points of
  every element, not at each place of an uneven floor.
- Splines, ellipses and full circles in the profile are refused (`err_stiffener_profile`);
  they could be taken. The stiffener has no offset of those curves.
- A pattern copy is not limited again at its new place (Keep
  specifications re-limits pads and pockets only); a copy at a place
  where the material is different keeps the original rib's shape.
- The usual From Top draws the rib until each point meets material
  separately; here the fill stops it at the first material the air
  meets, which is the same for ribs in cavities and on walls but may
  differ for undercut shapes (air closed off only partly).
- Thickness2 is hidden, not greyed, with Neutral Fiber (the dialog rows
  have no disabled state).

## 8. For a moulded part

`Stiffener.mould` (`RibMould`), code in `kangal-model/src/stiffener/mould.rs`.

**Lean.** From Top only. With the thickness `t`, the lean `al` of each side and the
height `H` above the foot or below the top, the rib is

```
t - 2 H tan al   above a foot held at t,      t + 2 H tan al   below a top held at t
```

thick. The sides of each tool are turned about their lines in the plane of the held
height (`kangal_kernel::draft`: an arc becomes a cone) before the tools are united and
the fill is made, so crossing ribs meet as leaning ones. Held at the foot: the highest
place below the middle line. A rib with nothing left at its top is refused.

**Rounds.** They lie on the part, so they are made after the union, first the foot, then
the top. The foot is where a side meets a face of the part that looks towards the top
(cosine above 0.3); on request every inner corner of the rib. In a corner of the angle
`a` a round of radius `r` adds, for each mm,

```
r^2 ( cot(a/2) - (pi - a)/2 )
```

**Heap.** The largest ball between the far side of a floor `s` and the rounds `r` at the
foot of a rib `t`: it touches the far side and both rounds, so
`(t/2 + r)^2 + (s + r - rho)^2 = (r + rho)^2` and

```
rho = ( (t/2 + r)^2 + (s + r)^2 - r^2 ) / ( 2 (s + 2 r) )
```

It is shown as `2 rho / s`. From which share on a mark is seen depends on the plastic and
is not said. When `rho > s + r` the ball touches the sides of the rib and nothing is told.

**Expected values.** Rib 3 at the foot, 1 degree, 20 high: 2.301797 at the top. Floor 2,
rib 1.2, round 0.5: ball 2.403333. The tests take the volumes from the formulas above.
