<!-- Written by tools/guide.py from crates/kangal-mcp/src/map/aims.json: change that file, not this one. -->

# Assembly

Parts put together with constraints, clash check, sections, bill of material.

**Begin.** new_document with kind product, then insert_components with saved files. Fix one part (asm_fix), then constrain the others.

**Tools.** `tool_sets {"on": "assembly"}` lists those that are not in the first set.

**Limits.**

- Names of faces hold the instance: click_sub with feature flange.1.

## Commands

Each runs with `run_command`; `abilities {"at": command}` tells the keys of its dialog.

**Assembly Design › PRODUCT STRUCTURE**

- `asm_new_component`: Adds a component of the product's own: a sub-product that has no file of its own
- `asm_new_product`: Adds an instance of a new product document to the selected product
- `asm_new_part`: Adds an instance of a new part document to the selected product
- `asm_new_part_at`: Makes an empty part in the product whose origin and axes are where you click
- `asm_existing_component`: Inserts saved parts or products as instances in the selected product
- `asm_insert_at`: Inserts parts or products from files at a position, several of each, beside each other
- `asm_rename`: Changes the instance name of a component (Bolt.1 -> Bolt.Left) and its part number (what it is an instance of: Bolt -> BLT-M8), or the part number of the product itself
- `asm_replace_component`: Puts another document in the place of a component: the instance keeps its place, its parent and the constraints on it; those whose elements the new document has still hold, the others are reported broken
- `asm_take_found`: Gives components whose file holds another document than the one they were made with that document, without choosing the file
- `asm_new_version`: Compares the product with a newer STEP file of it, part by part, and takes over what changed
- `asm_reuse_pattern`: Puts an instance of a component on every copy of a pattern of a part: bolts in every hole of a hole pattern, with their constraints copied onto each hole
- `asm_symmetry`: Puts the mirror image of components on the other side of a plane: the same part turned where the part is its own mirror image, else a new mirrored part
- `asm_drill`: Drills a hole through several parts of a product in one go, after they are put together
- `asm_weld`: Welds two parts of a product: a fillet in a corner or a butt weld between two plates, kept as a thing with a number
- `asm_weld_list`: Lists the welds of a product with size, length, parts, process, metal, wire and time
- `asm_multi_instantiation`: Makes several new instances of a component, each a spacing further along a direction of the product
- `asm_fast_multi_instantiation`: Makes the new instances of the selected component at once, with the values Define Multi Instantiation keeps as default
- `asm_set_free`: Lets a copy of a pattern or a mirrored component go its own way
- `asm_generate_numbering`: Numbers the components of a product: every instance of one part or product gets the same number, the references in tree order
- `asm_component_state`: Says what counts of a component: switched off, not in lists, without weight, its parts one level up, or with a mass typed by hand
- `asm_component_size`: Shows a component as one row of the design table of its part, or as one version of its product
- `asm_versions`: One product in several versions: which components are there, in which size, with which values and where they stand, in one table
- `asm_loading`: Says which components of a large product are loaded
- `asm_stand_in`: Makes one light part of a product: what can be seen of it from outside, without its insides
- `asm_tree_reorder`: Changes the order of the components of a product in the tree
- `asm_move_into`: Puts components into another product of the tree; they stay where they are in space

**Assembly Design › MOVE**

- `asm_manipulation`: Moves components by dragging them in the view: along an axis, a line or an edge, in a plane or a face, or turning about an axis
- `asm_explode`: Spreads the components of a product apart so that each can be seen: each moves away from the centre of the components beside it
- `compass_edit`: Puts the compass on a component and moves the component by typed increments or to a typed position (Parameters for Compass Manipulation)
- `compass_reset`: Puts the compass back in the corner of the view
- `asm_snap`: Moves a component at once so that one of its elements lies on an element of another: plane on plane, axis on axis, point on point
- `asm_smart_move`: Snap that also leaves the constraint: the component moves onto the element and a contact or coincidence is created between them
- `asm_equal_gaps`: Moves components in a row until the gaps between them are alike

**Assembly Design › CONSTRAINTS**

