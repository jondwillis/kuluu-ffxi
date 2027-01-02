# Survey mode

Read this file before you work in survey mode. [The bead-cycle skill](../SKILL.md) holds the rules that both modes share.
A survey run is a triggered run: work only the triggers that `python3 scripts/next_batch.py --mode survey` prints above 0.
The run is done when that block prints `Survey due: no`.

- Observe the reference client and Kuluu in matched scenarios. Explore playfully; unexpected features count toward the census.
- Record each discovered feature as a census gap. Trial it in the same run when your fixture reaches it.
  Run `python3 scripts/census_gaps_store.py set "<family>: <scenario>" observation_YYYY_MM_DD=text`. It routes dated notes to history. After a hand edit of a shard, run `python3 scripts/census_gaps_store.py compact`. See `docs/feature-census.md`.
  See [the census](../../../../docs/feature-census.md#completion-audit).
- Use the reference source, binary research, and web research for FFXI features. Record provenance for each claim.
- Re-verify rows that are unverified or contentious. Prefer a decided state over a carried-over doubt.
- For each difference, record the reason class: `needs-fix`, `intentional`, or `undecided`, with the reasoning.
- Give an `intentional` row an intent: `remaster-presentation`, `port-addition`, or `reference-defect`. State what makes it deliberate.
- Score a presentation difference inside the 0.9:1 tolerance as matched. State the question for the user on an `undecided` row.
- Write the architecture into `design`: plugin boundary, semantic contracts, ordering, profile, and layout units.
- Group findings under epics so the implementer can work related Beads back to back.
- Audit discovery surfaces and reconcile known gaps before declaring Survey complete. Follow [the census completion audit](../../../../docs/feature-census.md#completion-audit).
- Close open gaps before you start a discovery audit. Start an audit only when no gap or resource work is reachable.

## Behaviour Beads with no open row or gap

This trigger counts open Beads whose behaviour the parity totals leave out. `python3 scripts/bead_coverage.py --list behaviour` lists them, best priority first.
The kind is a guess from type, labels and title, so read each Bead before you decide. The work is reading; it needs no client.
Give each Bead one result:

- File a row or a gap, as [the shared rule](../SKILL.md#a-row-or-gap-for-each-behaviour-bead) describes.
- Close it when its acceptance holds, or when another Bead owns the same behaviour. Name the evidence or that Bead.
- Label it `no-parity-row`, with the reason or the covering row in its notes. A parent whose children own the remaining work fits here.

Never file a `matched` row from a Bead's text. Split a large list among non-client workers by epic, and merge their shard edits as one batch.
Rows and gaps that this adds raise the open count. Report them as newly counted work, not as regressions.
New gaps then count as reachable. Trial them in priority order, as "Closing gaps" describes.

## Closing gaps

A gap closes on a paired observation of both clients. Static research records the reference rule and plans the trial; it does not score a gap.
A gap that a client binary answers in full can be [charted](#charting-a-gap) instead, which takes it off the survey list.
`python3 scripts/next_batch.py --mode survey` lists what gaps wait for, then the reachable open gaps by fixture group, residual gaps first.
A gap is reachable when no open Bead in its `needs` blocks it and no other session holds its owning Bead.

- Dispatch paired workers only from reachable groups. A worker sent to a blocked gap spends its budget rediscovering the block.
- `[owner closed]` in the list means that the owner Bead is closed while its gap is open. Look for the score on unmerged branches before you dispatch it.
  If no branch scored it, give the gap an open owner Bead.
- Give a paired worker one fixture group on a fixture that has worked before. Setup failures cascade, and a fresh fixture is cheaper than a debugged one.
  The worker stops and reports at the first fixture or setup failure. A non-client worker repairs the fixture, and the group goes back in the queue.
- When a trial pairs part of a gap, score the paired part and keep the rest in the parent state.
  Add a residual gap only when the branch is reachable now, or names a blocker that no gap in its chain records.
  Do not chain residuals deeper than 2. Never drop an unpaired branch: it stays in the parent `state` until it is paired.
- Name the real blocker in `needs`: a member Bead, a harness or fixture Bead, or a defect Bead. A lock bundle is never a blocker.
  Put the bundle in `bundle`; it names the fixture and never blocks. When a leg ran and the blocker is unclear, write `needs: unknown-blocker:<bundle>`.
  `unknown-blocker` gaps are diagnosed first. Do not send the bundle again for them.
  A non-client worker diagnoses them: read the bundle Bead comments, file the missing harness, fixture, or defect Bead,
  then set `needs` to that id and record `blocker_note`.
- A gap with `bundle` and no `needs` is reachable. Start a local server for it, or join an open, unmet bundle hold.
  Re-apply blocker rewrites with `scripts/census_blockers.py`; see `docs/feature-census.md`.
- Close a bundle when its acceptance holds. Record `acceptance_met` in `docs/feature-census-bundles.json`.
- When gaps wait for a Kuluu defect, make the defect Bead meet the handoff contract and raise its priority. Survey cannot close those gaps itself.
- Edit shared JSON registers by scenario text, not by position, and stage only your own hunks. Concurrent splits and closures shift positions.
- Pace GM commands. A burst can be dropped or applied twice; [Pacing and limits](environment.md#pacing-and-limits) gives the interval.
- [The census completion audit](../../../../docs/feature-census.md#completion-audit) defines the split, `needs`, `alias_sample`, and the `retail-only` and `charted` states.

## Charting a gap

Charting lets implementation start before a trial slot is free. It needs no slot, server, or client.
The first two live workers charted five gaps in 41 minutes for 366K tokens, so the saving is slots and time, not tokens.
Give one worker one gap. Two workers that held two gaps ran to twice their budget or did not start the second.
It is cheap where the handler is known and dear where the entry point is not; choose gaps of the first kind.
A blind test on 2026-12-27 got 14 of 16 verdicts right but often missed details. So a chart settles a rule, never a match.

Chart a gap when client code and data alone decide the answer:

- which message, menu row, order, default row, or refusal applies, and under what condition
- packet fields, and the client's reaction to a known packet
- which clip, routine, model, sound, or icon the client selects
- a formula or a threshold

Leave a gap open for a trial when static reading cannot settle it:

- on-screen timing, rates, loudness, colour, placement, or how something looks
- a server reply with unknown content, or the order in which two systems run
- a symptom that a user reported, a gap at priority 0 or 1, or a reading that contradicts a recorded observation with no cause found
- a gap whose fixture group runs in this session; the trial is worth more there

Split a gap that mixes both kinds. Chart the decidable part, and keep the rest open as one residual gap.

Work in this order. Code comments in Kuluu repeat earlier conclusions, so reading them first makes the chart confirm them:

1. Read the reference: the generated C, the unpacked binary, and the DAT files. `python3 scripts/reference_function.py ADDRESS` lists a function of the pinned game; add `--callers` to go up, `--refs` to find the code that holds a constant or address, `--data BYTES` to read a table, vtable or string, or `--string TEXT` to find a menu or resource name and its users.
   The folder `reference/xi-on-anything/generated` can hold another game version, so do not read it directly.
   Do not open Kuluu source, `docs/*observations*`, the Bead's notes, or the gap's `basis`, `evidence` and `reachability` yet. They repeat earlier conclusions.
   This overrides the worker rule to read the Bead first. The brief must hold the question.
   You may read the LSB server source for what a server sends. It says nothing about the client's reaction.
   Where the path calls Windows, read the host's version in `runtime/` too. The rule states what the original does; a different host result is an unknown.
   With no handler, menu, or opcode entry point after about 30K tokens, stop. Leave the gap open and record what you searched on the Bead.
   At 70K tokens on one gap, chart what you followed and list the rest as unknowns.
   For an event scenario, decode the scripts of the named actors too. The rule of an opcode alone does not say what the scene shows.
2. Write the chart in `docs/charts/<family>-<topic>.md`, one `##` section for each gap. Commit it before the next step.
   Give the question, the rule in observable terms, its inputs, where you read it, and the unknowns.
   Name function addresses, file ids and offsets. Never paste generated C or disassembly.
   State a rule only when you followed it from the input to the visible result. A step that you inferred is an unknown.
   When the reference prevents the scenario, the rule says what stops it. That is an answer, and the gap is charted.
   The input is the action that the scenario names. How the player reaches that screen is an unknown, unless the scenario asks it.
3. Read the Kuluu code and the Bead. Set `chart_kuluu`. Do not edit the rule to agree with Kuluu; a conflict is a finding.
   Search `docs/*observations*` for the opcode, packet or function names too. A recorded trial can expose a call that you missed.
   Set `missing` when Kuluu has no code for the behaviour, and `differs` when any stated point differs. List each point on the Bead. Say that the difference was read from code, not run.
   Judge the code on `main`. When an unmerged branch holds a fix, name the branch and commit on the Bead.
   `same` covers the stated rule only. You may add an unknown here. Change a rule only for new reference evidence.
   If the rule contradicts a recorded observation, look for the cause in the host. With a cause, chart it and name the cause.
   Without one, leave the gap open and note the conflict on the gap and the Bead.
4. Set the state:
   `python3 scripts/census_gaps_store.py set "<family>: <scenario>" state="charted <date>" chart=docs/charts/<file>.md#<section> chart_game=<version> 'chart_unknowns=json:["..."]' chart_kuluu=same`
   The store refuses a charted gap without `chart_unknowns` and `chart_kuluu`.
   `<version>` is the pin's form, such as `30261102_0`, not the date that `reference_function.py` prints.
   `<section>` is the heading in lower case with hyphens: `## Enter before s2c 0x08E` is `#enter-before-s2c-0x08e`.
5. For `differs` or `missing`, make the owning Bead a bug that meets the [handoff contract](../SKILL.md#handoff-contract), with the chart as its observation. Retitle the Bead to the fix.
   Add no scorecard row: no trial compared the clients. The gap keeps the Bead counted.
   When the fix lands, set `chart_kuluu=same`. The gap stays `charted` until a trial scores it.

### Charting worker brief

A coordinator gives a charting worker only its actor, Bead, gap text, question, chart file and leads.
Put two lines in the prompt itself: the worktree command as the first step, and "Do not run `bd show` before the chart commit". Workers act before they read this file, and one committed a chart on the coordinator's branch. The rest is here and applies to each charting worker:

- Start no client and no server, build nothing, and edit no `.rs` file. Prefix each `bd` command with `BEADS_ACTOR=<actor>`.
- Make the worktree with `worker_worktree.py --actor <actor> --base <coordinator branch>` and commit there. The coordinator claimed the Bead, merges and pushes.
- Follow the five steps above. Do not run `bd show`, or open Kuluu source, observations or the gap record, before the chart commit.
- Print only the part of a listing that you need. Large dumps made earlier workers use twice their budget.
- Give one worker one gap, or two gaps that share one mechanism. On 2026-12-27, nine workers with two or three gaps used 170K to 263K, and two of them left a gap unread.
- Budget: 150K tokens for the whole task. On 2026-12-27, 34 workers used 107K to 270K. Stop at about 30K with no entry point, leave the gap open, and record what you searched on the Bead.
  Pipe each listing through `rg` or `sed -n` for the lines you need. Unfiltered listings caused most of the excess.
- When the Bead owns other gaps, leave them open and keep their scope in the Bead. If Kuluu differs, give this gap a new child bug as its owner.
- Give each new Bead a parent. When the old owner has none, take the epic of its feature area. Do not use the label `no-parity-row` on a Bead that owns a gap.
- Before hand-back, `python3 scripts/parity_scorecard.py --check-census` must print no ERROR line, and the claim must be released.
- Commit trailers: `Bead: <id>`, then the `Co-Authored-By:` line of your own harness, with no blank line between them.
- Hand back once, in under 250 words: the rule in short, the unknowns, `chart_kuluu` with each point that differs, new Beads, commit hashes, and any fault in these rules or the tool.

A charted gap never justifies its own launch. `next_batch.py --mode survey` lists by fixture group the charted gaps that need no Kuluu fix.
Do not trial a `differs` or `missing` gap before its fix. That trial repeats the chart's verdict, and the fix needs a trial again.
On 2026-12-27, trials found a difference in 12 of 16 gaps charted `differs`, and one of the other four had been fixed in between.
Trial it early only when the fix is large and the chart leaves the decisive point unknown.
Give them to a paired worker that already has that fixture. Score the gap from that trial and set `chart_held` in the same `set` command; the store refuses a scored chart without it.

## Totals

Take totals from the `SUMMARY` block of `python3 scripts/parity_scorecard.py --check-census --summary`. Do not count truncated output.
Its `open by wait` line splits open gaps into reachable, lock bundle, survey resource, implementation, unknown blocker, and other.
The `charted` line counts rules read without a trial. Report it apart, never as matched or scored.
The `census` line gives scored and split counts since a date or revision (`--since`). Report both with the open count.
An implement session starts from `next_batch.py --mode implement`: it ranks the Beads that block the most gaps.
