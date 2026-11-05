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

## Native comparison and next verification

Native currently uses a fixed 0.6-second center interval and alternates directions.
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
