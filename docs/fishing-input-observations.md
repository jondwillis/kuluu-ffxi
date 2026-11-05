# Fishing input observations

Fresh controlled observations below supersede the earlier interpretation that Enter starts directional play.
Prompts and reel input can occur before Enter; a full-bar Enter attempt sent a terminal request and produced a line break.
The older captures remain historical evidence of their action order, with that causal interpretation withdrawn.

## Provenance

These observations cover the local trial server image `3177d4f6aeff` and Cleanup, character 3 on account 1001.
Native runtime source is `9805271`; its executable SHA256 is `5ed1c464224bb5619bae61acc2c6008f703dfc8cba44fc9fb40901b771d7592f`.
The reference pin is `feca21f0ad3393a44d6b87f328949f805cecd60e`.
Its executable SHA256 is `f864fbad908dc802aaafe1e501cce6a03b2ea14c912572684037002520606434`.
The game DLL SHA256 is `f2245d1c9d06e02c36624942483913f5120c0d40777fc1bb8703c6f4bda823e4`.
The reference used the muted baseline profile, retail DATs, empty overrides, and 1280x720 output.
All 36 effective graphics getters matched the preceding verified baseline; the chat log recorded only the control addon loading.
Native used muted 1280x720 logical output, UI scale 1, and private Low graphics settings.

The native state machine follows secondary `research/xim` implementation history.
That source does not establish behavior of the pinned executable.
No runtime fishing policy changed during these observations.

## Server setup

The original startup setting was `map.FISHING_ENABLE=false`.
A GM Lua assignment returned `true`, but a real cast still reported that fishing was disabled.
The assignment was reverted with affirmative readback before the probe exited.
This result does not establish why the effective gate stayed disabled.

The map binary names the same settings key and exposes a `reload_settings` console command.
Its container has no attached standard input, so that console channel was unavailable.
With all accounts offline, a guarded scope temporarily enabled the startup setting and restarted only the map service.
A real native cast then received the server's cast confirmation and a bite.
After both clients exited, the scope restored the original file byte-for-byte and restarted map again.
No other service, shared time setting, game asset, or client graphics setting changed.

The original startup-file SHA256 is `15dac1ab611a86fadc22edc2f0b3c3b36491e0ee4d9fd8c61ce153b84542025b`.
The restored restart occurred at `2026-11-05T04:38:26.335746086Z`.
Scope evidence is in `artifacts/input-acceptance-20261105/fishing/startup-setting/provenance.json`.

## Native input and cleanup

The temporary fixture supplied willow rod 17391 and twelve little worms 17396.
GM positioning placed Cleanup at Ailbeche, entity 17723401, in Northern San d'Oria.
The retained target was Ailbeche.
The host agent submitted Fish; subsequent mini-game inputs used physical key-drive events.
This opening route does not establish reference command-path parity.

The first cast timed out without input after the observer watched the wrong event name.
It supplies cast, bite, and timeout evidence only.
The second cast received a real bite after a thirteen-second server delay.
During phase 1, Enter started the native prompts, Right reduced fish HP from 2185 to 1705, and Escape gave up.
The server reported line retrieval; fishing phase cleared, the HUD disappeared, Ailbeche remained selected, and the root menu reopened.
A third real phase-1 cast was interrupted by an explicit-zone GM position command.
Actual zone transitions from unknown to 231 cleared fishing and its HUD; the root menu remained usable.
These checks establish current native input ownership and cleanup, without asserting reference controls or numerical fish-health fidelity.

Native evidence is in `artifacts/input-acceptance-20261105/fishing/startup-native/validation.json`.

## Initial reference location limits

The sequential reference trial began with byte-identical tracked pose, inventory, equipment, look, and health snapshots.
The NPC-overlap position and nearby fountain attempts returned “You cannot fish here.”
That initial trial established no reference cast, bite, target-retention contract, or manual fishing control.
A rejected location is a setup result; it does not prove a port translation defect.
The later shore trial below establishes a narrower reference contract.

Reference evidence is in `artifacts/input-acceptance-20261105/fishing/startup-reference/observable-spec.json`.
Both clients exited normally and restored their tracked inventory, equipment, look, health, GM level, and pose exactly.
The shared startup setting and map service were restored after all accounts were offline.

## Valid pinned-reference shore trial

The later trial reused the reference identities above and verified all 36 effective baseline graphics getters.
It used the same rod and bait, with temporary GM positioning supplied by the local server.
The canonical server dataset places fishing NPC Joulet at Port San d'Oria, zone 232, position `(-17.217, -2, -43.797)`, rotation 192.
The dataset SHA256 is `d663978a1526b54902411a98989e99cd97e1c8a7dd2d02738dff706f6c6a2d82`.
Dataset coordinates use height as their second component; control-state coordinates report height as `z`.
This setup is server fixture provenance, separate from client behavior evidence.

