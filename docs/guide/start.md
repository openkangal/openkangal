# Your first part in ten minutes

In this tutorial you model a flange: a round plate with a boss, a central bore and six bolt
holes, 100 mm wide and 42 mm high. Along the way you learn the sequence that every part
follows: sketch, feature, finishing touches, material, save.

## Before you start

- **The program tells you what it needs next.** Watch the status line at the bottom left.
- **You can choose the command first or the geometry first.** Click Pad and then a sketch, or
  the sketch and then Pad. Both work.
- **Esc** cancels a command, **Ctrl+Z** undoes a step, and **F2** over a tool explains it.

To move the view, drag with the middle mouse button to pan, hold the middle button and then the
left or right button to rotate, and turn the wheel to zoom. If you have no middle button, hold
Alt and drag with the left button to rotate or with the right button to pan.

## 1. The plate

1. Start the program. It opens an empty part, with three planes in the tree on the left.
2. Click **Sketch**, then **xy plane** in the tree. The view turns to face the plane and the
   ribbon switches to the Sketcher.
3. Click **Circle**. Click the origin, where the two axes cross, then any point next to it.
   The centre of the circle is now fixed to the origin.
4. Click **Constraint**, click the circle, then click beside it to place its diameter.
   Double-click the number, type `100` and click OK. The circle turns green, which means it is
   fully defined.
5. Click **Finish Sketch**.
6. Click **Pad**, enter a Length of `12` and click OK.

## 2. The boss

1. Click **Sketch**, then the top face of the plate.
2. Draw a circle centred on the origin and give it a diameter of `50`, as before.
3. Click **Finish Sketch**, then **Pad**. Enter a Length of `30` and click OK.

## 3. The holes

1. Click **Hole**, then the top of the boss. Set Extension to **Up to last** and Diameter to
   `25`. To centre the hole, click the round edge of the boss; the two are now concentric.
   Click OK.
2. Click **Hole** again, then the top of the plate, next to the boss. Choose Up to last and a
   Diameter of `11`. The hole sits where you clicked. To place it exactly, click **Positioning
   Sketch**, double-click the point and enter `38` and `0`. **Finish Sketch** takes you back to
   the dialog. Click OK.
3. Click **Circular Pattern** in the TRANSFORM group. The hole is already selected. Click the
   wall of the bore to use its axis, choose **Complete crown** and `6` instances, and click OK.

## 4. Round the inner edge

Click **Edge Fillet**, then the edge where the boss meets the plate. Enter a Radius of `5` and
click OK.

## 5. Material and mass

Click **Apply Material** in the INSPECT group, type `S355` in the Search box, choose **Steel
S355** and click OK. **Measure Inertia** should now report a mass of 0.994 kg. If you get a
different value, compare your dimensions with the ones above.

## 6. Make a change

Double-click **Pad.2** in the tree, type `45` and click OK. The bore, the holes and the fillet
all adjust. That is the benefit of using dimensions instead of drawing by eye.

## 7. Save it

Press **Ctrl+S**. Part files have the extension `.kpart`.

## Troubleshooting

| Problem | What to do |
|---|---|
| OK does not close the dialog | The dialog says what is missing. Usually it is something you still have to click in the view |
| The profile is open | Two ends do not meet. **Sketch Analysis** shows you where |
| Hole.2 or the pattern failed | Double-click the feature marked in the tree. Its dialog gives the reason |
| Clicking has no effect | A filter in the bottom bar may exclude what you are clicking. **Reset Selection Filters** turns all filters off |
| You have lost sight of the part | Click **Fit All In** in the bottom bar |

## Where to go next

The [guide](README.md) has a chapter for every area of the program. If you prefer scripting, recipes 1
and 2 in [For agents and scripts](agents.md) build the same flange.
