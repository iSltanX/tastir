---
name: tastir
description: Measure what a page really draws and check it against a design contract, then repair what is off and prove the repair by measuring again. Use when building, auditing or fixing the visual geometry of HTML (alignment to a grid, centring a label in its button, spacing, sizes from a scale, overflow and clipping, font identity), above all for Arabic and other right-to-left text, where the CSS box lies about where the ink is. Tools are the `tastir` MCP server (plan, measure, check, verify, repair, validate) or the `tastir` command line.
---

# Tastir: measure, check, repair, verify

Tastir does not trust the box. It renders the page in a browser, reads what the browser drew (boxes,
lines, baselines, the font file that drew each run), adds what only the font file knows (the ink of
every glyph, analytically), and checks all of it against a **contract** the designer declared. It
says **violation**, **pass** or **abstain**, with the numbers, and it never guesses.

Use it when a page must match a system (a grid, a type scale, centred labels, an alignment between
Arabic and Latin). Do not use it to judge taste: it checks the rules a contract states, nothing else.

## The loop

| Step | What | MCP tool | Command line |
|---|---|---|---|
| 1. Plan | Decide the contract: roles, rules, tolerances with their reasons. Plan it from an intent, or write it yourself (`tastir.contract/0.3` or `0.4`). | `plan`, or `validate` | `tastir plan intent.json --profile profile.json --contract contract.json`, or `tastir validate contract.json` |
| 2. Build | Write or edit the HTML. | | |
| 3. Measure | Render and read the page into a **scene** (`tastir.scene/0.2`). Keep the whole scene in a file (`out`). | `measure` | `tastir measure page.html --out scene.json` |
| 4. Check | Evaluate the contract on the scene. | `check` | `tastir check scene.json contract.json` |
| 5. Repair | For the violations the contract settles, apply an edit to a copy of the page, measure the copy, compare. | `repair` | `tastir repair page.html ...` |
| 6. Verify | Compare two scenes: what moved, what got better, what else changed. | `verify` | `tastir verify before.scene.json after.scene.json` |

## Planning from an intent

`tastir plan intent.json --profile profile.json --contract contract.json` (MCP tool `plan`, with `contract_out`) writes a `tastir.contract/0.4` document whose every value has a derivation. Sizes come from the declared scale, safe line heights from the ink of the script's corpus with the declared clearance (never from `line-height: normal`), the harmonization factor only for a target the intent declares, and the feasibility of each constraint with its reason. A grid may leave out one part (columns, column width, gutter or a margin) and `plan` solves it in whole numbers; rhythm and spacing come from `choices.base_unit` when not declared. Text in the harmonized second script takes its size from `font.harmonized-size.<role>` (the role size times the factor, not rounded), and `check` holds it, inner elements included, to that size.

Read the report before building:

- **`feasibility`**: each constraint is `feasible`, `infeasible` with its reason, or `abstain`. An infeasible item means the intent asks for something that cannot be met: tell the user, do not work around it. The command exits 1.
- **`unplanned`**: values the planner did not compute, and why. The command still exits 0 if nothing is infeasible, so read `summary.unplanned` and `summary.abstain`.
- **`sample-too-long`**: a content sample (`content[].text`) is measured up to 4096 code points. A longer one is not measured and not truncated; what needed it abstains with this reason and names the sample, and what depends on those values abstains with `depends-on-unplanned`. Shorten it or split it into several samples.

## Building and checking

`repair` already measures, compares and decides (step 6 inside it). Call `verify` by hand to compare
two scenes you measured yourself, for example before and after an edit you made without `repair`.

**No repair without re-measurement.** An edit is not a repair until a new measurement says so. Never
tell the user a page is fixed because you changed the CSS; tell them the verdict of the
re-measurement, with the numbers.

## Set up

The MCP server runs on standard input and output:

```json
{"mcpServers": {"tastir": {"command": "tastir", "args": ["mcp"], "env": {"TASTIR_PROBE": "/path/to/tastir/probe/src/cli.ts"}}}}
```

`measure` and `repair` drive a browser: they need `node`, the probe's dependencies
(`npm --prefix probe ci`) and Chromium. `validate`, `plan`, `check` and `verify` need nothing but the binary.
Relative paths are relative to the server's working directory; prefer absolute paths. Two things must
instead be relative paths inside that directory, without `..`: `contract_out`, and the font files named
by an intent you pass inline as `intent`.

Every tool call has a time limit, 120 seconds by default (`tastir mcp --timeout <seconds>`, `0` for
none). Over it you get a tool error starting `timeout:`; the server keeps answering. For `measure` and
`repair` the process and its browser are stopped. An error starting `busy:` means two earlier calls
that timed out are still computing: wait, do not retry in a loop. A `repair` stopped mid-write may
leave its copy incomplete, so do not use it.

## Reading a check

`check` returns `tastir.findings/0.2`. Read, in this order:

