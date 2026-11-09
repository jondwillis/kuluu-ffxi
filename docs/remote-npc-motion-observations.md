# Remote NPC motion observations

## Captured scenario

The subject was Zon-Fobun, entity 17739841, following its existing Bastok Markets patrol.
Readability observed the reference at a fixed position, with no movement input.
The trial used the baseline launcher profile, retail assets, empty overrides, and muted audio.
Effective graphics settings and fresh renders were recorded before sampling.

The reference pin was `feca21f0ad3393a44d6b87f328949f805cecd60e`.
Its executable retained the previously recorded local audio adapters; the source pin alone does not identify that executable.
Native observations used committed source `da63f3de1305814d8ce4626a585f01e5cc5f8e89`.
Complete executable hashes, settings, diagnostic sources, and captures remain under `artifacts/first-person-pose-20261103/`.

## Verification controls and provenance

The native `//fps` command is a development control registered in `CommandSet::Dev`.
It changes native frame pacing through `FramepaceSettings`; it is not evidence of an original game command.
Native trial v14 initially rejected `/fps`, then accepted explicit `//fps 15` and `//fps 30` requests.
Its initial screenshot labels do not establish those requested caps.
Only the corrected requests and measured host deltas support the pacing check.

The reference's recorded thirty frames per second and two ticks per frame are executable observations.
They do not establish the origin or availability of an FPS command in retail, the port, Windower, or Ashita.
Command spelling alone does not identify its owner.

A baseline launcher profile controls the port's recorded settings; it does not prove every enabled feature originated in retail.
Keep native controls, port additions, addon behavior, and independently verified original behavior distinct in evidence records.
Record unknown feature origins explicitly before using them to define native baseline behavior.

## Observable behavior

`npc-patrol-motion-reference-v4` contains 1,800 frame samples over 63.285 seconds and 81 incoming NPC packets.
Sampling required the expected entity identity and player status zero on every frame.
A passive callback timestamped only the subject's packets and was removed before shutdown.
No skeleton matrices were read.

The subject repeatedly entered walking and idle motion families.
No idle run shorter than one second appeared between complete walking runs in this capture.
This observation does not specify behavior under every possible packet delay.

`npc-patrol-native-v4` records native motion choices and arrival budgets using existing diagnostics.
One resumed movement update arrived after 0.729 seconds, exceeding the initial 0.5-second arrival budget.
Native selected idle for approximately 0.244 seconds before returning to walking.
Other short interruptions occurred after smaller budget overruns.

## Packet replay diagnostic

An independent headless driver replayed the reference's captured packets through the existing native prediction system.
It used reference sample times and callback frame indices, preserving packet order.
The driver seeded the initial position from the first reference sample.

Native prediction became stationary during two intervals where every captured reference motion track remained `wlk0`.
Those intervals spanned approximately 0.416 and 0.206 seconds.
Reference positions continued changing during both intervals.
This establishes a concrete comparison case for the existing arrival policy.

The replay is diagnostic evidence, not completed movement acceptance.
Control calls leave unsampled game frames between 300-sample chunks.
Comparisons across those boundaries require fresh state; the original replay did not account for them.
Transition comparisons must inspect every live motion track; the first track can remain idle while an incoming walk track gains weight.
The reference JSON bridge also rounds large absolute timestamps; subtracting the capture origin preserves useful timestamp precision.

## Validated arrival specification

`npc-patrol-countdown-reference-v5` adds 900 samples of movement counters, countdowns, simulation ticks, and actor positions.
The public entity position and the actor's world position agreed exactly in every sample.
The skeleton base position differed during movement and must not substitute for that world position.

For this ordinary NPC, each position packet supplied a movement counter containing 13 significant bits.
An increasing counter produced an arrival budget equal to its difference from the previous counter, plus eight logical ticks.
A decreasing counter used its new value plus eight ticks.
The observed counter wrap followed that decreasing-counter rule.

Each subsequent simulation step advanced toward the latest confirmed position by the step's fraction of the remaining budget.
The countdown decreased by the integer simulation tick amount.
The trial reported two simulation ticks per frame, and every uninterrupted countdown decreased by two.
Arrival snapped to the confirmed position when the remaining budget could not cover another step.
Subsequent idle frames retained that position.

