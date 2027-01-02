# Pinned client feature census

Bead `kuluu-next-f6s0` tracks the inventory. The [register](feature-census.json) links discovery surfaces to scenario evidence. The selected baseline is game build [30261102_0](../reference/baseline.json). Each scenario identifies its own build and limits.

Use the [gameplay map](gameplay-coverage.json) for native implementation leads and open Beads. Use the following registers to reproduce observed behavior.

| Player workflow | Evidence and remaining boundary |
| --- | --- |
| Enter the game, zone, log out, or recover after defeat | [Entry](feature-census-entry.json) and [session transitions](feature-census-session.json) cover character selection, world entry and ordinary or forced departure. The [October creator](feature-census-october-creator.json) reached name validation and returned to the title. Supplying the [original viewer dictionary](feature-census-october-nations.json) enabled all three starting-nation previews. Final registration remains open. Network loss and reconnect need their own trials. |
| Move, observe the world, and navigate | [World](feature-census-world.json) and [camera](feature-census-camera.json) cover terrain, actor changes, first-person input and lock behavior. Remote actor appearance updates, including /displayhead, still need paired trials. The [navigation register](feature-census-navigation.json) distinguishes map controls from actual travel. The [weather register](feature-census-weather-hud.json) separates indexed weather and forecast text from visible HUD evidence. The [ferry register](feature-census-ferry.json) identifies terminal and deck events. The [airship register](feature-census-airships.json) covers four routes and the lost-item passenger task. The [Conquest trial](conquest-provider-observations.json) adds direct/selector entry, cached data, numpad cursor, rankings and one regional detail pane. Its nonzero and differently controlled data remain unqualified. Full ferry, airship and mount trips remain open. |
| Carry, examine, sort and equip items | [Item scenarios](feature-census-items.json) record selection, paging, ordering and equipment identity. The [October Potion trial](feature-census-october-potion.json) covers use and target cancellation. The [named-item trial](named-item-town-observations.json) records quoted self-use, ownership and target errors, and one NPC offer. Gathering-point use, stack merging and populated recycling remain open. |
| Fight, use magic or abilities, and collect spoils | [Combat scenarios](feature-census-combat.json) include a matched solo fight. The [October Cure trial](feature-census-october-cure.json) covers casting, interruption and insufficient MP. [Consecutive-frame captures](casting-time-dense-render-observations.json) distinguish displayed progress from action success. [Kupipi](feature-census-october-trust.json) was summoned and released. The [status effects register](feature-census-status-effects.json) indexes original names and icons. The [Mighty Strikes trial](feature-census-october-status-timer.json) separates the timed effect from its optional countdown. The [Fast Blade trial](feature-census-ability-names.json) covers the populated menu and out-of-battle refusal. The [gauge adapter](combat-vitals-byte-space-verification.json) reproduces 36 sampled endpoints through LDR and native HDR. The [initial combat-panel review](combat-vitals-initial-runtime-review.json) accepts bounded TP0 presence through Enter → Attack and one Escape. The [direct attack after-check](attack-on-menu-independent-review.json) verifies the later fix for missing Commands and help through one Escape. The [pulse callback trial](combat-vitals-tp-cadence-observations.json) records update/paint ordering for one baseline engagement. The [1000-TP trial](combat-vitals-high-tp-observations.json) records activation, complete pulse cycles and submitted layers. Native high-TP replay, other tiers, lifecycle and pacing remain open. November paired trials cover Wasp Sting from the battle menu, TP reset, and two-member party lot/pass. A continuous drop-positive fight through receipt and recovery remains open. |
| Talk to an NPC or enter a story event | [Events](feature-census-events.json) covers tutorial topics, nested confirmation and expansion deferral. The [town event resources](feature-census-town-events.json) supply candidates for further NPC trials. Other choice grids and interrupted story branches need captures. |
| Follow missions and quests | [Journals](feature-census-journals.json) distinguish entry routes, detail layouts and cursor behavior. [First Step Forward](feature-census-october-first-objective.json) covers acceptance, guide dialogue, rewards and the completed journal. Active cancellation and repeatable objectives remain open. |
| Buy, sell, trade or collect deliveries | [Commerce](feature-census-commerce.json) indexes vendor, auction, player trade, Bazaar and delivery states. Use each transaction’s stated fixture and return path. |
| Edit settings, use shortcuts and run commands | [Config](feature-census-config.json), [inputs](feature-census-bindings.json) and [command trials](feature-census-october-command-outcomes.json) distinguish selection, activation and resulting behavior. The [matched direct-command trial](direct-command-native-comparison.json) found eight refusals and a different Escape destination for /map. The [Map after-check](direct-map-verification.json) verifies silent direct entry and return to World. The [Help Desk trial](feature-census-october-helpdesk.json) establishes clamped navigation, skipped keyword prompt and parent return. Its native entry and cancellation counterpart passed the recorded two-pixel origin/panel tolerance and semantic checks. Keyword searches and support actions remain open. |
| Grow a job, inspect status and track currency | [Progression](feature-census-progression.json) records status panels, EXP and skill gains. An [ordinary 300 EXP award](feature-census-october-level-up.json) took WAR1 to WAR2. Subjob changes and spending remain open. |
| Find, invite and communicate with other players | [Social workflows](feature-census-social.json) cover party invitations, search criteria and chat. The [emote dispatcher](feature-census-emotes.json) identifies 48 gestures. Their visible and audible outcomes need matched trials. The [October phrase picker](feature-census-october-phrase-picker.json) shows how to browse, filter and insert an unsent phrase. Alliance and populated Linkshell cases require eligible characters. |
| Synthesize, gather and fish | [Crafting](feature-census-craft.json) distinguishes a fishing bite, line break and interruption. The [October synthesis trial](feature-census-october-synthesis.json) produced Arrowwood Lumber and populated History. The [gathering register](feature-census-gathering.json) identifies four point types and five outcomes. Live gathering, craft breaks and successful fish landing remain open. |
| Visit the Mog House | [Housing](feature-census-housing.json) records container availability and transfers. Garden activities, guest permissions and furnishing placement still need observations. |
| Prepare repeated actions | [Macros](feature-census-macros.json) records book navigation, editing and keyboard execution. Equipment-set application and multiline execution remain open. |
| Listen to game audio | [Audio](feature-census-audio.json) separates visible controls, media availability and playback evidence. The inspected camera recordings contain video only. |

