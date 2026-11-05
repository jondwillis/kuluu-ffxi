# Fishing recovery arithmetic

Bead `kuluu-next-f5dh` corrects a numerical mismatch identified by `kuluu-next-dwfc.2`.
This specification follows executable observations and a separate original-binary research slice.
It precedes production implementation; it does not close the broader fishing audit.

## Evidence and identity

The [released-key trials](fishing-recovery-live-observations.json) identify the reference build, settings, fixtures, observer, and cleanup.
They demonstrate unchanged stamina at regeneration 128 and recovery near 120 stamina per second at regeneration 130.
They do not establish new keyboard-layout parity or every numerical branch.

The research contract is `artifacts/fishing-recovery-research-20261105/contract.json`.
Raw disassembly and guest layouts remain in ignored research artifacts.
The identified inputs are:

| Input | Identity |
| --- | --- |
| Reference commit | `feca21f0ad3393a44d6b87f328949f805cecd60e` |
| Packed original game SHA-256 | `f2245d1c9d06e02c36624942483913f5120c0d40777fc1bb8703c6f4bda823e4` |
| Unpacked original game SHA-256 | `5c6c462ba3d316c0980687fc4264f58afcd344b3cadf2e4bef3949286c5d5dde` |
| Metadata SHA-256 | `e0f92592c8c629a9171f039f4d0bc5d242754093dd4e6bacdc7ae902a3ef1aaa` |

Independent unpacking reproduced 3,306,990 original text bytes.
The timer constants and timer method table also match their packed-image bytes.
The research records hashes for twelve relevant routines and checks complete patch-byte ranges for overlaps.
No recorded patch overlaps those routines, and the reference worktree is clean.
These checks establish identified binary evidence, rather than source-similarity authority or an all-version behavior claim.

## Observable numerical contract

The incoming regeneration field is unsigned sixteen-bit data.
Initialization subtracts 128 into a signed integer.
Values below 128 therefore produce negative recovery; they are not silently replaced by zero.

Timing uses elapsed 60 Hz ticks.
The original timer derives elapsed time from milliseconds, carries fractional elapsed ticks, and publishes whole ticks.
The timer substitutes one millisecond if its measured interval is zero.
Each stamina update consumes at most four elapsed ticks.
Whole ticks beyond that cap are discarded for that update; the fractional remainder remains timing state.
Rendered-frame count is not the clock.

At update entry, zero stamina bypasses directional stamina processing and passive recovery.
Otherwise, directional scoring runs first.
Signed recovery then adds `signed_regeneration * min(elapsed_ticks, 4)`.
Finally, integer stamina is clamped to zero through the incoming maximum.
The routine does not accumulate fractional stamina.

A directional hit can reach zero before recovery within an update.
Positive recovery still applies before the final clamp in that update.
This differs from entering the update with stamina already zero.
Manual confirmation, cancellation, timeout, and authoritative termination retain their separate contracts.

Neutral input does not establish a wrong-direction penalty.
The inspected prompt branch distinguishes equal input counters from the wrong-input branch.
With no directional input, prompt expiry must not add the wrong-input stamina penalty.
The regeneration-128 released-key trace corroborates unchanged stamina across prompt progression.
Complete prompt cadence, analog scoring, direction selection, and golden-arrow behavior remain outside this specification.

## Exact contract vectors

These are arithmetic examples derived from the identified routine, not injected or newly observed game parameters.
Directional delta is applied before passive recovery.

| Maximum | Entry stamina | Incoming regeneration | Elapsed ticks | Directional delta | Final stamina |
| ---: | ---: | ---: | ---: | ---: | ---: |
| 100 | 10 | 130 | 0 | 0 | 10 |
| 100 | 10 | 130 | 2 | 0 | 14 |
| 100 | 10 | 130 | 9 | 0 | 18 |
| 100 | 10 | 128 | 4 | 0 | 10 |
| 100 | 10 | 127 | 4 | 0 | 6 |
| 100 | 2 | 127 | 4 | 0 | 0 |
| 100 | 0 | 130 | 4 | 0 | 0 |
| 100 | 99 | 130 | 2 | 0 | 100 |
| 100 | 10 | 130 | 2 | -10 | 4 |
| 100 | 10 | 130 | 2 | -12 | 2 |
| 100 | 10 | 130 | 2 | -14 | 0 |

Fractional timing belongs to the clock, rather than stamina.
For example, a carry of 0.6 ticks plus 3.25 elapsed ticks publishes three ticks and retains 0.85.
Adding 12.4 ticks next publishes thirteen whole ticks and retains 0.25.
The stamina consumer applies only four of those thirteen ticks.

## Implementation boundary and acceptance

Retain the session-owned pure `FishingMachine` and the existing `FishingInputPlugin` integration.
Keep one stamina writer, integer semantic stamina, and explicit ownership of elapsed-time carry.
Do not place guest addresses, binary layouts, or reference calls in the native implementation.
No plugin migration or schedule change is required for this correction.
Preserve manual terminal confirmation, explicit Agent automation, and physical/logical input exclusivity.
Reset owned timing state through the existing abort, zone, disconnect, and fresh-session lifecycle.

Before editing, record the concrete timing provider and its phase relationship to the session tick.
A fishing-local clock can have a different initial fractional phase from the original global clock.
Do not claim exact original phase from an independently initialized accumulator.

Require exact numerical vectors, fractional-carry checks, capped-stall checks, and score-before-recovery checks.
Verify neutral expiry, manual confirmation payloads, explicit Agent behavior, duplicate suppression, and lifecycle reset.
Run relevant session/native checks through `scripts/cargo.py` and review changed comments.
Any scheduling change also requires full application composition checks.

Collect genuine native released-key fights for regeneration 128 and 130, with incoming parameters and rendered before/after frames.
Compare them against the recorded reference scenarios using elapsed-time windows below maximum and above zero.
Require exactly zero passive recovery at regeneration 128 and exact capping at the incoming maximum.

For regeneration 130, allow at most eight elapsed ticks of recovery difference across sampled endpoints.
That is sixteen stamina units for this parameter value.
This conservative bound allows one capped update of sampling-phase uncertainty at each endpoint.
Report the measured elapsed interval, gain, and discrepancy; do not silently widen the bound.
Exact pure timing vectors remain stricter than this live sampling tolerance.

Negative-parameter live coverage, millisecond wrap, long-stall platform behavior, and complete prompt scoring remain unverified.
Preserve those gaps explicitly rather than claiming whole-fishing fidelity from the recovery correction.
