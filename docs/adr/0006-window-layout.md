# ADR-0006: One ribbon, the usual behaviour of large CAD programs

- **Status:** Accepted (project owner, 2026-11-16).
- **Context:** Large CAD programs often have toolbars on every edge of the window: Standard
  and workbench toolbars at the top, View at the bottom, the Sketcher's tools on the
  right, with the user free to drag them anywhere. That works for a user who has
  spent years arranging them, but it does not scale as commands are added (every
  new command family is another floating strip), a new user cannot tell where to
  look, and a program that must also fit a web page and a laptop screen needs a
  layout that degrades predictably. The owner wants their *behaviour* (command →
  selection → value → OK, selection → command, the specification tree, workbenches,
  constraint logic, dialogs with selection boxes), not its window furniture. One ribbon of named groups solves the problem.
- **Decision:** The window has one ribbon; the behaviour stays the usual one of large CAD programs.
  - Top row: the menus, then a **quick access bar** (New, Open, Save, Undo, Redo).
  - Below it **one ribbon**. From the left: the name of the current workbench, then
    the command groups of that workbench. A group is a few large icons with the
    group's name underneath; the name carries a down arrow and opens a menu with
    all the group's commands by name (so a group can hold more commands than it
    has icons). From the right: the workbench's **finish command** as a prominent
    green button (the Sketcher's "Finish Sketch", formerly "Exit workbench"), then
    the selection groups (SELECT, FILTER), which every workbench has.
  - A small, semi-transparent **navigation bar** floats over the bottom centre of
    the 3D view: standard views and display modes.
  - The specification tree floats over the top left of the view and the compass
    sits at the top right (as before); the status bar with the prompt stays at the
    bottom. There are no toolbars on the right or bottom edge.
  - When the window is too narrow, the groups of the workbench show only their
    names, then the selection groups too, then the groups that still do not fit
    move into an overflow ("more") menu placed after the last group that fits;
    every command stays reachable. The workbench name, the selection groups and
    the finish button always stay.
  - All of it is generated from the tables in `kangal-core/src/workbench.rs`
    (`Workbench::toolbars`, `Workbench::finish`, `QUICK_ACCESS`, `RIBBON_END`,
    `NAVIGATION`). Group names are i18n keys whose texts are in capitals (CREATE,
    CONSTRAINTS, …) so that they never clash with a command's name; button labels
    (tooltips, accessibility) remain the command names.
- **Why:** One place to look, a layout that grows by adding a group to a table, a
  navigation bar that stays out of the way, and a finish button that answers the
  question "how do I leave this?" without hunting for an icon. Nothing about the
  command model, the session or the dialogs changes: [ADR-0003](0003-session-events.md)
  holds, the GUI still only reports events and draws state.
- **Consequences:**
  - Screenshots, GUI tests and the acceptance lists were rewritten for the new
    positions; commands are found by their names, so tests did not depend on the
    old edges.
  - Free docking and toolbar customisation now means
    choosing which commands a ribbon group promotes and which groups show, not
    dragging strips around.
  - Command dialogs open at the top right of the 3D view, left of the compass,
    clear of the ribbon.
  - The Sketcher shows all icons from about 940 points and names only below that;
    the overflow menu keeps the ribbon intact down to about 520 points (tested
    from 1280 to 520, English and Turkish). A web build on a phone would need a
    different ribbon (a later decision).
  - The ribbon icons are limited to six per group; a group with more commands
    lists the rest in its menu only (`RIBBON_PROMOTED` in `app.rs`).

## Amendment 2026-11-18: every group is a toolbar that can be re-docked

- **Status:** Accepted (project owner request, 2026-11-18).
- **Context:** The single ribbon proved itself as the default, but two things
  pulled against it. SELECT and FILTER took about 250 points of the ribbon in
  every workbench although they are used far less than the workbench's own
  tools, so the Sketcher lost its icons early (at 800 points it showed three).
  And users of large CAD programs expect to put a toolbar where they work: the
  constraints at the right edge, the view tools on the left, a group floating
  next to the part.
- **Decision:**
  - The single ribbon stays **the default**. Every group is a *toolbar* of one
    kind: the workbench's groups, SELECT, FILTER and the view tools (one
    toolbar VIEW, the former navigation bar). A toolbar lives in a *dock*:
    the ribbon, the bottom bar (centred over the bottom of the view), the
    left or right edge of the view, or floating over the view.
  - Default: the workbench's groups in the ribbon; SELECT, FILTER and VIEW in
    the bottom bar, in that order. The workbench button and the Finish Sketch
    button are not toolbars and never move or hide.
  - A toolbar is dragged by its name (ribbon) or its grip (elsewhere); the
    docks show a drop highlight with an insertion mark. View > Toolbars shows
    or hides each toolbar and each dock but the ribbon, and resets the layout.
  - The layout is a user preference per workbench, stored with the ribbon
    pins (`ribbon_pins` version 4, key `layout`), never in the document. The
    model is plain data in `kangal-core/src/toolbar_layout.rs`; the window draws
    it, MCP reads it (`get_state.toolbars`) and changes it
    (`set_toolbar_layout`).
