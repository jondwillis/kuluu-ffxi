# Fishing warning and timeout boundaries

Bead `kuluu-next-07tq` corrects bounded warning and expiry policies identified by the existing `kuluu-next-dwfc.2` audit.
This document records research before implementation.
No production behavior changed during this research slice.

## Canonical evidence

The identified original binary matches the [recovery specification's identities](fishing-recovery-arithmetic.md#evidence-and-identity).
Four routine byte ranges were revalidated against the earlier independently unpacked image.
Complete patch-byte ranges do not overlap those routines, and the pinned reference source is clean.
Raw addresses and disassembly remain in ignored research artifacts.
The research contract is `artifacts/fishing-warning-research-20261105/contract.json`.

The original initializer reads the same well-formed field order as the native twenty-byte packet-body decoder.
It initializes maximum/current stamina, signed regeneration, normalized arrow delay/frequency, scoring parameters, time budget, and two sense bits.
It retains intuition separately for confirmation.
This does not establish malformed-packet handling, full field formulas, or presentation effects.

The incoming time field initializes a countdown as `time * 60`.
There is no one-second minimum in that initializer.
The active update processes stamina, then confirmation and cancellation, before countdown advancement.
Confirmation takes priority over cancellation and expiry.
The countdown uses the existing float frame-time accessor; its complete smoothing and cadence remain outside this slice.

After countdown advancement:

- A nonpositive countdown submits mode 3 with `(300, 0)` directly.
- A positive countdown below 420 ticks can submit one mode 5 warning.
- The warning parameter is integer division by 60, rather than rounded seconds.
- A successful sender return records the warning as sent.

The division was independently checked for every eligible integer countdown from 1 through 419.
Original sender allocation failure leaves the flag clear; this does not establish a general network-retry policy.

## Retained executable observation

The baseline reference journal contains a mode 5 request with `(6, 0)`.
Its cached timestamp is 23 seconds after the matching incoming thirty-second fish packet.
The recorded absolute timestamps have whole-second precision after JSON serialization.
The cache was read before Enter while the character remained in fishing status 57 with stamina 0/3038.
The following confirmation sent mode 3 with `(0, 5)`.

This observation verifies one warning parameter and a coarse onset interval.
It does not locate the exact warning frame or establish packet delivery and retransmission counts.
The original source, executable, game, settings, and observer identities remain in the [reference recovery report](fishing-recovery-live-observations.json).
Its omitted fresh keyboard-layout readback remains a separate limit; no new layout parity is claimed.

## Native before-state

A pre-correction diagnostic exercised the public `FishingMachine` on synthetic parameters.
No parameters were injected into a live client or server.
The diagnostic source and output remain under `artifacts/fishing-warning-research-20261105/`.
The temporary integration-test file was removed afterward.

| Scenario | Pre-correction native output | Established expected policy |
| --- | --- | --- |
| Thirty-second budget, 100 ms updates | First warning after 20 seconds: `(10, 0)`. | Warn below seven remaining seconds, with truncated whole seconds. |
| One update advances beyond expiry | Warning `(0, 0)`, then terminal `(300, 0)`. | Submit terminal `(300, 0)` without a same-update warning. |
| Initial budget zero | Warning `(1, 0)`; expiry is postponed. | Expire on the first active update unless confirmation or cancellation already takes priority. |

The current decoder's stale recovery, neutral-expiry, and confirmation comments were corrected without changing executable code.
Historical attribution remains intact.

## Bounded correction specification

Preserve the existing elapsed-time provider and session-owned machine.
Remove the artificial one-second minimum for an incoming zero budget.
Emit a warning only with positive remaining budget below seven seconds.
Use truncated whole remaining seconds, producing parameters zero through six.
Do not emit a warning on direct expiry or ahead of an already accepted confirmation.
Preserve cancellation, manual zero waiting, explicit Agent selection, input ownership, and abort cleanup.

| Remaining countdown ticks | Warning parameter |
| ---: | ---: |
| 600 | None |
| 420 | None |
| 419 | 6 |
| 360 | 6 |
| 359 | 5 |
| 61 | 1 |
| 60 | 1 |
| 59 | 0 |
| 1 | 0 |
| 0 or less | None; terminal expiry takes priority. |

These are arithmetic contract vectors, rather than injected runtime observations.
Exact original countdown phase and smoothing remain separate from the bounded warning eligibility and encoding correction.

## Acceptance

Test threshold boundaries, truncation, single-warning behavior, direct expiry, zero budget, accepted-input priority, and abort/fresh-fight reset.
Run relevant session/native checks, strict Clippy, and the native build through `scripts/cargo.py`.
Use a genuine thirty-second native bite without terminal input to observe warning, expiry, server idle, and HUD cleanup.
Require one mode 5 request with `(6, 0)`, followed by mode 3 with `(300, 0)`.
Verify post-fishing root input using physical Minus and Escape; inspect the actual frames.

The first warning's live onset must be within 1.2 seconds of 23 seconds after the incoming fish event.
This allows the retained reference's timestamp precision and native publication/observation latency.
Do not silently widen that tolerance.
Record source, executable, game, effective settings, genuine parameters, events, and successful local submissions.
Restore all owned fixtures and resources.

Full countdown smoothing, zero-time live parameters, sender failures, transport reliability, all layouts, and all boundary interleavings remain unverified.
Keep those gaps in the existing audit rather than claiming complete timeout fidelity.

## Correction verification

The [verification report](fishing-warning-verification.json) records the bounded correction and exact source hashes.
A genuine thirty-second native bite emitted warning `(6, 0)` after 22.962 seconds, then timeout `(300, 0)` after 29.989 seconds.
The warning passed the predeclared 1.2-second tolerance around 23 seconds.
Reviewed frames show warning chat, timeout cleanup, and subsequent physical Minus/Escape menu control.
Session and native checks passed; the client exited normally and owned fixtures were restored.

The retained reference sample had depleted stamina; the native sample had full stamina.
This comparison covers warning timing and parameters, rather than the complete fight trajectory.
Successful local submission logs do not establish delivery or retransmission behavior.
The broader audit, presentation, frame smoothing, and unobserved lifecycle contracts remain open.