At that position, F8 selected Gallijaux, entity 17727611, at distance 2.51735.
Submitting `/fish` produced a cast and cleared the selected target.
A real server bite displayed a red Fish bar above the character.
A capture after Enter showed directional prompts.
That trial did not distinguish prompt activation from a terminal attempt or resolution animation.
ArrowRight rotated the camera in this configuration.
Numpad6, pressed for 120 milliseconds during a visible right prompt, was followed by a visibly shorter red Fish bar.
The camera remained stationary during that keypad probe.
Escape removed the fishing prompts and bar; chat reported giving up and retrieving the line.
After five seconds, control state reported status 0, an empty menu, and no selected target.

These observations describe this pinned executable, rather than proving every behavior's original-game provenance.
The first shore trial did not capture the effective keyboard layout.
The bar's numerical health, damage calculation, timing, packets, successful landing, zone interruption, and disconnect behavior remain unverified here.
The earlier native opening used a host-agent command at another location.
Its target retention cannot establish a mismatch against this slash-command reference opening.

Evidence is in `artifacts/input-acceptance-20261105/fishing/port-reference/`.
Frames 18 and 19 show the matched keypad probe; frame 21 shows settled cancellation.
The input journal records input order, durations, and prompt selection.
The later pre-Enter probe supplies separate keypad-response evidence without assuming Enter begins play.
The reference process was confirmed absent after `/shutdown`; its wrapper's terminal outcome was unavailable.
An explicit recovery restored every saved inventory, equipment, look, health, GM, and pose field with all accounts offline.
The startup setting was restored byte-for-byte, followed by a map-only restart at `2026-11-05T05:21:41.601486336Z`.
Scope evidence is in `artifacts/input-acceptance-20261105/fishing/startup-setting-port/provenance.json`.

## Keyboard layout and matched command-path check

A subsequent baseline launch showed Compact 2 selected under Config > Misc. 2.
No keyboard setting was changed during that reference observation.
The active-fight same-zone GM command produced an observed login transition from 1 to 2.
The player returned with HP 34, level 1, status 0, no selected target, and no fishing bar.
The root menu opened afterward.
The captured frames still showed “Downloading data”; full loading completion and exact transition timing remain unverified.
These results are recorded in `artifacts/input-acceptance-20261105/fishing/lifecycle-reference/observable-spec.json`.

The matched native launch used the same original-character fixture and an explicit private Compact 2 preset without overrides.
Native selected Gallijaux, then refused the typed `/fish` command with “You can't fish here.”
No cast or bite occurred, so this attempt supplies no further manual-control acceptance.
Wire position events confirmed the same coordinates and heading as the reference fixture.
The native gate passed wire coordinates directly into a Bevy collision query, bypassing the existing coordinate adapter.
This coordinate-space defect is separate from the unverified general water-probe policy.
Native evidence is in `artifacts/input-acceptance-20261105/fishing/shore-native/validation.json`.

Both clients exited normally and restored their tracked character fields exactly.
The temporary startup setting was restored byte-for-byte, with all trial accounts offline.

## Native coordinate correction

The corrected gate converts wire positions through the existing `ffxi_to_bevy` adapter before querying collision geometry.
An installed-system regression failed before that correction and passed afterward, including a dry column in the opposite direction.
The renderer suite passed 1901 tests, with seven existing ignores; all 898 native tests and strict Clippy passed.
The executable SHA256 is `90c47a02a451a2b9820ee7bafd65f30c06e6cd7b3a17d5e2930656f11d1762d9`.

At the matched shore, two typed `/fish` commands received server cast confirmation and real bites.
Enter started manual interaction; ArrowRight reduced native fish HP; Escape retrieved the line and cleared fishing presentation.
A same-zone GM command interrupted the second fight and cleared its fishing state and HUD.
The native root menu remained usable after cancellation and zoning.

The coordinate correction leaves separate discrepancies unresolved.
Native retained Gallijaux during casting and cancellation, while the reference cleared its target.
Native consumed ArrowRight as fishing input; the observed Compact 2 reference used it for camera rotation.
Native fishing presentation also differs from the reference bar and DAT prompts.
Target clearing, bindings, presentation, general eligibility policy, and selectable eligibility ownership retain separate open acceptance.

Evidence is in `artifacts/input-acceptance-20261105/fishing/corrected-shore-native/validation.json`.
The native process exited normally, and every tracked character field was restored exactly.
The temporary private keybind file was removed, and the startup setting was restored byte-for-byte with all trial accounts offline.


## Compact 2 left-side controls and rejected cast