## Scope exclusions

User decisions of 2026-12-04. Reopen a scope only with a new decision.

- PlayOnline viewer, launcher and configuration utility: excluded. They are outside `FFXiMain.dll`, and Kuluu replaces them.
- Other locales: excluded for 1.0. This covers Japanese, German and French text, language selection and IME input. The 39 other-locale layout names stay excluded on this basis.
- Platform behavior: out of scope for now. This covers window modes, resolution change, focus loss, screenshots, disconnect and reconnect, and crash recovery.

## Discovery coverage

The counts below use different units. A menu row, command spelling, action record and observed workflow can describe the same player action.

| Source | Accounted for | Interpretation | [Audit dispositions](feature-census-discovery-audit.json) |
| --- | --- | --- | --- |
| [Outdoor Commands](feature-census-roots.json) | 24 ordered rows across two pages, plus the own-house Mog House row | October frames establish both pages. A historical own-house fixture replaces Map with Mog House. | 25 observed |
| [Command names](feature-census-commands.json) | 277 primary spellings in 209 groups, plus `/yl`, one Kuluu literal and 72 Kuluu `//` extensions | Binary groups nominate spellings for trials. The secondary name sequence also contains `/yl`. | 210 observed, 73 excluded host-only |
| [Menu help and labels](feature-census-menu-data.json) | 1,625 October positions, including 73 empty, plus 13 help records added in 30261102_0 | 66 family and [remainder](feature-census-menu-data-remainder.json) groups, the 35 context-free tokens one by one, and blank ranges. | 66 observed, 27 alias, 6 shared mechanism, 8 excluded |
| [Action resources](feature-census-action-data.json) | 1,023 nonzero spell slots and 2,815 nonzero command slots | The eight spell markers are the magic-type word; the 21 command markers map one to one onto ability-name ordinals ([discovery audit](feature-census-discovery-audit.json)). The [English names and help](feature-census-ability-names.json) include placeholders and repeated labels. | 22 observed, 11 alias, 4 excluded |
| [Layout names](feature-census-layout-data.json) | 502 names: 499 across [13 October archives](feature-census-layout-extension.json) plus 3 added in 30261102_0 | Recorded reference states and reports witness 283 names. The [local state rebind](feature-census-layout-witnesses-t8.json) and [review of existing trials](feature-census-layout-witnesses-t9.json) include fourteen more, and the [Equipment compare and macro set sweep](feature-census-layout-witnesses-t10.json) three. The [Magic cast, Master Levels, Automaton, Blue Magic, Auction sort and Trust Ascension sweep](feature-census-layout-witnesses-t11.json) adds thirteen. 219 names lack a witness, including exclusions. The [Config Misc. 2, Font Colors, Log and gamepad software keyboard sweep](feature-census-layout-witnesses-t14.json) adds 4. The [two-client party, trade, treasure pool and Search sweep](feature-census-layout-witnesses-t13.json) adds 14. The [binding of earlier November records](feature-census-layout-witnesses-t15.json) adds 12. The layout gate lists the dispositions and open work. FFXiMain.dll references 407 of the 502 names. | 107 observed, 213 alias, 9 shared mechanism, 5 gap, 168 excluded |
| [System messages](feature-census-system-messages.json) | 527 positions in two original resources | 26 families, 22 unclassified positions, and placeholder, debug and blank ranges. | 24 observed, 4 alias, 12 shared mechanism, 16 excluded |
| [Battle feedback](feature-census-battle-messages.json) | 1,024 message positions | 27 families, 30 unclassified positions, and control-only, dummy, debug and diagnostic ranges. | 28 observed, 2 alias, 23 shared mechanism, 1 gap, 26 excluded |
| [Native composition](feature-census-native-composition.json) | 61 registrations in eight audited builders, plus 6 outside-composition areas | Native-only controls, shared providers and optional enhancements have separate dispositions. | 43 observed, 6 alias, 9 shared mechanism, 9 excluded |
| [Packet handlers](census/packet-handlers.json) | 169 S2C ids with a reference handler and 156 C2S ids the reference sends (0x08F, 0x0C5 and 0x0C6 added by the 2026-12-08 reconciliation) | Each handler or send site was read for its observable effect and joined to rows by feature. LSB names only nominate. | 239 observed, 11 alias, 27 shared mechanism, 1 gap, 47 excluded |
| [Event VM opcodes](census/event-vm-opcodes.md) | 216 dispatched opcodes | Most opcodes are script mechanisms that event rows exercise. Opcodes with a visible effect that Kuluu skips link a filed gap. | 45 observed, 166 shared mechanism, 1 gap, 4 excluded |
| [Settings and bindings](census/settings-and-bindings.md) | 112 Config fields, field groups and bindable actions | A row must exercise what the setting does. A row that only shows the field label does not count. | 97 observed, 7 alias, 3 shared mechanism, 5 excluded |
| [Interaction pairs](census/interaction-pairs.md) | 8 top pairs, 4 covered pairs and 14 later desk candidates | The top pairs and the later candidates link filed gaps. | 35 observed, 2 alias, 3 shared mechanism, 2 excluded, 3 unresolved |