- **Why:** The ribbon keeps its predictability for a new user (nothing moves
  unless the user moves it, and "Reset layout" brings the default back),
  while a user with habits of their own gets the freedom to re-dock. Moving the rarely used
  selection groups to the bottom gives the workbench's own tools the room.
- **Consequences:**
  - The rule "there are no toolbars on the right or bottom edge" above no
    longer holds for a user who docks them there; the default layout has none
    on the edges.
  - Every dock plans its room: the ribbon degrades as before
    (`ribbon_plan::plan_ribbon`, now without the right-hand groups); the
    bottom bar, the side docks and a floating toolbar show whole toolbars
    while they fit and put the last ones into an overflow menu
    (`plan_strip`). The side docks are panels, so the view, the tree, the
    compass and the dialogs keep clear of them.
  - The Sketcher shows icons in all five groups at 800 points (three before).

## Amendment 2026-12-05: small buttons beside the large ones

- **Status:** Accepted.
- **Context:** A group showed at most four large buttons and refused a
  fifth. Part Design CREATE grew to ten commands (Pad, Pocket, Shaft, Groove,
  Hole, Stiffener, Rib, Slot, Multi-sections Solid, Removed Multi-sections
  Solid) and MODIFY to six (with Draft Angle and Thread/Tap), so the newer
  tools were reachable only through the group's menu, though toolbars usually show them all.
- **Decision:** A group shows **up to four large
  buttons and up to six small ones** beside them (`ribbon::MAX_LARGE`,
  `ribbon::MAX_SMALL`). Small buttons are icon only (tooltip, F2, family
  flyout as for a large one), stacked in columns of two so the group keeps
  the ribbon's one row height, and filled top to bottom in table order.
  - Every item of a group has one of three states, `ribbon::Pin`: Large,
    Small, Menu (only in the group's menu). Defaults come from the group's
    module: `Group::large` (or the first four) and `Group::small` (none unless
    named). Part Design CREATE: Pad, Pocket, Shaft, Hole large; Groove,
    Stiffener, Rib, Slot and the two Multi-sections tools small. MODIFY: Edge
    Fillet, Chamfer, Shell, Thickness large; Draft Angle and Thread/Tap small.
    Every Part Design CREATE and MODIFY command is one click away by default.
    Other workbenches name no small items yet, so their ribbons are unchanged.
  - The box beside an item in the group's menu now has three states (tick:
    large, small square: small, empty: menu only). A click steps large ->
    small -> menu -> large, skipping a size that is full; when both sizes are
    full a menu item is refused with a note (`ribbon_limit`). The tool search
    pin gives a button (large while there is room, else small) or takes it
    away. MCP `set_ribbon_pin` takes `size` (`large`, `small`, `menu`).
  - The model stays in `kangal-core/src/ribbon.rs` (`RibbonPins::pin_of`,
    `set_pin`, `step`, `show`); the stored preference is version 5 (per group
    `large`, `small`, `menu` lists); versions 1 to 4 are read with `show` as
    large and `hide` as menu (what the user saw then).
  - Narrow windows: the small columns go first, one column at a time (the
    group with the most columns, right-most of equals), then large buttons
    as before, then names only, then the overflow menu. Part Design shows
    every button from about 1220 points (tested at 1300 in English and
    Turkish); between about 1220 and 1140 the small columns go, below that
    the large buttons and the steps of the 2026-11-18 amendment follow. Every
    command stays in its group's menu.
  - A toolbar docked outside the ribbon (bottom bar, side dock, floating)
    shows its large and small items alike, as its one strip size.
- **Why:** The ribbon stays one row and compact (CREATE is 61 points wider
  than four large buttons), the most used tools keep their large icons, and
  no command needs a menu to be reached. A three-row stack would make the icons too small at the ribbon's 40 point
  height; two rows match the sketch palette's grid.

## Amendment 2026-12-10: workbench switcher and tab strip

- **Status:** Accepted (project owner request, 2026-12-10); the tab strip,
  the categories and the Sketcher row are replaced by the second amendment
  below.
- **Context:** The ribbon showed the workbench's name as a label at its
  left, and Part Design's two tabs (SOLID, SURFACE) as tiny buttons stacked
  under that name. Neither scales: more workbenches are coming (Drafting,
  Sheetmetal, more of Surface Design) and more tabs per workbench;
  the stacked buttons have room for two, and the only way to change the
  workbench was the Start menu, which listed Part Design and the Sketcher by
  hand.