A fresh baseline reference launch again showed Compact 2 selected, with all 36 effective graphics getters matching the earlier baseline.
During a visible left prompt, Numpad4 for 120 milliseconds was followed by a shorter Fish bar and stationary camera.
During a later visible left prompt, ArrowLeft for 350 milliseconds rotated the camera.
The character's position and heading remained unchanged, and Escape subsequently cleared the fishing interaction.
Together with the preceding right-side observations, this specifies keypad reel inputs separately from camera arrows for Compact 2.
Other keyboard layouts remain unverified.

Removing the ranged equipment with `/equip range` produced an equipment-removal message.
F8 then selected Gallijaux again.
Submitting `/fish` produced the missing-rod message and cleared the target, panel, and cursor without starting a cast.
This rejected command path also clears targeting; exact timing and other rejection paths remain unresolved.

Evidence is in `artifacts/input-acceptance-20261105/fishing/controls-reference/observable-spec.json`.
The reference exited normally, restored every tracked character field, and released the server setting after exact restoration.

## Native Compact 2 binding correction

Compact 2 now binds reel responses to Numpad4 and Numpad6 while retaining camera arrows.
Full and Compact 1 retain their preceding mappings; their reference fidelity remains unverified.
Explicit custom overrides retain priority, and Custom retains its existing Compact 2 base relationship.
The shared hint provider labels the keypad keys as Num4 and Num6.
The host verification driver can inject those two physical key codes, with its existing hold and release behavior.
This synthetic input check does not establish physical HID behavior.

All 902 native tests and 1902 renderer tests passed, with seven existing renderer ignores; strict Clippy passed.
An installed-plugin test verified one reel command across held frames, followed by clean key release.
The executable SHA256 is `83e57de1e06c05d7c23b6718998646dcaa81c97976f9bd631e604a299691a1d0`.
Built-source hashes and the final comment-only clarification are recorded separately in the source manifest.

Two real native bites supplied matching left and right prompts.
Numpad4 and Numpad6 each reduced native fish HP after their matching prompts.
Four camera-arrow holds, each lasting 350 milliseconds, rotated the view without changing native fish HP.
Escape cancelled the first fight; zoning interrupted the second fight and cleared its HUD.
The root menu remained usable after both transitions.
Rendered hints used the new keypad labels, although growing debug chat still overlapped the existing fishing panel.
HUD presentation, target clearing, other layouts, numerical damage, exact timing, and terminal disconnect acceptance remain separate.

Evidence is in `artifacts/input-acceptance-20261105/fishing/bindings-native/validation.json`.
The client exited normally, every tracked character field was restored exactly, and the temporary private keybind file was removed.
The original startup setting was restored byte-for-byte with all trial accounts offline.

## Rejection precedence and forced session end

At the earlier rejected Northern San d'Oria location, F8 selected Ailbeche before `/fish` reported “You cannot fish here.”
The target, panel, and cursor remained present, and player status stayed 0.
Removing the rod at that location produced the same location refusal and preserved targeting.
This differs from the missing-rod rejection at the valid shore, which cleared targeting.
These observations establish rejection outcomes and precedence, without locating each check inside the client or server.

After restoring the rod and moving to the proven Port San d'Oria shore, an accepted cast cleared Gallijaux and entered status 56.
F8 during that cast did not select an NPC.
A second `/fish` reported “You cannot use that command at this time” while the original cast continued to a real bite.
This busy case had no selected target; it does not establish behavior for an externally forced target during fishing.

During the resulting status-57 fight, the self-only server command `!logoff` ended the reference session.
Control state changed to login status 0 with no player or zone, and a fresh frame showed the character-selection lobby.
Fishing presentation was absent.
This verifies server-induced session termination, rather than network loss or timeout behavior.
Selecting Back in the lobby exited the process normally.

Evidence is in `artifacts/input-acceptance-20261105/fishing/boundary-reference/observable-spec.json`.
Every tracked character field was restored exactly; the original startup setting was restored with all trial accounts offline.
Bait-only rejection, numerical damage, exact timing, raw packets, other layouts, and broader lifecycle cases remain unverified.


## Equipment refusal target contract

A fresh baseline reference launch verified all 36 effective graphics getters and the active Compact 2 layout.
The reference identities, retail DATs, empty overrides, muted audio, and 1280x720 output matched the preceding trials.
At the proven Port shore, `/equip ammo` removed bait and F8 selected Gallijaux again.
Submitting `/fish` produced the missing-bait refusal, kept player status 0, and removed the target, panel, and cursor.
After reacquiring Gallijaux, `/fish kuluu-invalid` produced the same missing-bait refusal and target clearing.
This single extra-argument case does not establish general argument syntax.

The self-only GM setup then moved Cleanup to the rejected Northern San d'Oria fixture without replacing the bait.
F8 selected Ailbeche; `/fish` reported “You cannot fish here.” and preserved the target, panel, and cursor.
Together with the earlier missing-rod probe, this establishes location-refusal precedence over missing equipment at these fixtures.
These visible outcomes do not identify whether individual checks originated in the client or server.