The English startup path requests two archives containing 460 of the 499 October names. The language selector tables name only the Japanese, English, German and French archive pairs, so the other 39 names are other-locale or unselected legacy records. [Startup selection evidence](feature-census-layout-extension.json)

The [discovery audit](feature-census-discovery-audit.json) gives each of the 1,836 candidates one disposition. None remain unresolved. Event opcode 0x9E is excluded because no code reaches the only reader of its flag. Candidates that need a live trial link a census gap with an owner Bead.
A gap candidate becomes observed when each gap it links is scored and names no unpaired branch. Its links then name the gaps' scorecard rows.
The 2026-12-08 pass promoted 92 candidates and reconciled both directions. It added Trust Ascension packets s2c 0x08F and c2s 0x0C5 and 0x0C6. Its `reconciliation` record lists the mismatches.
Run `python3 scripts/discovery_audit_totals.py --check` after a disposition change. `--write` rewrites the counts in the audit, the completeness review and the table above.

## Geographic coverage

The [October zone-name tables](feature-census-zone-names.json) have 300 slots and 293 named IDs. Five are blank and two hold placeholders. Multiple IDs can use the same display name. The [event-directory audit](feature-census-zone-event-data.json) records which files resolve and which have ambiguous or missing event data.

The [visited-zone register](feature-census-zone-visits.json) counts an area when a frame and actor state identify the same in-world character. Its frozen 87-directory sample confirms Northern San d’Oria on October. O10 and O11 add West Ronfaure and Southern San d’Oria through placed fixtures. Historical captures also establish West Ronfaure, Port San d’Oria and Bastok Markets. A [September replay](field-population-observations.json) captured rabbit updates after the player’s own job and HP had appeared. The October migration smoke places Shadecheck in Selbina with weaker build provenance. Map previews count separately from player visits.