- **Decision:**
  - The label becomes the **workbench switcher**, a button at the left of
    the ribbon as high as the ribbon: the workbench's icon over its name in
    capitals with a down arrow (PART DESIGN). A click opens a list of the
    workbenches under category headings (Mechanical
    Design: Part Design, Assembly Design, Sketcher; Shape: Surface
    Design, which is Part Design's SURFACE tab). Each row has its icon and
    name; the row of the workbench and tab shown is checked. A row that
    cannot be chosen now is disabled with the reason as its tooltip. The
    Sketcher row starts the Sketch command in a part (pick a plane or a
    planar face); without a part it is
    disabled. Choosing a workbench in the
    Sketcher finishes the sketch first; Assembly Design in a part, or with no
    document, opens a new product, and Part Design in a product a new part (the tooltip says so).
  - The switcher's list and the menu bar's Start menu (a sub-menu per
    category) are drawn from one table in `kangal-core`,
    `workbench::START_MENU`; a row is a workbench and the tab it opens on.
    The session decides how a row is drawn (`Session::start_row`) and what
    choosing it does (`Workspace::start`); the window only reports the
    choice. A new workbench is one row and one icon. Since 2026-12-26 the
    switcher has a drawer per category too: Design, Analysis, Manufacturing,
    Electrical (coming soon).
  - The tabs of a workbench of several are a **tab strip**, a row of 20
    points above its groups and right of the switcher (SOLID | SURFACE). The tab shown is underlined in the accent colour.
    Tabs that do not fit go into a "»" menu after the last one shown; the
    tab shown always stays in the strip. A workbench of one tab shows no
    strip and the ribbon keeps its height (60 points of groups); with tabs
    the ribbon is 20 points higher. Each workbench remembers its tab;
    Ctrl+PageDown and Ctrl+PageUp step through the tabs (round), reserved
    keys that no command can take.
  - Accessibility: the switcher is a combo box named "Workbench" whose value
    is the workbench's name; its rows are radio menu items with their names;
    the tabs are tabs with their names (tests press "SURFACE" as before);
    the "»" button is "More tabs".
- **Why:** One place, at the left where the eye starts, answers "where am I
  and how do I get elsewhere" for any number of workbenches, and a tab strip
  grows by a table row without taking ribbon width from the groups. Keeping the usual categories and the usual behaviour of a Start menu (finish the sketch, new product) keeps a trained user at home.
- **Consequences:**
  - The narrow-window plan is unchanged for the groups: the switcher takes
    the old label's place and width (about the name's width plus the arrow)
    and always stays, as the finish button does. The tab strip has its own
    row, so at 520 points both Part Design tabs still show; the "»" menu is
    there for workbenches of many tabs.
  - Part Design's ribbon is 20 points higher than before, so the 3D view is
    20 points shorter in it; the Sketcher's and Assembly Design's ribbons are
    unchanged. Snapshots of Part Design change.
  - Workbench icons are registered beside the command icons of the module
    that owns the workbench (`IconRegistrar::workbench_icon`), checked
    against the table at start-up.

## Amendment 2026-12-10 (second): one switcher, no tab strip

- **Status:** Accepted (project owner review of the first amendment,
  2026-12-10).
- **Context:** The first amendment named the same choice twice and in two
  ways: workbench names in the switcher (Part Design, Surface
  Design) and tab names in a strip beside it (SOLID,
  SURFACE). Its categories also put the Sketcher and Assembly Design
  under Mechanical Design only, though a sketch and an assembly are used
  with both part workbenches.
- **Decision:**
  - The tab strip is removed. The workbench switcher is the only place a
    workbench is chosen, and it uses the names of the workbenches: Part Design, Surface
    Design, Assembly Design, one flat list in that order. Headings
    show only when the table has more than one category; the menu bar's
    Start menu lists the rows directly while there is one.
  - The switcher shows the name and icon of the row shown now (SURFACE
    DESIGN on the surface groups), and the Sketcher's while a sketch
    is open; then no row is checked.
  - The Sketcher has no row: a sketch is started from the SKETCH group of
    either part workbench and left with Finish Sketch or by choosing a row.
  - Inside, Surface Design stays Part Design's second tab of
    groups (one document kind, one tool set per row); Ctrl+PageDown and
    Ctrl+PageUp still step between the two.
- **Consequences:** The ribbon is 60 points high in every workbench again
  (the 3D view gains the strip's 20 points). `ribbon_plan::plan_tabs`, the
  "More tabs" menu and `ribbon_tabs.rs` are gone. Tests choose a workbench
  through the switcher (`choose_workbench`) instead of pressing a tab.
  Snapshots of Part Design and Surface Design change.