The native correction specification clears targeting once for ready, missing-rod, and missing-bait attempts.
Location refusals preserve targeting, including when equipment is absent.
Existing busy handling remains unchanged; selected-target busy behavior has no matched reference observation.
Exact latency, raw packets, other locations, general eligibility policy, and all argument forms remain outside this acceptance.

Evidence is in `artifacts/input-acceptance-20261105/fishing/target-reference/observable-spec.json`.
The reference exited normally and restored every tracked character field exactly.
The original startup setting was restored byte-for-byte with all trial accounts offline.


## Native conditional target correction

The native slash outcome now carries the fishing gate to the existing target and command dispatcher.
Ready and equipment-refusal attempts clear targeting once; location and busy refusals leave targeting unchanged.
Outside busy states, the collision gate evaluates location before choosing an equipment refusal.
The existing local refusal and command-submission mechanisms remain; reference check origins have not been established.

An installed chat-plugin regression covers all five gate outcomes, exact command counts, and preservation of a subsequent selection.
The renderer regression independently removes rod and bait over dry geometry and expects location refusal in both cases.
All 903 native tests and 1902 renderer tests passed, with seven existing renderer ignores.
Strict production-library Clippy passed.
Strict all-targets Clippy found three pre-existing failures in unchanged test files; those are tracked separately.

The live executable SHA256 is `3d197b4f9ce0ea557d23746a0bd35c699055a5ee996539e672ab74c2e9540f51`.
At the matched shore, typed `/fish` cleared Gallijaux's panel and cursor, received cast confirmation, and reached a real bite.
A busy repeat produced a refusal while the original cast continued.
The complete event stream contained one cast and one bite, without asserting raw packet counts.
Escape cancelled fishing; the root menu reopened and a fresh Gallijaux selection remained available.

Missing-rod and missing-bait attempts cleared Gallijaux without another cast.
The observed extra-argument missing-bait case also cleared targeting.
At the rejected Northern San d'Oria fixture, location refusals preserved Ailbeche with full gear, missing bait, and missing rod.
Native target setup used `/target` instead of reference F8; equipment setup used the host Equip command instead of reference `/equip`.
The corresponding target, location, heading, and equipment prerequisites matched before each typed `/fish` comparison.
Game time and camera presentation differed; this acceptance covers target outcomes rather than whole-frame appearance.

Evidence and source hashes are in `artifacts/input-acceptance-20261105/fishing/target-native/validation.json`.
The final refusal rustdoc clarification differs from the live build; its source hashes are recorded separately and no code tokens changed.
The client exited normally, and all five tracked fixture snapshots were restored byte-for-byte.
Temporary private keybind settings were removed, and the original server startup setting was restored with every account offline.
General fishing policy, selected-target busy behavior, exact latency, packets, presentation, and selectable plugin ownership remain unverified or separately open.


## Contract and provenance audit

The fishing citation inventory is `docs/fishing-contract-audit.json`.
It maps all ten historical citation lines across seven files to 44 named contracts.
The inventory preserves the original citation snapshot and records current source hashes separately.
Three contracts have scoped matching outcomes; twelve have partial observations, five have mismatches, and twenty-three remain unverified.
One contract describes native Agent-profile automation, separate from default manual Player behavior.
These counts classify this inventory; they are not whole-feature acceptance totals.

Seven existing integration guards passed against an explicit retail install, profile `retail-2026-09`, with no overlays.
They check installed pose resources and native terrain queries.
They do not establish original-client routine dispatch, water eligibility, timing, or formulas.
The log is `artifacts/fishing-contract-audit-20261105/retail-dat-guards.log`.

Several comments now distinguish native policy from secondary-source history without changing executable code.
Numerical arrow cadence, response windows, regeneration, damage, golden-arrow selection, and resolution timing still require canonical evidence.
The decoded `move_frequency` parameter is not consumed by the current native machine.
That observation identifies a research question; it does not independently prove the reference formula.

The provenance review also found a control-setting coverage limit.
The left-keypad reference trial directly captured Compact 2; its reused earlier right-keypad trial did not capture that process's active layout.
A later Compact 2 readback cannot retroactively establish the earlier process setting.
The fresh trial below directly captures Compact 2 and a pre-Enter Numpad6 response, resolving that settings-coverage gap.
It also replaces the earlier causal interpretation of Enter.
The broader fishing audit remains open.


## Controlled pre-Enter input and terminal request

The fresh reference reused the pinned executable and game identities above, with all 36 effective baseline graphics getters checked again.
Frame `05-compact2.png` directly captured the selected Compact 2 layout before these casts.
No keyboard setting changed.