## Completion audit

Run `python3 scripts/parity_scorecard.py --check-census` before calling Survey complete.
It checks the known gap register against the parity scorecard and the Beads tracker.
`ERROR` lines are register defects. Open gaps are remaining survey work and are counted by family and fixture group.
The closing `SUMMARY` block holds the totals and the result. `--summary` prints only that block.
The scorecard is sharded by family in `docs/parity-scorecard/`. `_meta.json` holds the top-level keys. `<family>.json` holds that family's rows.
A family shard that passes 1.5 MB splits into `<family>.2.json`, `<family>.3.json` and so on. The hub scan limits each file to 2 MB.
To add a row, append it to the shard of its family and keep the row schema. To change a row, edit it by its `scenario` text.
A script must read and write the scorecard through `scripts/scorecard_store.py` (`load`, `save`). It writes `json.dumps(d, indent=1, ensure_ascii=False) + "\n"`.
`python3 scripts/shard_scorecard.py` rebuilds the shards from a monolithic `docs/parity-scorecard.json`. It does nothing when that file is gone.
The gap register is sharded by family in `docs/feature-census-gaps/`. `_meta.json` holds `bead`, `date` and `method`.
`<family>.json` holds `{"gaps": [...]}` for that family. A family that passes 1.5 MB splits into `<family>.2.json` and so on.
A shard holds the current state of each gap. Its fields are `state`, `needs`, `reachability`, `scorecard_rows`, `scenario`, `basis` and `evidence`.
It also keeps the routing keys of `triage`.
Those keys are `fixture_group`, `provider`, `reachable_on_xi_trial`, `staging*`, `client_contract`, `kuluu_state` and `route_*`.
History prose lives in the append-only `docs/feature-census-gaps/history/<family>.jsonl`. It holds dated fields such as `observation_2026_12_02`, `owner_history` and the other `triage` keys.
Each line is `{"scenario", "field", "value"}`. A `triage.<key>` field is one key of `triage`. The last line for a field wins.
A line with `"deleted": true` removes the field. `set` and `migrate --prefer legacy` write it when a history field is dropped.
The hot path does not read history. A reader that needs it calls `census_gaps_store.load(full=True)` or `show <gap> --history`.
A script must read and write the register through `scripts/census_gaps_store.py` (`load`, `load_gaps`, `save`).
By hand, edit a shard by `scenario` text, then run `python3 scripts/census_gaps_store.py compact`. It moves history fields into the history files.
`show` and `set` take the key `<family>: <scenario>`, copied exactly.
`python3 scripts/census_gaps_store.py set "<family>: <scenario>" state="scored 2026-12-05" needs=json:null` edits one gap. `json:null` removes a field.
`python3 scripts/census_gaps_store.py verify` checks duplicates, shard names, history fields left in shards and file sizes.
`python3 scripts/census_gaps_store.py migrate` converts a legacy `docs/feature-census-gaps.json` into shards and history, then removes it. It is safe to re-run.
The loader still reads the legacy file when it exists. A gap in both places with different content is an error. Pass `--prefer shards` or `--prefer legacy` to `migrate`.
`.gitattributes` merges history files as `union`, so two hosts that append to one family do not conflict.
Closed-gap prose in `docs/feature-census-triage-archive.json` stays as it is. New history goes to the history files.
`python3 scripts/next_batch.py --mode survey` lists the open gaps as fixture-group batches.
Use the discovery audit below to find missing candidates and reconcile their coverage.