- `asm_coincidence`: Makes two elements of two components coincide: axis with axis, plane with plane, point with point, a point on a line or plane, a line in a plane
- `asm_contact`: Puts two surfaces of two components in contact: two planar faces facing each other, a cylinder or a sphere on a planar face, two cylinders of equal radius, two cones of one angle, a ball in a cone
- `asm_offset`: Keeps two planes (or a point and a plane) of two components at a signed distance
- `asm_angle`: Sets the angle between planes or lines of two components, or about an axis (Planar angle), or makes them parallel or perpendicular
- `asm_middle`: Keeps a component in the middle between two faces of another one
- `asm_frame`: Puts an axis system of one component on an axis system of another: nothing is left free
- `asm_copy_constraints`: Copies components with the constraints that hold them, and asks what the copy is held to
- `asm_fix`: Fixes a component in space where it is: Update does not move it, and when Manipulation or the compass moves it away, the next Update puts it back
- `asm_constraint_toggle`: Deactivates the selected constraints (activates them when all are deactivated): a deactivated constraint is kept but not applied
- `asm_update`: Moves the components so that every active constraint holds: the component of each constraint's first pick moves, and a Fix in space puts its component back
- `asm_fix_together`: Ties components into one rigid group: they keep their relative places, and Update and moves take them together
- `asm_quick_constraint`: Makes the first constraint that suits two picked elements: contact for faces that touch, coincidence for axes, offset or angle measured where they are
- `asm_change_constraint`: Turns a constraint into another kind on the same two elements: an offset into a contact, a coincidence into an angle
- `asm_flexible`: Lets the components inside an instance of a product document move in this product, or makes the instance one rigid body again

**Assembly Design › SPACE ANALYSIS**

- `asm_clash`: Finds where the components of the product interpenetrate (clash), touch (contact) or come closer than a clearance: one row per pair, with its type and value
- `asm_sectioning`: A section plane through the product: what it cuts out of each component is outlined on the plane in the 3D view, and the area of each cut is listed with the total
- `asm_taking_apart`: Takes a product apart step by step and puts it together again, as a film with a slider
- `asm_distance`: Measures the minimum distance between components, or shades the areas of one selection that lie within a band of distances from the others
- `asm_tolerance_chain`: Adds up the sizes that make a gap and says how small and how large it can become with their tolerances
- `asm_analyze_constraints`: Counts the constraints of the active product by state and lists the ones that need care: not satisfied, conflicting, broken
- `asm_dof_analysis`: Shows the motions the constraints leave a component: how many degrees of freedom, each translation direction and rotation axis, the axes drawn in the 3D view
- `asm_dependencies`: Lists the constraints that tie a component and the components at their other end
- `asm_bill`: Lists what a product is made of, with quantities, and saves the list
- `asm_sheet_files`: Writes a cut file for each sheet metal piece, with how many of it are needed and a list

**Menus**

- `new_product`: Makes a new, empty product (an assembly) and opens it in Assembly Design
- `asm_constraint_edit`: Edits a constraint: its elements, its value, its orientation (a double-click on the constraint in the tree)
- `asm_part_number_conflict`: Opens when Existing Component would insert a document whose part number another document of the product has: a part number is unique in a product
- `asm_row_edit`: Changes a pattern of components: number, pitch, direction and the places left out

## Recipe: Assembly with constraints

A shaft with a collar, inserted into the flange from below.

```jsonl
new_document {}
run_command {"command":"sketch"}
click_feature {"feature":"xy plane"}
run_command {"command":"circle"}
sketch_point {"x":0,"y":0}
sketch_point {"x":12.5,"y":0}
run_command {"command":"exit_sketch"}
run_command {"command":"pad"}
set_field {"key":"f_length","value":90}
ok {}
run_command {"command":"sketch"}
click_feature {"feature":"xy plane"}
run_command {"command":"circle"}
sketch_point {"x":0,"y":0}
sketch_point {"x":20,"y":0}
run_command {"command":"exit_sketch"}
run_command {"command":"pad"}
set_field {"key":"f_length","value":8}
ok {}
save_file {"path":"shaft.kpart"}
new_document {"kind":"product"}
insert_components {"paths":["flange.kpart","shaft.kpart"]}
run_command {"command":"asm_fix"}
click_feature {"feature":"flange.1"}
ok {}
run_command {"command":"asm_coincidence"}
click_sub {"feature":"flange.1","kind":"face","name":"Face(#10:Side.1)"}
click_sub {"feature":"shaft.1","kind":"face","name":"Face(#6:Side.1)"}
ok {}
run_command {"command":"asm_contact"}
click_sub {"feature":"flange.1","kind":"face","name":"Face(#6:StartCap.1)"}
click_sub {"feature":"shaft.1","kind":"face","name":"Face(#8:EndCap.1)"}
ok {}
run_command {"command":"asm_update"}
list_constraints {}
run_command {"command":"asm_clash"}
set_field {"key":"f_clash_apply","value":true}
cancel {}
save_file {"path":"flange_with_shaft.kproduct"}
```

`list_constraints` reports `satisfied` for each constraint and how freely the parts can still move: the shaft has one
degree of freedom left, its rotation. The clash check finds one contact and no clashes.

## Then

[Mechanisms](motion.md), [Standard parts and materials](standard_part.md), [Drawing](drawing.md), [Strength](strength.md). More: [the chapter of the guide](../assembly.md).