During the first genuine bite, status remained 57 across five no-input captures spanning six seconds.
A subsequent Enter press produced “Your line breaks” and status 60.
The sparse captures cannot establish that prompts never appeared between them.

A distinct bite supplied eight no-input prefix frames, followed by Numpad6 before any Enter.
The next frame showed a shorter Fish bar and a right arrow while status remained 57.
A later frame showed a left arrow; Numpad4 preserved the active fight.
Escape then retrieved the line and returned to status 0 without fishing presentation.
These observations establish pre-confirm reel input, without specifying exact damage, recovery, or wrong-direction rules.

A subsequent genuine bite showed a left prompt in frame `27-full-bar-before-enter.png`, before any Enter or directional input in that cast.
Enter then sent a captured outgoing `0x110` request with mode 3, `para=100`, and `para2=5`.
The same cast's incoming `0x115` parameters contained stamina 3162 and intuition 5.
The resulting line-break message and cleared presentation were captured; a later control read reported status 0 before normal shutdown.
This one full-bar observation alone does not establish the general percentage calculation, intuition relationship, or successful-landing policy.

The native machine currently waits for Hook before accepting directional input and uses Hook to start its Center state.
Those semantics differ from these reference observations.
The correction remains open in a separate control task; no runtime implementation changed during this observation.
Earlier after-Enter captures cannot establish that Enter starts play or isolate subsequent keypad damage from terminal-state presentation.

One intervening cast naturally caught nothing.
Another bite used different text and defeated the observer's initial message gate; its intended confirmation probe did not run.
That text alone does not establish the catch type.
The final probe instead required status 57 and a newly observed incoming fish packet.
These unsuccessful probes remain separately journaled and supply no confirmation acceptance.

The observable specification and filtered packet evidence are in `artifacts/input-acceptance-20261105/fishing/cadence-reference/`.
The adapter read only cached fishing packet IDs; no packets, fish statistics, or outcomes were injected.
The reference exited normally, all five tracked character snapshots were restored byte-for-byte, and the original server startup setting was restored.
All trial accounts were offline before the restoration restart.

## Confirm contract from identified original binary

Read-only research used the original packed game DLL identified above.
Its SHA256 is `f2245d1c9d06e02c36624942483913f5120c0d40777fc1bb8703c6f4bda823e4`.
Static decompression reproduced all 3,306,990 decoded text bytes in the existing unpacked image.
That image's SHA256 is `5c6c462ba3d316c0980687fc4264f58afcd344b3cadf2e4bef3949286c5d5dde`.
The reference pin remains `feca21f0ad3393a44d6b87f328949f805cecd60e`.

The packet registration, parameter initialization, fight update, numeric conversion, and outgoing packet builder establish the following bounded contract.
Raw addresses, byte-range hashes, disassembly, and research findings remain in ignored `artifacts/fishing-confirm-research-20261105/`.
Its `contract.json` separates research findings from the independent specification below.
No production behavior changed during this research.

### Independent observable specification

A genuine bite permits active reel interaction before Enter.
For the observed Compact 2 layout, Numpad4 and Numpad6 supply reel responses; camera arrows retain their separate behavior.
Enter confirms the current attempt instead of starting directional play.

Confirm during an active fight submits mode 3 with these values:

- `para`: truncate `100 × remaining stamina ÷ starting stamina` toward zero.
- `para`: use zero when starting stamina is zero.
- `para2`: preserve the incoming intuition's exact 32-bit payload.

Use the remaining simulation stamina, rather than the displayed bar's rounded value.
The reviewed original update maintains integer stamina bounded by zero and its starting value.
Do not infer matching stamina arithmetic from the percentage formula.

| Remaining stamina | Starting stamina | Confirm percentage |
| ---: | ---: | ---: |
| 3162 | 3162 | 100 |
| 3161 | 3162 | 99 |
| 1581 | 3162 | 50 |
| 1 | 3162 | 0 |
| 0 | 3162 | 0 |
| 0 | 0 | 0 |

These rows are contract examples, rather than additional captured runtime packets.
The existing live full-bar request, mode 3 with `(100, 5)`, corroborates the calculation and reflected intuition for that cast.

Depletion alone does not submit a terminal request in the reviewed fight path.
Manual play remains active for confirm, cancellation, timeout, or authoritative termination.
Confirm submits the attempt for server resolution; it does not predetermine a catch or line break.
After accepted submission, further confirm inputs must not duplicate that attempt.
Active-fight cancellation submits mode 3 with `(200, 0)`.
When both input queries fire together in the reviewed update, confirm takes precedence over cancellation.

Default Player behavior remains manual.
Agent automation is a separately selected native enhancement and may choose to confirm after depletion.
Its compatibility does not justify an Enter prerequisite for manual play.