Each gap needs a known `owner_bead` and a resolved disposition:

- `scored` — use an exact scorecard scenario or list the covering `scorecard_rows` as `family: scenario` strings.
- `alias` — identify the covering `scorecard_rows` and explain the shared behavior in the gap evidence.
  Name one of those rows in `alias_sample`. That row must come from a paired trial of this feature's own content.
  A static claim that two features share a mechanism does not close a gap. Record the claim and keep the gap open until the sample exists, or chart the gap as below.
- `excluded` — record the reason and supporting evidence for excluding the candidate from the census.

Two states are neither resolved nor survey work:

- `retail-only` — the reference response needs server input that only a retail server can supply.
  Record in `reason` the exact input that is unknown and the retail capture that would supply it.
  First rule out the [synthetic provider](synthetic-provider.md): a packet or event with known content can drive both clients.
  The gate counts these gaps apart from open gaps and does not fail on them. Reopen the gap when a capture exists.
- `charted` — a static reading of the pinned binary and data settled what the reference does, and no trial compared the clients.
  The `SUMMARY` counts charted gaps apart. They are never matched, and the project goal still needs their paired trial.
  [Charting a gap](../.agents/skills/bead-cycle/references/survey.md#charting-a-gap) gives the method and says which gaps qualify. The gate requires these fields:
  - `chart` — the file under `docs/` that holds the rule, with an optional `#section`.
  - `chart_game` — the game version that was read. The gap counts as open again when `reference/baseline.json` names another version.
  - `chart_unknowns` — a list with at least one entry: what the reading did not settle.
  - `chart_kuluu` — `same`, `differs`, `missing` or `unknown`, from reading Kuluu after the chart was written.
    It is a prediction from code. A scorecard `status` is an observation, so the two stay apart.
    A `differs` or `missing` gap goes to implementation first. Its one trial comes after the fix.
  When a trial later scores the gap, keep `chart` and set `chart_held`: `true` when the trial confirmed the chart, else `false`.
  `census_gaps_store.py set` and `add` refuse a gap that lacks `chart_unknowns`, `chart_kuluu` or `chart_held`.
  The `SUMMARY` reports that hit rate. Stop charting and tell the user when it falls below 8 in 10 over 10 or more trials.

Use exact scenario links when a gap spans multiple rows. The legacy `existing_row` field can point to a nearby scenario.
Open or partly scored entries still require survey work even when they have an owner.

Keep each open gap small enough for one trial to close:

- When a trial pairs part of a gap, narrow the gap to the paired part and score it with its rows.
  Keep each unpaired branch in the parent `state`, so it still counts as open. Never drop a branch.
- Add one new gap for a branch only when it is reachable now, or when it names a blocker that no gap in its chain records.
  Set `residual_of` to the parent `family: scenario` and give it its own owner Bead.
  The census check warns on a residual chain deeper than 2 and on a residual that repeats its parent's blocker.
- `needs` names the real blocker: a member Bead, a harness or fixture Bead, or a defect Bead.
  `next_batch.py --mode survey` lists these Beads with the number of gaps each one unblocks. Remove `needs` when the trial can run.
- `needs` never names a lock bundle. A bundle is a hold, not a blocker. Name its fixture in `bundle` instead; `bundle` never blocks.
- When a bundle leg ran and the blocker is not identified, write `needs: unknown-blocker:<bundle Bead>`.
  Such gaps wait until a worker identifies the blocker and files its Bead.
- `blocker_note` is one sentence on why `needs` has its value.
- A lock bundle is finite. [docs/feature-census-bundles.json](feature-census-bundles.json) fixes its members and records its acceptance.
  Set `acceptance_met` to the date and evidence when the acceptance holds, then close the bundle Bead.
  A new leg needs a new Bead. `next_batch.py` no longer offers a bundle whose `acceptance_met` is set.
- Open gaps fall into six waits, shown in the `open by wait` line of the `SUMMARY`.
  They are reachable, lock bundle, survey resource, implementation, unknown blocker and other.
  The class of a `needs` Bead comes from its data: label `lock-bundle`; label or title `harness`, fixture, provider or a `synthetic-provider`, `lock-fixture`, `infra` label;
  type `bug` or `feature`, or label `implement` or `needs-fix`. Label a Bead `survey-resource` to force the resource class.
  `next_batch.py --mode implement` ranks the implementation Beads by the open gaps they block.
- The `census` line also reports gaps scored and residual gaps added since a date or revision: `--since 2026-12-04` (default `yesterday`).
- `python3 scripts/census_blockers.py` rewrites `needs` from [the blocker table](feature-census-blockers-map.json).
  It skips a gap that changed since the table was written, so it can run again on a newer register. `--dry-run` previews it.
- `priority` is an integer from 0 to 4.

The [completeness review](feature-census-completeness.json) separates named candidates, executable observations, native implementation leads and paired acceptance. It ranks remaining player workflows and explains why closed scenario counts cannot establish global coverage.

The [UI citation contract audit](reference-citation-ui-contracts.json) separates executable witnesses from inherited implementation claims. Ten batches (UI-C1 to UI-C10) review all 69 indexed citations across the 22 cohort files. The linked audits cover target actions, maps, shops, dialog/items, weather/zone transitions, nameplates, target cursors, view_native input and graphics. Reviewed citations can retain unresolved behavioral contracts; their Beads keep those evidence gaps.

The protocol citation audit (kuluu-next-dwfc.6) reviews all 156 indexed citations across 27 files in four batches: [P-C1 decoders](reference-citation-protocol-decode-contracts.json), [P-C2 lobby](reference-citation-protocol-lobby-contracts.json), [P-C3 session](reference-citation-protocol-session-contracts.json) and [P-C4 snapshot](reference-citation-protocol-snapshot-contracts.json). Wire mismatches are filed as bug Beads (dwfc.6.2 to dwfc.6.4, 7m8.27.14, tbel.16). The events citation audit (kuluu-next-dwfc.3) reviews all 411 indexed citations across 15 files in five batches: [E-C1 dialogue](reference-citation-events-dialog-contracts.json), [E-C2 scene and cues](reference-citation-events-scene-cue-contracts.json), [E-C3](reference-citation-events-vm-contracts.json), [E-C4](reference-citation-events-vm2-contracts.json) and [E-C5](reference-citation-events-vm3-contracts.json) for the event VM. Handler contradictions are filed as Beads dwfc.3.1 to dwfc.3.14, f6s0.18.54 and f6s0.18.55. The actors citation audit (kuluu-next-dwfc.7) reviews all 160 indexed citations in three batches: [A-C1 camera](reference-citation-actors-camera-contracts.json), [A-C2 render](reference-citation-actors-render-contracts.json) and [A-C3 walker and input](reference-citation-actors-walker-contracts.json). Contradictions and missing traces are filed as Beads dwfc.7.1 to dwfc.7.8. The environment citation audit (kuluu-next-dwfc.8) reviews all 112 indexed citations in two batches: [EN-C1 scene](reference-citation-environment-scene-contracts.json) and [EN-C2 weather](reference-citation-environment-weather-contracts.json). Untraced mechanisms are filed as Beads dwfc.8.1 to dwfc.8.6. The effects citation audit (kuluu-next-dwfc.4) reviews all 293 indexed citations in three batches: [FX-C1](reference-citation-effects-particle-contracts.json) and [FX-C2](reference-citation-effects-particle2-contracts.json) for the particle simulation, and [FX-C3 scheduler and audio](reference-citation-effects-scheduler-contracts.json). Contradictions are filed as bugs dwfc.4.3, 4.4, 4.7, 4.12 and 4.13, and untraced mechanisms as dwfc.4.5, 4.6 and 4.9 to 4.11. The formats audit (kuluu-next-dwfc.5) reviews all 652 indexed citations in five batches: [FM-C1 DAT](reference-citation-formats-dat-contracts.json), [FM-C2](reference-citation-formats-particle-gen-contracts.json) and [FM-C3](reference-citation-formats-particle-gen2-contracts.json) for the particle generator format, [FM-C4 scheduler](reference-citation-formats-scheduler-contracts.json) and [FM-C5 misc](reference-citation-formats-misc-contracts.json). Contradictions are filed as Beads dwfc.5.1 to dwfc.5.14; FM-C5 found none on installed data. The fishing citation audit (kuluu-next-dwfc.2) reviews all 10 indexed citations in one batch, [FI-C1](reference-citation-fishing-contracts.json). Its October-identity evidence needs November revalidation (dwfc.2.2), and the hook timer width is filed as dwfc.2.3.

1. Identify the source build, language and enumeration method for every included discovery surface.
2. Give every candidate a stable disposition: observed contract, alias, shared mechanism, explicit exclusion, or unresolved caller.
3. Exercise reachable success, cancellation, refusal, state change and cleanup paths. Record fixture, input, output and evidence.
4. Separate historical observations from current-build evidence. Record native implementation and paired acceptance independently.
5. Reconcile menu, command, settings, input, data and event-driven entry points in both directions.
6. Publish outstanding gated scenarios and fixtures. Keep the goal active while required contracts or source surfaces remain unresolved.

Status on 2026-12-11 (`coverage_units.discovery_audit.completion_steps` of the completeness review holds the 2026-12-08 status):

- Done: steps 1, 2 and 5. Every surface records its build and method. Every candidate has a disposition. The two-direction reconciliation is recorded in the audit.
- Done, step 3: no census gap is open, and no scored gap state names a branch without a linked residual gap.
- Remaining, step 4: retail-only gaps need retail captures. Historical captures need current-build replay.
- Step 6: 5 audit candidates stay `gap`. Each links a retail-only gap, so none needs a re-read.
- Remaining: layout names with no reference witness. `python3 scripts/census_audit_gates.py --gate layouts` counts them.
- `python3 scripts/census_audit_gates.py` measures steps 3, 4 and 6 and the layout witnesses. Bead `kuluu-next-f6s0.83` holds the follow-up tasks.
- `python3 scripts/next_batch.py --mode survey --due` joins these gates with the scorecard and handoff checks. A survey run is needed only while it reports a trigger.