1. **`summary`**: `{violation, pass, abstain}`. This is the answer; the rest is the detail.
2. **Each finding with `outcome.status`**:
   - `violation`: `measured` against `expected` (the nearest allowed value), the signed `delta`, the
     `tolerance`. `geometry` says which shape was compared (`layout` box, `ink`, `control`,
     `visible`): never compare two different ones in your head. `elements[0]` is the subject.
   - `pass`: it meets the contract within the tolerance. Do not touch it.
   - `abstain`: **no verdict**, and that is a legitimate answer, not a failure. Read `reason`:
     `geometry-unknown` or `font-file-unavailable` (Tastir could not compute what the rule needs:
     measure again with `system_fonts`, or give the font file), `no-match` (the selector or id is
     not in the scene), `insufficient-members` (one member cannot be aligned with itself),
     `excepted-by-contract` and `not-adopted` (the contract set it aside on purpose),
     `not-applicable` (the rule does not apply to this element), `unit-not-convertible` (a value in
     `rem` or a ratio without its base). An abstention is never a pass: report it as unchecked.
3. **`diagnostics`**: what the check says about the contract itself (a selector it could not
   resolve, a rule with no members). Fix the contract, not the page.
4. **`evidence`** in a finding: why the number is what it is (the grid lines, the peers, the font).

Coordinates in a contract and in findings are **logical**: `inline-start` is the start of the
reading direction of the containing block (the left edge in an LTR page, the right edge in RTL),
`block-start` is the top. Do not translate them to left and right.

The box of an Arabic label can be centred while its ink sits several pixels off. `target: ink`
catches that, which `target: box` cannot. Which one the design means is the user's call (see
*What is experimental*): if the contract or the user does not say, ask.

## Repairing

`repair` takes the page and either explicit edits (`edits`: element id, CSS property, value), or
elements to centre (`centers`, with `axis`, `target`, `tolerance`), or a `request` document with
objectives. It writes `<page>.repaired.html` next to the page and leaves the page alone.

- Read `verdict.accepted` and `verdict.reasons`. A rejection names why: `sibling-moved` (the edit
  moved something it should not), `wrap-changed` (text now breaks differently), `new-clip` (something
  is now clipped), `objective-not-met` (the number is still outside the tolerance),
  `objective-unknown` (it could not be measured after the edit), `no-effect` (nothing measurable
  changed), `edit-not-applied` (the browser did not apply the declaration), and the rarer
  `unverifiable`, `style-changed`, `appeared`, `disappeared`. **A rejected edit never touches the
  page.** The rejected copy is left at `out` for inspection and the report says
  `output.is_a_repair: false` (with `in_place: true`, nothing is written). Do not hand that copy to
  the user as a fix: change the edit and try again, or tell them what blocks it.
- Keep `out` in the page's own directory (the default). A copy written elsewhere resolves the page's
  relative URLs from there, so fonts may fail to load and the edit is rejected.
- `side_effects` lists everything else that moved. Report them even when the edit is accepted.
- Overwrite the user's page (`in_place: true`) only when they asked for that. It is done only after
  an accepted edit, and it leaves `<page>.orig`.
- After an accepted repair, `check` the repaired page's scene once more (`after_scene` keeps it): a
  repair that fixed one rule must not have broken another.

## Output budget

Every result is cut to `max_bytes` (default 32768 over MCP). When it is cut, the result is a
`tastir.truncated/0.1` envelope: `document` holds the same document with its long lists reduced
(violations first, then abstentions, then passes; side effects before other changes), and
`budget.omitted` says, for each list, how many items there were, how many are kept and how many of
each class are left out. **Nothing is dropped silently**: if `budget.omitted` is not empty, you have
not seen everything, and `summary` still counts everything. To see the rest, call again with a
larger `max_bytes`, or `0` for the whole document. A file you ask for (`out`, `contract_out`,
`before_scene`) is always whole.

A `plan` report is cut too (`--max-bytes` on `tastir plan`, `max_bytes` over MCP), but its contract
never is: a contract missing derivations would be invalid. So the feasibility items go first, even
the infeasible ones (they are counted in `omitted_by_class`), and the result can exceed the limit
(`budget.below_minimum: true`). When the summary says something is infeasible and you cannot see it,
ask again with `max_bytes: 0`. If you only need the contract, pass `contract_out`.

## What is experimental

These work, but the default or the judgement behind them has not been calibrated with people. Say so
when you rely on one, and leave the choice to the user.

- **The harmonization** between scripts: no default target, and the planned factor is not a
  recommendation.
- **Whether the planned line heights look right.** The collision-free height is computed; for Arabic
  it comes to about 2.0 to 2.25 of the font size, untested with readers.
- **The 0.5 px tolerance** of the rules in the shipped profiles. The user can declare their own.
- **Which `target` centres Arabic text** (`ink`, `box` or `baseline`): no default.
- **How precise the rules are on real templates** has not been measured: treat a violation as a
  finding to look at, not as proof the design is wrong.

## Rules of conduct

- Check against the user's contract. If there is none, say so and propose one (declared values
  with tolerances and reasons); do not invent tolerances to make a page pass.
- Report the three states honestly: violations, passes and abstentions are three counts, and an
  abstention is "not checked", not "fine".
- Quote numbers with their unit and geometry (`ink`, 3.2 css-px), as the findings give them.
- Never edit the document to silence a finding; fix the page or ask the user to change the contract.