### Acceptance scope

The numerical contract resolves the implementation prerequisite recorded in `kuluu-next-tcf0`.
It does not close that correction or the broader fishing audit.
The existing plugin and pure state machine remain the intended owners.
Implementation must preserve snapshot reconciliation, exclusive command submission, omission behavior, and zone/disconnect cleanup.

Required checks include native before-state reproduction, full/partial/depleted confirmation, cancellation, duplicate suppression, manual versus Agent behavior, and authoritative resolution.
Paired rendered and packet checks remain required for affected live scenarios.
Partial/depleted confirmation, successful landing, zero-starting-stamina runtime behavior, and simultaneous-input replay remain unverified.
Exact cadence, damage, regeneration, direction selection, held-input scoring, all keyboard layouts, and animation-dependent release remain separate audit contracts.

## Native confirm correction checks

The native correction uses the existing fishing plugin and pure state machine.
Reel prompts begin at the bite; Enter submits the attempt's remaining-stamina percentage and reflected intuition.
The semantic input is `Confirm`; the preceding `Hook` JSON spelling remains accepted as an alias.
Player depletion waits for confirmation, while the explicitly selected Agent profile retains automatic confirmation.
The existing binding identifier remains unchanged for saved keybind compatibility.

The initial live correction exposed a second input consumer.
Enter produced a line break and also opened the target-action menu.
That failed acceptance is preserved under `artifacts/fishing-confirm-implementation-20261105/native/`.
The fishing plugin now claims its actual keyboard and pad messages through the existing logical-key claim resource.
Its preceding physical world-input claim remains in place.
The existing ordering runs fishing before world input, followed by logical menu input.
No new schedule constraint or competing input owner was added.

The corrected executable SHA256 is `9db1f64264c30ffaa85a53df7c8f65a0fd017b13f1590f104e5f7c51f544cb9f`.
Its source identities are in `artifacts/fishing-confirm-implementation-20261105/native-v2/source-manifest.json`.
The fresh trial reused the shore fixture, muted native client, Compact 2 bindings, Low graphics, and 1280×720 logical output.

| Native case | Captured state before Enter | Observed server outcome |
| --- | --- | --- |
| Full | Stamina 2142/2142, intuition 22, directional prompt without prior Enter | Line break |
| Partial | Published stamina 2524/3300 after pre-Enter keypad input, intuition 5 | Line break |
| Depleted | Stamina 0/3168, no arrow, phase 1 after a one-second wait without Enter | Lost catch; too large for the rod |

These states do not establish exact outgoing packet values in the native live trial.
Published stamina is rounded; the calculation uses simulation stamina.
The depleted case verifies manual waiting and server-dependent resolution, rather than a successful landing.
Inspected frames show no unintended action menu after confirmation; the root menu remained usable afterward.
Fishing presentation still differs, including overlap with expanded chat in the depleted frame.
That presentation acceptance remains separate.

All 653 session tests passed, with one existing ignore.
All 906 native tests and 1902 renderer tests passed, with seven existing renderer ignores.
Strict production-library Clippy, the native build, formatting, and diff checks passed.
The combined-handler regression covers plugin omission, held logical input, exclusive confirmation, and normal world input after fishing clears.
Pure checks cover truncation, zero starting stamina, intuition bits, duplicate suppression, Agent automation, cancellation, and zone/disconnect cleanup.

Native evidence is under `artifacts/fishing-confirm-implementation-20261105/native-v2/`.
Both live native scopes exited normally, restored all five tracked character snapshots, and removed their temporary keybind file.
Both startup scopes restored the original server file and restarted map with all accounts offline.
No reference client was launched for this implementation trial.
These native checks alone left partial/depleted reference replay and successful-landing comparison open.

## Paired confirm and submitted-payload verification

A subsequent baseline reference trial reused the recorded executable, game, character, shore, rod, bait, and viewport.
All 36 effective graphics getters matched again, and frame `05-compact2.png` directly captured Compact 2 before casting.
No keyboard setting changed.

A checked, read-only reference adapter exposed maximum stamina, current stamina, and intuition from the previously identified original-binary state.
Guest addresses and layouts remain confined to that ignored adapter, with its hash recorded in the evidence.
Each genuine bite required a new incoming fish packet and matching maximum stamina and intuition before using those readings.
No statistics, state, or packets were injected.

At 1230/1800 stamina, Enter sent mode 3 with `(68, 25)`.
The retained post-confirm state corroborated truncation and reflected intuition.
A separate cast reached exactly 0/3038 stamina.
It remained at zero with status 57 through a one-second wait without Enter.
Enter then sent mode 3 with `(0, 5)`; the server reported a line break and returned the character to idle.
The root menu remained usable.

