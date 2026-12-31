# Agents, macros and the command line

**Belongs here:** every way to use the program without a hand on the mouse.

**Where:** `kangal-mcp` (tools, map of abilities), `kangal-macro` and `kangal-script`, `kangal-run`; tests in
`kangal-mcp/tests`, `kangal-commands/tests/general`. Pattern: [mcp](../patterns/mcp.md).
Notes: [mcp](../design/mcp.md), [agent parity](../design/agent-parity.md), [ability map](../design/ability-map.md),
[macros](../design/macros.md).

## The standard

| Of | What holds |
|---|---|
| Same power | What a person can do in the window, an agent can do, or the reason is written down |
| Newcomer | An assistant that never saw the program finds its way from the first message: aims, recipes, short pages |
| Answer | Says what changed, with units; short; an error names the choices there are |
| Numbers | Millimetres and degrees, always a decimal point, all digits; rounding is for people |
| Truth | The agent is told what the person is told: refusals, warnings, what was not taken |
| Bounds | Files only inside the root that was given; no way to turn on plugins, updates, sign-in or sharing |
| Journal | A recorded step does the same when played on another part, or says why it cannot |

## With every change

- The rows for agents in [fitting together](fitting-together.md).
- A command opens or closes to macros with a reason (`allowed.rs`).
- A closed way of the window goes into `ways.rs` with its reason, and is asked again each time the place is touched.

## At every update

The tools an agent sees are held against the version before. The list is `docs/seen-by-agents/now.txt`: each tool with its arguments, each
command with the keys of its dialog, their kinds, units and choices, **as the dialog opens** on an empty document. Keys that come only later are not in it.
Write it again with `AGENTS_SEE=1 cargo test -p kangal-mcp --test seen_by_agents` and read what changed.

| What must hold | Held by |
|---|---|
| Every command is seen, and every key it opens with has a name and a kind | `every_command_has_a_page_with_the_keys_of_its_dialog`, `every_command_can_be_run_in_every_state`, `the_list_of_what_agents_see_is_up_to_date` |
| Every key can be filled, those that come later too | not guarded; recipes and tests fill some |
| What the window can do, a tool can | `window_parity` |
| Every tool is described, says what it gives back, and stands in a set | `every_tool_has_a_name_a_description_and_an_object_schema`, `every_tool_declares_an_output_schema_and_its_structured_content_meets_it`, `every_tool_stands_in_one_set` |
| What is new stands in the map under an aim | `every_command_and_every_study_has_one_aim` |
| It is found by plain words | `words_find_the_aim`, for a sample; for what is new: review |
| Help and description say what the dialog has **in that state**. *A trial found a choice named in the help of a pressure that the dialog of a thin part lacks* | not guarded: review, and the trial below |
| Nothing went or changed its key, kind, unit or choices without being told | `what_is_gone_or_other_since_the_last_public_version_stands_in_the_changelog`, from the first list of a public version on |
| Units are said | lengths and angles by their kind; a plain number: review |
| Each workbench has a recipe | `every_workbench_is_shown_by_a_recipe`, with a list of those that have none yet |
| Recipes run | `the_short_recipes_run_as_they_stand`, `all_recipes_run_as_they_stand` (by hand) |
| First message, guide, skill pages and `llms.txt` are fresh | the first message is made from the map; the others by hand: `python tools/guide.py --check` |

**Before a release** an agent that does not know the program does a real job with nothing but what the program tells it. Each place where it
guessed, went wrong or gave up is a fault of a description or of a tool. This stands beside the
[trial by a person](people.md#3-what-only-a-person-can-judge), not in its place.

## Tests

`every_command_and_every_study_has_one_aim`, `every_command_has_a_page_with_the_keys_of_its_dialog`,
`what_the_window_changes_an_agent_can_change`, `every_window_and_question_has_a_way`,
`every_command_is_open_to_macros_or_closed_for_a_reason`, `every_command_can_be_run_in_every_state`,
`every_reading_tool_answers_in_a_length_that_can_be_read`; recipes of the guide run as tests.

## Who else is touched

The guide (recipes), the dialog keys (`f_*`): renaming one breaks scripts of people.

## Judged here

- "The agent could not do it" is a fault of the interface or of its description before it is one of the agent.
- An answer that was right for the window and wrong for the agent has two sources: find the one place.
