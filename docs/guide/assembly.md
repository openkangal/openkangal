# Assemblies and mechanisms

Put parts together, define how they touch, check that they fit and set them in motion.

## Example: a shaft in a flange

You need the flange from [Your first part](start.md) and a shaft: a cylinder 25 mm in diameter and 90 mm long,
with a collar 40 mm in diameter and 8 mm high at the bottom. Save both.

1. Choose **New Product** in the File menu.
2. Click **Existing Component** and select both files. The parts appear on top of each other at the origin.
3. Click **Fix Component**, then the flange, then OK. One part has to stay in place.
4. Click **Coincidence Constraint**, then the bore and the cylindrical face of the shaft. This aligns their
   axes. Click OK.
5. Click **Contact Constraint**, then the underside of the flange and the upper face of the collar. Click OK.
6. Click **Update All**. The shaft moves into place.
7. Click the shaft, then **Degrees of Freedom**. It has one left: it can still rotate, as it should.
8. Click **Clash**, then **Apply**. The list shows one contact and no clashes.
9. Now add the bolts. Click **Standard Parts**, type `M10 hex` and click the wall of a bolt hole. Tick **With
   washer** and **With nut**; the program picks a stock length that fits. Tick **And all like them in the part**
   to fill all six holes, then click OK. For more, see [Standard parts](standard-parts.md).

## Which constraint to use

| You want | Use |
|---|---|
| Two axes aligned, or two faces in the same plane | Coincidence |
| Two faces touching | Contact |
| A gap between faces | Offset |
| A fixed angle | Angle |
| The program to choose | Quick Constraint. It uses the first type that suits your selection |

**Graph** (tab Kinematics) draws the way, the speed and the acceleration of a joint or of a point you click. Type how
many seconds the motion takes. It needs no material and no study. **Mechanism Analysis** and **Analyze Constraints**
also say what is held twice and may be left out: that is information, not a fault.

## What counts, and what does not

**Component State** says what counts of the components you select. Switch one off, and it is gone from the view, the
checks, the lists and the mass until you switch it on again. Keep a jig out of the lists, let the parts of a kit count
one level up, or type the mass of a bought unit. Hiding is different: a hidden component still counts.

**Put into Product** moves components into a sub-assembly without moving them in space. **New Part at a Place** starts an
empty part on the face you click. **Generate Numbering** gives each part a number; it keeps it, and no other part gets it,
even if the part is deleted.

## Does the gap survive the tolerances?

**Tolerance Chain** adds up the sizes that make a gap. Click its two faces, then the two faces of each size on the
way from one side to the other, and type the tolerances: `0.1`, `+0.2 -0.1` or a class such as `H7`. You get the
worst case, the likely gap, and the size that matters most. The worst case is certain; the likely gap is not a promise.

## Set it in motion

1. Constrain the parts as above, but leave free whatever should move.
2. **Joints from Constraints** creates the joints. **Mechanism Analysis** tells you how many degrees of
   freedom are left.
3. Double-click a joint to give it a command, then open **Simulation with Commands**. A slider moves the
   mechanism. It stops at a limit or, if you wish, when parts clash.

## Troubleshooting

| Problem | What to do |
|---|---|
| A constraint is marked in the tree | Its face no longer exists, or it contradicts another constraint. Double-click it and pick again |
| Parts do not move | Constraints take effect when you click **Update All** |
| A check or a total says "Not included" and lists names | Those parts were left out, for the reason given next to each. The result covers only the others |
| A part is missing when you open the product | Use **Desk...** in the File menu to find or replace the file |
| "A part cannot take components" | Click the product in the tree, not a part |

## Limits

A product stores links to its part files, not copies of them. When you pass it on, include the parts, or let
**Send To Directory...** collect everything for you.

## Every command of this field

<!-- commands: start (tools/guide.py) -->

**Assembly Design › PRODUCT STRUCTURE**