The initial short-pulse depletion trial and two subsequent held-arrow trials did not reach zero within their bounds.
Those incomplete attempts remain separate; only the final qualifying held-arrow trial supplies depletion acceptance.
The reference exited normally and restored all five tracked snapshots and the server startup file.

The final native executable SHA256 is `bb7f732c4e2c9882465a7d3566bb0df20507a7c9cacaee093c6225ebd863d0f4`.
It adds an opt-in debug record after a fishing subpacket's successful local send.
This records the constructed gameplay bytes before encryption, rather than a network capture or retransmission count.

| Native case | Submitted mode | `para` | `para2` |
| --- | ---: | ---: | ---: |
| Full | 3 | 100 | 5 |
| Partial | 3 | 65 | 20 |
| Depleted | 3 | 0 | 5 |
| Cancel | 3 | 200 | 0 |

Each case submitted one terminal request in its recorded native scope.
The packet checks verified opcode, twenty-byte length, player ID, target index, reserved byte, mode, and reflected intuition.
The depleted case stayed at zero without automatic submission until Enter, then received a Tricolored Carp from the server.
The earlier full and partial cases received line-break outcomes.
Cancellation retrieved the line and returned to idle without opening the action menu.
The root menu remained usable afterward.

Three intervening cancellation attempts naturally caught nothing; they supply no cancellation acceptance.
A separate cancellation-only replay completed that check using the same binary.
Both final native scopes exited normally and restored their five snapshots, temporary keybind file, and startup setting.
All trial accounts were offline before each restoration restart.

The comparison is scoped to confirmation semantics, pre-confirm input ownership, manual depletion, and terminal payload construction.
Both clients used 120-millisecond Enter inputs with the matched character and fixture class.
The fish draws and reel traces differ; these checks do not establish identical stamina trajectories or identical server-random outcomes.
Pure checks cover percentage boundaries, zero maximum, intuition bits, duplicate suppression, explicit Agent automation, and zone/disconnect cleanup.
The installed-handler check covers logical and physical exclusivity, held input, plugin omission, and subsequent world input.

The seven owned source files differ from their live build copies only in the two fishing modules' introductory rustdoc.
Built and final hashes are recorded separately in the source manifest.
All executable changes passed their relevant library checks, strict library Clippy, and the native build.
A whole-file formatting check found one unchanged currencies expression; its diff exactly matches HEAD.
The new logging hunk adds no formatting difference, and all other owned source files passed their formatting checks.

Evidence and comparison limits are in `artifacts/fishing-confirm-implementation-20261105/comparison.json`.
Per-run identities and results are under `reference/`, `native-v3/`, and `native-v4/` within that directory.
Exact damage, regeneration, cadence, held-reel scoring, all keyboard layouts, release timing, network failure, and presentation remain separate open contracts.
Successful reference landing and identical-draw outcome comparison remain unverified.
The existing command, eligibility, and presentation extractions retain their separate architectural acceptance.

## Retained recovery samples

The [recovery sample analysis](fishing-recovery-observations.json) checks three intervals from the existing genuine-fight journal.
Their observed gains are 48, 58, and 58 stamina with incoming regeneration 130.
Synchronous RPC timestamps bound each elapsed interval below 0.46 seconds.
No key changes occur within those intervals; all keys are released during the third interval.

Current native arithmetic adds two stamina per second or 140 on a miss for those parameters.
Its 0.6-second center cooldown permits at most one arrow resolution within each compared interval under ordinary real-time ticking.
The selected samples avoid zero and maximum clamps.
Those policies do not reproduce the recorded gains.

This identifies bounded numerical non-equivalence, without isolating the reference recovery mechanism.
The nearby screenshot shows a left prompt; the samples do not establish an arrow-free state.
Held input, prompt transitions, frame cadence, and discrete recovery remain relevant uncertainties.
No frame multiplier or replacement formula is inferred.
No live native trajectory comparison or original-game provenance claim follows from this source comparison.

The next observation needs a genuine post-damage fight with released keys, frame-indexed stamina, prompt transitions, and incoming parameters.
Record an observable numerical specification before changing the implementation.
The existing numerical audit remains open.

## Released-key recovery trials

The [live recovery report](fishing-recovery-live-observations.json) records two new genuine fights under the pinned baseline reference.
The executable, game, clean reference source, retail assets, empty overrides, and 36 effective graphics getters match the recorded baseline.
Both trials used Cleanup at the established shore with the same rod and bait identifiers.

The driver released all keys before a read-only Lua coroutine sampled 120 consecutive host frames.
The observer required incoming maximum stamina and intuition to match its checked state readings.
No guest state or packets were injected.

