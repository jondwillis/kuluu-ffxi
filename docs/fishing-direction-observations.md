# Fishing directional policy observations

This research compares identified original-game routines with native policy at `8f77752`.
It does not change client behavior or establish complete fishing fidelity.
The ignored evidence is `artifacts/fishing-direction-research-20261105/contract.json`.
That record identifies the game, reference pin, metadata, thirteen routine hashes, constants, and patch-overlap checks.
Independent unpacking again matched the original text bytes; the identified routines have no overlapping reference patch bytes.

## Observable numerical specification

The following operations describe semantic state and inputs.
Guest addresses and layouts remain inside ignored research artifacts.

| Contract | Identified policy |
| --- | --- |
| Center pacing | Accumulate truncated frame delta multiplied by `20 * max(move_frequency, 1)`. Start a prompt at accumulator 6000 or greater. |
| Direction | Choose a random binary direction when starting each prompt. Repeated directions are possible. |
| Ordinary prompt duration | Use `10 * (random % (2 * max(arrow_delay, 1)) + 2)` countdown units. |
| Golden selection | Draw two residues modulo 51; replace each zero with one. Golden is true when unsigned intuition reaches their sum. |
| Golden duration | Multiply ordinary duration by the stored binary32 approximation of 0.7, then truncate. Floating evaluation precision needs further verification. |
| Active expiry | Subtract frame delta and truncate. A nonpositive result closes the prompt before that update's directional scoring. |
| Matching response | Subtract raw `arrow_damage`, doubled for golden. There is no minimum damage of one. |
| Wrong response | Add raw `arrow_regen`; golden uses one quarter, truncated. Apply a minimum penalty of one. |
| Neutral response | Equal response counters apply no directional score. Existing passive recovery still follows. |
| Response completion | A scored response sets the prompt countdown to zero. The following active update closes it. |
| Center input | After the settle counter exceeds 30, nonzero gated input adds truncated `frame_delta * arrow_regen * 0.5`. |

Directional scoring precedes signed passive recovery and the existing final stamina clamp.
An update entered with zero stamina skips both directional scoring and passive recovery.
The prior [recovery specification](fishing-recovery-arithmetic.md) records that ordering.

The random routine produces values from zero through 32767.
For ordinary duration, the maximum residue is therefore `min(32767, 2 * max(arrow_delay, 1) - 1)`.
The minimum ordinary duration is twenty countdown units.
These numerical units do not establish exact wall-clock response windows without the original frame-delta provider's full contract.

Golden selection is revisited during cycle setup after prompt closure.
It is not fixed for the entire fight by `angler_sense` bit zero.
Intuition zero and one cannot pass the identified threshold; intuition 100 always passes.
Intermediate probabilities require the actual random distribution and shared call sequence.
Counting possible residue pairs alone does not establish that distribution.

## Input and floating-point limits

The local input gate returns the first nonzero sample and suppresses later nonzero samples until a zero sample resets it.
Its surrounding provider combines registered inputs and context gates.
This local observation does not establish all digital, analog, repeat, simultaneous-key, or native HID behavior.
Direction signs also need explicit correspondence with rendered left/right prompts.

The original uses x87 multiplication before integer truncation for golden duration.
The stored coefficient is approximately `0.699999988079071`, rather than exact decimal 0.7.
Floating precision can affect integer boundaries; translated float evaluation is not automatically equivalent.
Exact duration vectors require the effective precision and translated behavior to be checked.
Do not silently replace this uncertainty with a convenient rounding rule.

## Pre-correction native comparison

Native at `8f77752` used a fixed 0.6-second center interval and alternated directions.
Its reaction window is `clamp(1.5 + max(delay, 1) * 0.05, 0.5, 4)` seconds.
It fixes golden status from sense and intuition, enforces minimum hit damage, and lacks the golden wrong-input multiplier.
These policies differ from the identified original routines.
Existing successful 120-millisecond input observations do not validate these formulas.

Before implementation, record matched genuine reference parameters, prompt timing, direction, golden state, input order, and numerical stamina changes.
Establish effective settings, frame pacing, floating boundaries, and predefined comparison tolerances.
Reuse the retained reference controls only within their recorded identities and scenario coverage.
Keep golden art, tint, skeletal animation, shared random seeding, and full lifecycle acceptance separate.

Reuse the pure session-owned `FishingMachine` and existing `FishingInputPlugin` integration for any later correction.
Define a semantic timing and random-input contract before replacing the current policy.
Preserve one command/stamina owner, accepted confirmation priority, explicit Agent selection, and abort cleanup.
No new plugin registration or scheduler owner is required for this numerical slice.

## Genuine reference observations

The [live report](fishing-direction-live-observations.json) records two genuine bites from one muted baseline session.
Fresh Config > Misc.2 pixels confirm Compact2; all 36 effective graphics getters match the retained baseline.
The read-only observer records prompt state and stamina; official input injection supplies bounded keypad presses.
No guest parameter writes or fabricated server outcomes were used.