| Command | What it does |
|---|---|
| [New Component](../TOOLS.md#new-component-asm_new_component) `asm_new_component` | Adds a component of the product's own: a sub-product that has no file of its own. |
| [New Product](../TOOLS.md#new-product-asm_new_product) `asm_new_product` | Adds an instance of a new product document to the selected product. |
| [New Part](../TOOLS.md#new-part-asm_new_part) `asm_new_part` | Adds an instance of a new part document to the selected product. |
| [New Part at a Place](../TOOLS.md#new-part-at-a-place-asm_new_part_at) `asm_new_part_at` | Makes an empty part in the product whose origin and axes are where you click. |
| [Existing Component](../TOOLS.md#existing-component-asm_existing_component) `asm_existing_component` | Inserts saved parts or products as instances in the selected product. |
| [Insert at a Position](../TOOLS.md#insert-at-a-position-asm_insert_at) `asm_insert_at` | Inserts parts or products from files at a position, several of each, beside each other. |
| [Rename Instance](../TOOLS.md#rename-instance-asm_rename) `asm_rename` | Changes the instance name of a component (Bolt.1 -> Bolt.Left) and its part number (what it is an instance of: Bolt -> BLT-M8), or the part number of the product itself. |
| [Replace Component](../TOOLS.md#replace-component-asm_replace_component) `asm_replace_component` | Puts another document in the place of a component: the instance keeps its place, its parent and the constraints on it; those whose elements the new document has still hold, the others are reported broken. |
| [Take the Document Found](../TOOLS.md#take-the-document-found-asm_take_found) `asm_take_found` | Gives components whose file holds another document than the one they were made with that document, without choosing the file. |
| [New Version from File](../TOOLS.md#new-version-from-file-asm_new_version) `asm_new_version` | Compares the product with a newer STEP file of it, part by part, and takes over what changed. |
| [Reuse Pattern](../TOOLS.md#reuse-pattern-asm_reuse_pattern) `asm_reuse_pattern` | Puts an instance of a component on every copy of a pattern of a part: bolts in every hole of a hole pattern, with their constraints copied onto each hole. |
| [Symmetry](../TOOLS.md#symmetry-asm_symmetry) `asm_symmetry` | Puts the mirror image of components on the other side of a plane: the same part turned where the part is its own mirror image, else a new mirrored part. |
| [Drill Through Parts](../TOOLS.md#drill-through-parts-asm_drill) `asm_drill` | Drills a hole through several parts of a product in one go, after they are put together. |
| [Weld](../TOOLS.md#weld-asm_weld) `asm_weld` | Welds two parts of a product: a fillet in a corner or a butt weld between two plates, kept as a thing with a number. |
| [Weld List](../TOOLS.md#weld-list-asm_weld_list) `asm_weld_list` | Lists the welds of a product with size, length, parts, process, metal, wire and time. |
| [Define Multi Instantiation](../TOOLS.md#define-multi-instantiation-asm_multi_instantiation) `asm_multi_instantiation` | Makes several new instances of a component, each a spacing further along a direction of the product. |
| [Fast Multi Instantiation](../TOOLS.md#fast-multi-instantiation-asm_fast_multi_instantiation) `asm_fast_multi_instantiation` | Makes the new instances of the selected component at once, with the values Define Multi Instantiation keeps as default. |
| [Set Free](../TOOLS.md#set-free-asm_set_free) `asm_set_free` | Lets a copy of a pattern or a mirrored component go its own way. |
| [Generate Numbering](../TOOLS.md#generate-numbering-asm_generate_numbering) `asm_generate_numbering` | Numbers the components of a product: every instance of one part or product gets the same number, the references in tree order. |
| [Component State](../TOOLS.md#component-state-asm_component_state) `asm_component_state` | Says what counts of a component: switched off, not in lists, without weight, its parts one level up, or with a mass typed by hand. |
| [Size of a Component](../TOOLS.md#size-of-a-component-asm_component_size) `asm_component_size` | Shows a component as one row of the design table of its part, or as one version of its product. |
| [Versions](../TOOLS.md#versions-asm_versions) `asm_versions` | One product in several versions: which components are there, in which size, with which values and where they stand, in one table. |
| [Loaded Components](../TOOLS.md#loaded-components-asm_loading) `asm_loading` | Says which components of a large product are loaded. |
| [Stand-In](../TOOLS.md#stand-in-asm_stand_in) `asm_stand_in` | Makes one light part of a product: what can be seen of it from outside, without its insides. |
| [Graph Tree Reordering](../TOOLS.md#graph-tree-reordering-asm_tree_reorder) `asm_tree_reorder` | Changes the order of the components of a product in the tree. |
| [Put into Product](../TOOLS.md#put-into-product-asm_move_into) `asm_move_into` | Puts components into another product of the tree; they stay where they are in space. |

**Assembly Design › MOVE**

| Command | What it does |
|---|---|
| [Manipulation](../TOOLS.md#manipulation-asm_manipulation) `asm_manipulation` | Moves components by dragging them in the view: along an axis, a line or an edge, in a plane or a face, or turning about an axis. |
| [Explode](../TOOLS.md#explode-asm_explode) `asm_explode` | Spreads the components of a product apart so that each can be seen: each moves away from the centre of the components beside it. |
| [Edit Compass](../TOOLS.md#edit-compass-compass_edit) `compass_edit` | Puts the compass on a component and moves the component by typed increments or to a typed position (Parameters for Compass Manipulation). |
| [Reset Compass](../TOOLS.md#reset-compass-compass_reset) `compass_reset` | Puts the compass back in the corner of the view. |
| [Snap](../TOOLS.md#snap-asm_snap) `asm_snap` | Moves a component at once so that one of its elements lies on an element of another: plane on plane, axis on axis, point on point. |
| [Smart Move](../TOOLS.md#smart-move-asm_smart_move) `asm_smart_move` | Snap that also leaves the constraint: the component moves onto the element and a contact or coincidence is created between them. |
| [Equal Gaps](../TOOLS.md#equal-gaps-asm_equal_gaps) `asm_equal_gaps` | Moves components in a row until the gaps between them are alike. |

**Assembly Design › CONSTRAINTS**

| Command | What it does |
|---|---|
| [Coincidence Constraint](../TOOLS.md#coincidence-constraint-asm_coincidence) `asm_coincidence` | Makes two elements of two components coincide: axis with axis, plane with plane, point with point, a point on a line or plane, a line in a plane. |
| [Contact Constraint](../TOOLS.md#contact-constraint-asm_contact) `asm_contact` | Puts two surfaces of two components in contact: two planar faces facing each other, a cylinder or a sphere on a planar face, two cylinders of equal radius, two cones of one angle, a ball in a cone. |
| [Offset Constraint](../TOOLS.md#offset-constraint-asm_offset) `asm_offset` | Keeps two planes (or a point and a plane) of two components at a signed distance. |
| [Angle Constraint](../TOOLS.md#angle-constraint-asm_angle) `asm_angle` | Sets the angle between planes or lines of two components, or about an axis (Planar angle), or makes them parallel or perpendicular. |
| [Middle Constraint](../TOOLS.md#middle-constraint-asm_middle) `asm_middle` | Keeps a component in the middle between two faces of another one. |
| [Axis System Constraint](../TOOLS.md#axis-system-constraint-asm_frame) `asm_frame` | Puts an axis system of one component on an axis system of another: nothing is left free. |
| [Copy with Constraints](../TOOLS.md#copy-with-constraints-asm_copy_constraints) `asm_copy_constraints` | Copies components with the constraints that hold them, and asks what the copy is held to. |
| [Fix Component](../TOOLS.md#fix-component-asm_fix) `asm_fix` | Fixes a component in space where it is: Update does not move it, and when Manipulation or the compass moves it away, the next Update puts it back. |
| [Deactivate / Activate](../TOOLS.md#deactivate--activate-asm_constraint_toggle) `asm_constraint_toggle` | Deactivates the selected constraints (activates them when all are deactivated): a deactivated constraint is kept but not applied. |
| [Update All](../TOOLS.md#update-all-asm_update) `asm_update` | Moves the components so that every active constraint holds: the component of each constraint's first pick moves, and a Fix in space puts its component back. |
| [Fix Together](../TOOLS.md#fix-together-asm_fix_together) `asm_fix_together` | Ties components into one rigid group: they keep their relative places, and Update and moves take them together. |
| [Quick Constraint](../TOOLS.md#quick-constraint-asm_quick_constraint) `asm_quick_constraint` | Makes the first constraint that suits two picked elements: contact for faces that touch, coincidence for axes, offset or angle measured where they are. |
| [Change Constraint](../TOOLS.md#change-constraint-asm_change_constraint) `asm_change_constraint` | Turns a constraint into another kind on the same two elements: an offset into a contact, a coincidence into an angle. |
| [Flexible/Rigid Sub-Assembly](../TOOLS.md#flexiblerigid-sub-assembly-asm_flexible) `asm_flexible` | Lets the components inside an instance of a product document move in this product, or makes the instance one rigid body again. |

**Assembly Design › SPACE ANALYSIS**

| Command | What it does |
|---|---|
| [Clash](../TOOLS.md#clash-asm_clash) `asm_clash` | Finds where the components of the product interpenetrate (clash), touch (contact) or come closer than a clearance: one row per pair, with its type and value. |
| [Sectioning](../TOOLS.md#sectioning-asm_sectioning) `asm_sectioning` | A section plane through the product: what it cuts out of each component is outlined on the plane in the 3D view, and the area of each cut is listed with the total. |
| [Exploded View in Steps](../TOOLS.md#exploded-view-in-steps-asm_taking_apart) `asm_taking_apart` | Takes a product apart step by step and puts it together again, as a film with a slider. |
| [Distance and Band Analysis](../TOOLS.md#distance-and-band-analysis-asm_distance) `asm_distance` | Measures the minimum distance between components, or shades the areas of one selection that lie within a band of distances from the others. |
| [Tolerance Chain](../TOOLS.md#tolerance-chain-asm_tolerance_chain) `asm_tolerance_chain` | Adds up the sizes that make a gap and says how small and how large it can become with their tolerances. |
| [Analyze Constraints](../TOOLS.md#analyze-constraints-asm_analyze_constraints) `asm_analyze_constraints` | Counts the constraints of the active product by state and lists the ones that need care: not satisfied, conflicting, broken. |
| [Degrees of Freedom](../TOOLS.md#degrees-of-freedom-asm_dof_analysis) `asm_dof_analysis` | Shows the motions the constraints leave a component: how many degrees of freedom, each translation direction and rotation axis, the axes drawn in the 3D view. |
| [Dependencies](../TOOLS.md#dependencies-asm_dependencies) `asm_dependencies` | Lists the constraints that tie a component and the components at their other end. |
| [Bill of Material](../TOOLS.md#bill-of-material-asm_bill) `asm_bill` | Lists what a product is made of, with quantities, and saves the list. |
| [Files for the Cutter](../TOOLS.md#files-for-the-cutter-asm_sheet_files) `asm_sheet_files` | Writes a cut file for each sheet metal piece, with how many of it are needed and a list. |

**Assembly Design › JOINTS**

| Command | What it does |
|---|---|
| [Revolute Joint](../TOOLS.md#revolute-joint-kin_revolute) `kin_revolute` | Joins two parts so that they turn about an axis (a hinge, a bearing). |
| [Prismatic Joint](../TOOLS.md#prismatic-joint-kin_prismatic) `kin_prismatic` | Joins two parts so that one slides along the other. |
| [Cylindrical Joint](../TOOLS.md#cylindrical-joint-kin_cylindrical) `kin_cylindrical` | Joins two parts so that they turn about an axis and slide along it. |
| [Gear Joint](../TOOLS.md#gear-joint-kin_gear) `kin_gear` | Couples the angles of two revolute joints by the teeth of two wheels. |
| [Rigid Joint](../TOOLS.md#rigid-joint-kin_rigid) `kin_rigid` | Joins two parts so that they move as one. |
| [Spherical Joint](../TOOLS.md#spherical-joint-kin_spherical) `kin_spherical` | Joins two parts so that they turn any way about a common point (a ball joint). |
| [Planar Joint](../TOOLS.md#planar-joint-kin_planar) `kin_planar` | Joins two parts so that one slides and turns on a plane of the other. |
| [Universal Joint](../TOOLS.md#universal-joint-kin_universal) `kin_universal` | Joins two shafts at an angle so that one turns the other (a universal joint). |
| [Screw Joint](../TOOLS.md#screw-joint-kin_screw) `kin_screw` | Joins two parts so that one moves along an axis as it turns about it (a thread). |
| [Rack Joint](../TOOLS.md#rack-joint-kin_rack) `kin_rack` | Couples a revolute joint and a prismatic one: a pinion moves its rack. |
| [Cable Joint](../TOOLS.md#cable-joint-kin_cable) `kin_cable` | Couples two prismatic joints: one part moves as far as a cable between them lets it. |
| [Even Shaft Joint](../TOOLS.md#even-shaft-joint-kin_even) `kin_even` | Joins two shafts at an angle so that both turn alike at every moment (a constant-velocity joint). |
| [Belt Joint](../TOOLS.md#belt-joint-kin_belt) `kin_belt` | Couples the wheels of a belt or a chain, and says how long it is. |
| [Point on Curve Joint](../TOOLS.md#point-on-curve-joint-kin_point_curve) `kin_point_curve` | Keeps a point of one part on a curve of another. |
| [Rolling Joint](../TOOLS.md#rolling-joint-kin_rolling) `kin_rolling` | Lets the curve of one part roll on that of another. |
| [Joints from Constraints](../TOOLS.md#joints-from-constraints-kin_from_constraints) `kin_from_constraints` | Makes the joints of a mechanism from the assembly constraints two parts already have. |
| [Edit Joint](../TOOLS.md#edit-joint-kin_joint_edit) `kin_joint_edit` | Changes the command of a joint, its limits, direction, law and zero, or the ratio of a gear, a rack or a cable. |
| [New Mechanism](../TOOLS.md#new-mechanism-kin_mechanism) `kin_mechanism` | Makes a new, empty mechanism in the active product. |

**Assembly Design › SIMULATION**

| Command | What it does |
|---|---|
| [Fixed Part](../TOOLS.md#fixed-part-kin_fixed) `kin_fixed` | Chooses the part of a mechanism that stays where it is. |
| [Mechanism Analysis](../TOOLS.md#mechanism-analysis-kin_analysis) `kin_analysis` | Shows the degrees of freedom and the joints of a mechanism, and what is missing before it can be simulated. |
| [Simulation with Commands](../TOOLS.md#simulation-with-commands-kin_simulation) `kin_simulation` | Moves a mechanism by its commands: by hand with a slider, in steps, or played. |
| [Trace](../TOOLS.md#trace-kin_trace) `kin_trace` | Shows the path a point of a part takes while the mechanism moves, and measures it. |
| [Graph](../TOOLS.md#graph-kin_graph) `kin_graph` | Draws the way, the speed and the acceleration of a joint or a point while the mechanism moves. |
| [Distance in Motion](../TOOLS.md#distance-in-motion-kin_distance) `kin_distance` | Shows how near two components come to each other while the mechanism moves. |
| [Clashes in Motion](../TOOLS.md#clashes-in-motion-kin_clashes) `kin_clashes` | Lists which parts run into each other while the mechanism moves, from where to where, and how deep. |
| [Swept Volume](../TOOLS.md#swept-volume-kin_swept) `kin_swept` | Makes the space a component takes while the mechanism moves. |

**Menus**

| Command | What it does |
|---|---|
| [New Product](../TOOLS.md#new-product-new_product) `new_product` | Makes a new, empty product (an assembly) and opens it in Assembly Design. |
| [Edit Constraint](../TOOLS.md#edit-constraint-asm_constraint_edit) `asm_constraint_edit` | Edits a constraint: its elements, its value, its orientation (a double-click on the constraint in the tree). |
| [Part Number Conflict](../TOOLS.md#part-number-conflict-asm_part_number_conflict) `asm_part_number_conflict` | Opens when Existing Component would insert a document whose part number another document of the product has: a part number is unique in a product. |
| [Edit Pattern](../TOOLS.md#edit-pattern-asm_row_edit) `asm_row_edit` | Changes a pattern of components: number, pitch, direction and the places left out. |

<!-- commands: end -->