A diagnostic replay checked each uninterrupted chunk separately after its first fresh position packet.
It matched all 875 remaining countdown values exactly.
Median position error was 0.000204 yalm; maximum error was 0.000955 yalm, including rounded capture coordinates.
This validates packet application phase and the arrival rule for the recorded patrol.
It does not establish PC, monster, pet, teleport, or alternate frame-pacing behavior.

The implementation must preserve current and preceding packet counters, plus position-update revisions, through the session and snapshot boundary.
The preceding counter belongs to the newest packet, even when a snapshot coalesces several packets.
Revisions must distinguish a fresh position packet from an unchanged record repeated in another snapshot.
Metadata-only updates must preserve the previous position update.
Actor removal, zone changes, and disconnects must discard retained arrival state.

For the recorded patrol replay, require exact countdown agreement and maximum position error below 0.002 yalm.
Keep native legacy policies available for unobserved entity classes and unsupported arrival branches.
Verify normal walking, actual stops, repeated position updates, counter reset, and counter wrap before claiming acceptance.

## Pose selector and arrival ownership

`npc-patrol-selector-reference-v6` captured the subject's spawn before collecting 600 identity-checked, event-free samples.
The spawn packet included the General block and raw sub-animation selector 5.
The capture then recorded 31 position packets, 411 distinct sampled positions, and 426 frames containing `wlk0`.
Effective baseline enhancements remained disabled, with the same executable and game identities as the countdown capture.

The native activation diagnostic independently found selector 5, an equipped race-5 look, valid advancing position stamps, and no mount.
A guard based on the actor's special-pose routine rejected that otherwise supported patrol.
Pose selection must therefore remain separate from arrival eligibility.
The arrival plugin must not suppress this observed movement because a pose routine is selected.
This correction does not specify new pose behavior or establish every NPC selector's visual fidelity.

The passive callback also reported one byte-identical retransmission with the same subpacket sequence.
The reference countdown continued through that callback without restarting.
The addon observes decrypted packets before the game's acceptance path; callback count is not accepted-update count.
Excluding that single retransmission yields 596 exact countdowns and maximum position error of 0.000752 yalm.
The original callback records and the exclusion remain in the capture artifacts.
This does not justify ignoring fresh position packets merely because their coordinates or counters repeat.

## Arrival expiry and locomotion publication

`npc-patrol-wrap-reference-v7` replayed incoming position updates only inside an owned reference client.
The probe temporarily blocked real packets for the subject; it changed no server entity.
Inputs, acknowledgement samples, bounded motion-track reads, and cleanup records remain with the capture.

The controlled transition from counter 8152 to 13 produced a 21-tick arrival budget.
Twelve sampled countdowns matched exactly, with maximum point error below 0.000500 yalm.
The walk layer remained present through two stationary samples at countdowns -1 and zero.
No idle layer appeared before the next position update resumed movement.
After that update's later arrival, an idle layer appeared alongside the outgoing walk layer.

The corrected native timing trial selected idle for 0.074227 seconds at a natural transition between the same counter values.
Other complete idle intervals exceeded three seconds; no other short idle appeared in that trial.
Matching arrival positions and countdowns therefore does not establish motion-layer parity.
The phase and inputs of locomotion selection need separate observation before changing motion publication.
These observations do not justify an arbitrary idle delay or velocity threshold.

## Filtered render position and walking cadence

`npc-patrol-locomotion-reference-v8` captured 145 frames of position, position history, motion speed, and live animation tracks.
Its second case failed injection acknowledgement and is excluded.
`npc-patrol-locomotion-reference-v9` captured 148 frames in a fresh session.
Both clients exited normally and restored the original character pose.

The longer capture's filtered actor point and skeleton base agreed exactly in every sample.
The public arrival point remained distinct from that filtered point during movement and settling.
At the observed 30 FPS, every frame reported two logical game ticks.
The following model reproduces both captures:

```text
render_point = lerp(previous_render_point, previous_arrival_point,
                    1 - (7/8)^game_ticks)
render_step = length(render_point - previous_render_point)
normalized_speed = render_step / (animation_base_speed * game_ticks / 60)
motion_speed = 0                                      if render_step <= 0.01
motion_speed = 0.75 * previous_motion_speed
             + 0.25 * normalized_speed               otherwise
```