| Incoming parameters | Observed uncapped matching response | Interpretation |
| --- | ---: | --- |
| Damage 540, regeneration 145 | −506 | Subtract 540, then add 34 recovery. |
| Damage 570, regeneration 130 | −566 | Subtract 570, then add 4 recovery. |
| Wrong parameter 140, regeneration 130, golden | +39 in five responses | Add 35, then add 4 recovery. |

The samples contain 46 resolved responses, including 32 uncapped results.
Both right-prompt bite frames correspond to direction state zero; matching keypad6 and opposing keypad4 produce the recorded outcomes.
Direction state one matches keypad4.
Repeated directions and changing golden status occur within a single genuine fight.
The no-input samples remain capped; these alone cannot distinguish recovery from hidden directional penalties.
Prior released-key, positive-stamina observations retain their separate neutral-recovery evidence scope.

Seven adjacent center-to-active windows have frame delta two at both sampled endpoints and a fight-countdown decrease of six.
We infer three intervening updates: one starts the prompt; two then remove four countdown units.
Adding four to the observed prompt countdown yields 76, 160, 83, 83, 202, 139, and 97.
Each value matches the recorded coefficient multiplied in wider precision before truncation.
Rounding the product to binary32 first produces no candidate ordinary duration for those values.
The evidence sidecar records this method and its assumptions.
This inference does not directly observe the original FPU control word or prove every timing boundary.

The reference returned to status zero without its fishing HUD, then exited normally.
Five fixture snapshots were restored exactly; all accounts were offline and the original fishing startup setting was restored.

The first trial lacked an uncapped matching golden hit; its sampled golden inputs were all opposing responses.
A focused followup matched golden prompts and opposed ordinary prompts to preserve positive stamina.
It recorded two exact reductions of 1440 from raw damage 720, with regeneration 128 contributing zero.
The before/after values were 2079→639 and 1899→459.
These observations establish one doubled-hit parameter class; they do not follow from the wrong-response samples.
These observations preceded the implementation reported below.

## Baseline timing provider and correction acceptance

The identified original clock averages four measured frame lengths in sixtieths, then truncates the average.
It clamps the result between the configured frame divisor and twenty.
The prompt getter delivers at least one unit; its clock differs from the elapsed recovery-tick accessor.
The ignored `frame-provider-contract.json` records original routine and port-source identities.

The port supplies another clock policy for player-selected uncapped pacing.
Its source gates that policy on divisor zero; these probes requested divisor two.
All 1500 sampled frame-delta values were exactly two.
Do not import the port's uncapped median-of-fifteen policy into the original-game baseline.
Exact global clock phase, long stalls, and other pacing divisors remain unverified.

The later correction is tracked by `kuluu-next-590f`.
Keep timing and randomness as semantic inputs to the existing session-owned machine.
Use controlled draws for exact numerical tests; do not claim the unverified shared random seed or sequence.
Preserve the existing plugin ownership, accepted confirmation priority, signed recovery, warning boundaries, and lifecycle reset.

Stamina arithmetic must match exactly after separating passive recovery.
For steady thirty-hertz baseline comparisons, allow at most four countdown units of transition uncertainty.
This tolerance covers observation/publication phase; it does not excuse a different formula or missing input outcome.
Verify genuine native normal hits, doubled golden hits, and quartered golden penalties before closing that correction.
Keep original FPU control-word identity, all layouts, repeated/analog inputs, presentation, and full lifecycle acceptance separately open.

## Correction verification

The [native verification report](fishing-direction-verification.json) records the later implementation and exact source/build identities.
It retains the existing session machine and plugin integration; registration and scheduling did not change.
Session tests passed 676 cases with one existing ignored case; native tests passed 906 cases.
Strict Clippy and the native build passed; a separate production-module wasm compilation probe also passed.

Four genuine native bites supplied 127 uncapped scoring transitions and eighteen complete neutral timing intervals.
All measured intervals passed the predefined four-unit tolerance; the maximum absolute error was about 3.001 units.
With regeneration 128, a golden hit changed stamina from 1737 to 297, subtracting exactly 1440.
Eight uncapped golden wrong responses added exactly 45 from raw penalty 180.
Other incoming parameter classes verified normal hits and penalties with bounded decoded recovery contributions.

The four-bite bound produced regeneration classes 128, 133, and 145; it did not produce 130.
This verifies the recorded parameterized scoring policies, without claiming a new 130-specific replay.
The independent native random stream does not reproduce the original shared seed or sequence.
All-layout input, direct FPU identity, global clock/stall behavior, presentation, and broader lifecycle comparisons remain open.

Reviewed frames show the active fight, cancellation cleanup, and physical Minus/Escape root control.
The owned client exited normally; all five fixtures, keybind state, and the original fishing setting were restored.