At regeneration 128, stamina stayed at 1317/2037 for every sample.
At regeneration 130, it gained 438 stamina over approximately 3.594 seconds before reaching the incoming maximum of 3100.
The 105 uncapped transitions contain 99 gains of four, five gains of six, and one gain of twelve.
The final cached outgoing fishing request remained mode 2, and the incoming fish packet remained unchanged.
These observations demonstrate recovery without held input and contradict the current native two-per-second policy for regeneration 130.

The first trial's absolute timestamps lost subsecond precision through JSON serialization.
The second trial subtracts the initial monotonic clock before serialization, preserving relative timing.
Host callback ordinals identify sampling frames; they are not original-game simulation tick counters.
The irregular increments do not justify multiplying recovery by render FPS.

The planned fresh keyboard-layout menu capture was omitted.
These samples therefore provide no new Compact 2 input-layout parity acceptance.
Their numerical window contains no held keys or input actions.
Prompt appearance was captured before and after sampling, rather than observed through a per-frame prompt-state provider.

Both fights were cancelled normally, with idle and root-menu frames captured.
Both clients exited normally and restored all five character snapshots.
The guarded server setting returned to its original bytes and disabled fishing state; all accounts were offline.
No client, driver, account, settings, build, or server mutation remains owned by these trials.

The recovery contract is now a demonstrated mismatch, while its replacement formula remains unresolved.
Original-binary research must resolve timebase, signed regeneration, rounding, and clamp semantics before implementation.
The broader numerical audit, lifecycle comparisons, and architectural acceptance remain open.

## Native recovery correction

The implementation follows the separately recorded [recovery specification](fishing-recovery-arithmetic.md).
`FishingMachine` now owns integer stamina and a millisecond-quantized clock with fractional elapsed-tick carry.
The reactor supplies actual monotonic elapsed time; movement retains its configured step policy.
Recovery uses signed regeneration and at most four elapsed ticks per update.
Neutral expiry applies no wrong-input penalty.

Directional responses wait for the next machine tick, keeping scoring before recovery and clamping.
A confirmation arriving behind a queued response waits for that calculation and retains priority over timeout.
Cancellation remains immediate unless confirmation was already accepted.
Abort clears pending responses, confirmation, and clock carry.
The existing input plugin retains physical/logical exclusivity and explicit Player/Agent selection.

The final native executable is `9efc0bae543afd6ce58d81bd12e1d34467baa59cd7af262b8cf9612e743ee74b`.
Genuine released-key trials produced these results:

| Incoming regeneration | Stamina interval | Elapsed seconds | Gain | Allowed gain error |
| ---: | --- | ---: | ---: | ---: |
| 128 | 1422 → 1422 | 4.355947 | 0 | 0 |
| 130 | 2696 → 2976 | 2.342148 | 280 | 16 |

The regeneration-130 result differs from the semantic rate by approximately 1.058 stamina.
Its difference from the time-normalized reference measurement is approximately 5.437 stamina.
Both remain within the tolerance recorded before implementation.
The same fight subsequently capped at its incoming maximum of 3100.
Enter submitted mode 3 with `(100, 17)`, reflecting that fight's intuition.
Cancellation submitted `(200, 0)`.
Submission counts match the recorded terminal inputs, including explicitly excluded fish draws.

An earlier binary passed both numerical cases before final review corrected confirmation priority at timeout.
Its evidence remains separate.
The final repeat verified regeneration 128 but exhausted its bounded search for regeneration 130.
A separate 130-only scope completed the missing case on the unchanged final binary.
That scope used 32 worms to accommodate bounded retries; item identifiers, rod, and shore remained unchanged.
No fish statistics or results were injected.

Final checks passed 662 session tests and 906 native application tests.
One existing session test remained ignored.
Strict session/native Clippy and the native build passed.
Exact tests cover signed arithmetic, fractional carry, capped stalls, neutral expiry, scoring order, confirmation priority, and abort cleanup.

All four native fixture scopes exited normally and restored their five tracked character snapshots.
All three temporary server-setting scopes restored the original file bytes, and temporary keybinds were removed.
The final two client processes were absent, and every trial account was offline.
No client, driver, port, account, build process, or server mutation remains reserved.
The isolated source checkout remains available for subsequent milestone checks.

The [correction report](fishing-recovery-verification.json) records identities, source hashes, comparison details, evidence, and limits.
This closes scoped recovery acceptance, rather than complete fishing fidelity.
Negative-parameter live trials, original clock phase, full prompt scoring, presentation, and broader lifecycle/architecture acceptance remain open.


The earlier root-named frames used Escape and showed the world; their labels do not establish menu usability.
A separate trial on the unchanged final binary repeated genuine bite, reel response, cancellation, and idle.
Physical Minus opened the visible Commands root on Status; Escape then closed it.
Both frames were inspected, and that fourth native scope restored its snapshots and temporary server setting.
This verifies native post-cancel input resilience, without asserting new reference geometry or binding-origin evidence.