The measured animation base speed was 5; the movement speed field was 1.3.
The previous arrival point belongs to the preceding game frame, not the current host render sample.
The model's maximum point error was below 0.000016 yalm across both captures.
Maximum motion-speed error was below 0.000011, including rounded capture values.
The samples bracket the small-step cutoff; they do not exhaustively test its floating-point boundary.

The walk layer continued after public arrival while filtered motion remained above the small-step cutoff.
When the motion speed became zero, the incoming idle layer appeared in the same sampled frame.
This explains why arrival expiry alone cannot specify locomotion state.

In the controlled low-speed walking segments, each walk key-playhead step equaled three times the measured motion speed.
All 32 checked steps differed by less than 0.000010 keys.
Outgoing walk layers during run transitions are excluded; their retained playback rates require separate observation.
Reference key playheads and native nominal animation frames require the DAT key-rate conversion before comparison.
Constant wire-base playback alone does not express the observed varying walk cadence.

The injection adapter queues incoming test packets until another network buffer arrives.
The requested injection frame therefore does not establish the accepted update frame.
The longer capture did not acknowledge counter 66; it establishes settling, but not that requested resume.
Validation uses observed counters and points, preserving these delivery limitations.
Reproducible checks and input hashes are under `artifacts/remote-npc-locomotion-20261104`.

Alternate game pacing, vertical motion, initialization, run playback, and other actor families remain unverified.
Filtered actor placement must also be checked against locators, nameplates, camera anchors, and cutscene ownership before integration.

## Locomotion layer lifetimes and entry phase

The same captures establish distinct animation instances, including simultaneous old and new `wlk0` layers.
All 293 sampled layer lists and weights match the following lifecycle:

- A gait change appends an incoming instance with an initial observed weight of 0.125.
- Each gameplay frame adds 0.125 to incoming weights, saturating at one.
- A fully weighted newer instance retires every older instance.
- Interrupted blends continue advancing; their outgoing instances retain their handoff playback rates.

The validation checks 369 current and outgoing key steps, with maximum error below 0.000081 keys.
It preserves duplicate clip names as distinct instances rather than collapsing them into a map.
These observations contradict freezing an interrupted locomotion blend or freezing its outgoing gait during an idle transition.

All 13 observed incoming phases match this rule:

```text
clip_span = (number_of_keys - 1) / key_rate
entry_frame = wrap((outgoing_key + blend_frames * incoming_key_rate
                    * incoming_nominal_rate) * incoming_span / outgoing_span,
                   incoming_span)
first_observed_key = (entry_frame + incoming_nominal_rate) * incoming_key_rate
```

Here, `blend_frames` is eight at the observed 30 FPS.
Maximum incoming-key error is below 0.000022 keys.
The incoming speed participates in phase alignment; changing only subsequent playback does not reproduce these entries.
The existing helper's `number_of_keys` span and rate-independent offset therefore need a separate, explicitly selected locomotion contract.
Other callers retain their existing behavior pending corresponding observations.

`artifacts/remote-npc-locomotion-20261104/validate-layer-lifetimes.py` reproduces these checks and records capture hashes.
Layer-list, weight, and playhead agreement do not establish the rendered blend composition or final pose.
Paired rendered checks, locator alignment, lifecycle handoff, initialization, and alternate pacing remain required before baseline activation.

## Implementation boundary

The existing arrival policy lives in `combat_stance::EntityPrediction` and `predict_entities_system`.
`EntityMotion` publishes its moving state to the actor animation coordinator.
`ViewerCorePlugin` currently registers these systems centrally.
The NPC motion-family loader is separate from this arrival policy.

These owner descriptions record the original survey state.
The native port now integrates the preserved correction through selectable NPC motion plugins.
See `docs/npc-motion-port-verification.json` for source identities, tests, scope, and remaining acceptance.

Activation covers ordinary unmounted equipped race-5 NPCs with qualified position stamps.
Other races and unsupported arrival branches retain legacy prediction.
The first stamped update also retains legacy placement until counter history exists.
Prepared motion, authored turns, and cutscenes retain their exclusive owners.

Native replays establish arrival, sampling, and ownership contracts within this scope.
Cold/warm model initialization, matched transition poses, and broader actor-family fidelity remain unverified.

Both clients exited normally, and their original test positions were restored.
The native trial used a process-local inert controller mapping after unexpected input invalidated an earlier trial.
These captures do not establish controller mapping or hotplug correctness.
