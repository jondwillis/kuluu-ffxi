# Event opcode 0xB2: integer delivery clock and mode-one readiness provider (November build)

Bead: `kuluu-next-f6s0.18.11.8.2.3.1`. Implementation parent: `kuluu-next-f6s0.18.11.8.2.3`.
Author: `implement-3471-w51`, 2026-12-20, host Mac mini. Static research plus a headless instruction probe.
This file holds prose rules with original-address citations. It holds no translated recomp code.

## Identity

- Reference pin: `reference/xi-on-anything` `4cb22de1a9997df324e0b25e77bd2eda1dac0ef2`, build `2026-11-02`, game `30261102_0`.
- `generated/FFXiMain.retail.dll` SHA256 `d809ebe333019395ad43ab7ec1d94d9f58fe1f62c2ae730334f730fa8e7d48fb`.
- `generated/FFXiMain.unpacked.dll` SHA256 `9ffe724cc88e61a1a4222c3e31b8c2e89bb3ecd0a0e9a88f4828ec0175143869`.
- Earlier evidence used the October image (`feca21f0`, original `0428848…`, game `30261006_0`). That image is not the current pin.
  The current submodule history does not contain `feca21f0`. This study revalidates the October contracts against the November instructions.
- Reused contracts: `docs/event-delivery-provider-observations.json`, `docs/event-delay-consumer-observations.json`,
  `docs/original-capped-clock-observations.json`, `docs/skeletal-port-clock-observations.json`.
  Every rule in those files that this study checked holds in November with the addresses below.

## Handler and dispatch

- The event opcode dispatcher `0x100bc280` indexes the jump table `0x100bc960` by opcode. Entry 0xB2 calls `0x100b0910`.
- The mode byte is at PC+1. Mode 0 is 4 bytes long, mode 1 is 2 bytes long.
- VM fields used: code base `+0x20`, PC word `+0x256`, selected-record index word `+0x258`, yield byte `+0x25a`.
- The record timer is a binary32 at `+0x3c + 32 × selected index`. WAIT/SLEEP use the same storage (earlier qualified).

### Mode 0 (timed)

1. If the record timer is below zero, load the operand (value reference at operand offset 1, resolved by `0x100af4b0`) as a float.
2. Call the integer getter `0x10014d60` on every execution and subtract its value from the timer.
3. If the result is below zero, advance PC by 4. Exactly zero holds.
4. Always set the yield byte to 1, on hold and on release.

A held record keeps its timer, so preemption and later resumption do not reload the operand.
A released record leaves a negative timer, so the next timed opcode on that record reloads.

### Mode 1 (service poll)

1. Read the service singleton global `0x10579350` on every execution.
2. If it is null, keep PC and set the yield byte to 1. The predicate is not called.
3. Otherwise call the predicate `0x10130500` on the singleton with argument 0.
4. Result 1: advance PC by 2 and set the yield byte to 1. Any other result: keep PC and set the yield byte to 1.

### Other modes

Modes other than 0 and 1 return at once. PC and the yield byte stay unchanged.

## Integer clock getter and its publication

- Getter `0x10014d60` returns the 32-bit integer at `+0x38` of the object in global `0x10457aac`.
  Build metadata names that global `disp_scene`. It is the scene root that owns the frame clock.
- The getter has no null check. A missing scene root is an unbacked read, not a zero value.
- The port does not wrap or hook the getter. `meta/builds.json` for `2026-11-02` wraps `frame_dt 0x10014cf0`, `frame_dt2 0x10014d20`,
  `frame_count 0x10014d50`, and hooks `frame_pace 0x10012c98`. None of these is `0x10014d60`.
- Neighbouring fields are different clocks: `+0x28` is the averaged, floored and capped simulation delta (the WAIT clock, getters return at least 1.0).
  `+0x34` is the frame counter (skips zero on wrap).
- The only runtime writer of `+0x38` is `0x10012be9` in the scene frame function `0x10011a00`.
  The scene constructor `0x10010700` sets `+0x38` and the carry `+0x3c` to zero and the divisor `+0x30` to 2.

### Publication rule (`0x10012bc6` to `0x10012bf5`)

1. After the pacing wait loop (`0x10012b12` to `0x10012bc4`), read the timer object's rate (scene `+0x1c`, virtual slot `+0x24`).
2. Compute sixtieths elapsed: 60 divided by that rate (rate is 1000 divided by elapsed whole milliseconds), plus the carry at `+0x3c`.
3. Truncate toward zero (CRT `ftol 0x1031326c`). Store the integer at `+0x38`. Store the fraction left over at `+0x3c`.
4. Reset the timer (virtual slot `+0x20`). The next frame measures from that reset.
5. Only then does the frame compute the four-sample averaged delta for `+0x28` and increment the frame counter.

The budget uses no rate multiplier, no divisor floor, no 20-unit cap and no minimum of one. Zero is a valid value.

### Position in the frame

- The main loop `0x10001b50` calls the scene frame function `0x10011a00` once per iteration (`0x10001b74`).
- The frame function runs the task pass at `0x10011ca2` (task manager global `0x1047e2f0`, runner `0x10074c30`, trampoline `0x10075000`).
- The trampoline calls each task's virtual slot `+0x20`. The event task (vtable `0x1032acfc`, created by `0x100142b0`, priority 0xd)
  has slot `+0x20` = `0x100106c0`. Its direct call chain reaches the opcode dispatcher:
  `0x100106c0` → `0x10096640` → `0x1008e9a0` → `0x100bcd10` → `0x100bccd0` → `0x100bc280`.
- The publication at `0x10012be9` comes later in the same frame function. No return lies between the task pass and the publication.
  The two early returns (`0x10011a82`, `0x10011a99`) skip both.
- Therefore every B2 execution in frame N reads the budget that frame N−1 published. All B2 executions in one frame read the same value.
  That value is the whole sixtieths between the timer resets of frames N−2 and N−1, plus carry.

### Cadence (derived, not measured)

- Baseline capped mode keeps divisor 2. The pacing loop waits in 1 ms sleeps until 60/(rate × multiplier) reaches the divisor.
  With whole-millisecond rates that needs at least 34 ms, so the typical budget is 2.
  The 0.04 surplus per 34 ms frame carries, so about one frame in 25 publishes 3. A longer frame publishes more (an 800 ms stall gives 48).
- The December live record `docs/event-wait-arm-after-scheduler-20261215.json` measured about 34.2 ms per frame. This agrees, but it did not read `+0x38`.
- Port uncapped mode rewrites only `+0x28`/`+0x2c` (hook at `0x10012c98`, after the budget store). The budget stays real-time sixtieths.
  So B2 timed delays follow wall time in every port mode, while WAIT delays follow the simulation delta. With divisor 0 a fast frame can publish 0.

## Mode-one provider

### Service identity

- `0x10579350` holds a 0x1f4-byte service object (constructor `0x1012f760`, vtable `0x103346e8`).
  The in-game subsystem setup `0x10166640` (called from `0x10010d20`) creates it. Teardown `0x10167de0` (from `0x100108b0`) destroys it and clears the global.
- It is a delivery service. Its open method `0x101303f0` opens the menus `menu    money`, `menu    delivery` and `menu    stringdl`, and sets the state word to 1.
- The s2c 0x04B handler `0x100a38b0` (registered for packet 0x4b at `0x10094589`) calls that open method for command 0x0D with result byte 1.
  Command 0x0F calls the close method `0x101305b0`, which moves an active state to 0x15 (closing) with 0x18 queued.
  A second service at `0x1057960c` opens `post1`/`post2` for command 0x0E. The B2 predicate does not read that second service.
- The open method calls the same predicate with argument 1 before it opens anything. So B2 mode 1 waits for "this delivery service could open now".

### Predicate `0x10130500` (argument 0 from B2)

The result is 1 only when every condition holds. Conditions are tested in this order.

1. Menu registry: the menu manager `0x106229f0` (build metadata `modern/mgr`) has no open entry with flag mask 0x20000 at `+0x34` and kind other than 14 at `+0x10`.
   The walk (`0x10160290`, `0x101603d0`, `0x101279b0`) skips list nodes whose byte `+0x14` is set and entries whose byte `+0x70` is set.
2. Context: the object in global `0x10579924` has byte `+0x59` equal to 0 and pointer `+0xc4` equal to 0.
3. Service state: the service's state word `+0x1b4` is 0 (`0x101305a0`).
4. Local player: global `0x104e0f48` (build metadata `cexi_player`) is not null.
5. Local actor: the actor table `0x10481ca0` entry at the index word `0x1048712a` is not null.
6. Local actor code: that actor's `+0x170` is neither 7 nor 33.

With argument 0 the predicate has no side effects. With a nonzero argument it also queues a system message through `0x10579310`
(message 0x51 for the actor-code rejection, 3 for registry or context rejection). B2 never passes a nonzero argument.

### Limits that stay open

- The context global has no null check. Missing context storage is an unbacked read, not a proven rejection.
- If every remaining list node has the skip byte set, the walk does not advance and loops. No producer that creates that state is known; no live hang is claimed.
- Earlier work qualified one context producer (attack-target request with a pending completion callback) and the mode byte producer.
  Other producers of the context fields, the registry flag 0x20000 and kind 14 class names, and the meaning of actor codes 7 and 33 stay unmapped.
  Actor `+0x170` is the same field that the event participant walk reads for sit (0x2f) and chair (0x3f to 0x53) codes.
  Do not map 7 or 33 to a wire status or UI state without a direct observation.

## Headless probe of the November instructions

A scratch interpreter executed the original instruction listing that the pinned recomp prints as comments. It did not use the translated C.
Files: `build/implement-3471-w51/mini86.py`, `probe_b2.py`, `mutate_b2.py`; report `probe_b2_report.json`.
The operand resolver `0x100af4b0` was a controlled stub (its decoding is covered by the earlier 210 vectors). The getter and all predicate helpers ran as original instructions.

32 of 32 cases pass:

- Mode 1: service absent (hold, yield, no predicate call); all clear (advance 2, yield); state word 1 and 0x15 (hold);
  blocking registry entry, including one among other flags (hold); kind 14 entry, excluded entry, skipped node, other flag (ready);
  skipped node before a blocking entry (hold); context byte, context pointer (hold); player absent, actor absent, codes 7 and 33 (hold); codes 6 and 34 (ready);
  missing context storage (unbacked read).
- Modes 2, 127, 255: PC and clear yield byte unchanged, no getter or predicate call.
- Mode 0 with the original getter: operand 4 with budgets 2,2,2 gives timers 2, 0, −2 and releases on the third run, operand loaded once;
  budget 0 holds the timer; operand 0 holds at budget 0 and releases at budget 1; budget 48 releases operand 40; negative operand releases at budget 0;
  a retained positive or zero timer is not reloaded; missing scene root is an unbacked read.

Mutation controls, each killed by at least one case: actor code compare 33→34, getter field `+0x38`→`+0x34`,
release branch condition inverted, kind exemption 14→15.

## Typed inputs for Kuluu's selected-record event controller

Owner: the canonical `ffxi-event` VM/scene scheduler. Integration stays through CutscenePlugin and DialogUiPlugin. Add no second scheduler.

1. `DeliveryClockTicks(u32)`: whole sixtieths published once per update, with fractional carry, from measured wall time.
   - One owner: the frame-clock publisher. It is distinct from the fractional WAIT elapsed time. Never clamp it to at least 1 and never cap it at 20.
   - Publish after the event pass of update N−1. Every B2 execution in update N reads that one value.
   - Zero is a valid value. Missing clock storage is a contract violation, not zero.
2. `DeliveryReadiness` for mode 1, with three outcomes: `ServiceAbsent`, `NotReady`, `Ready`.
   - Compose it from typed facts: service present; service state idle; no open menu in the blocking class (excluding the exempt kind and excluded entries);
     no pending selection context (blocking byte or pending completion callback); local player present; local actor present with a code other than 7 and 33.
   - One owner: the delivery-box session owns the service state. The menu stack, selection context and entity owners supply their facts.
     One provider system composes the facts once per update, before the event pass.
   - The original evaluates at the moment B2 runs. A per-update snapshot is equivalent unless a fact changes earlier in the same task pass. That case is unobserved.
3. Pure transition per B2 execution: inputs (mode, record timer, operand, ticks, readiness); outputs (PC advance 0, 2 or 4; yield set or untouched; new timer).
   - Mode 0: reload if the timer is below zero; subtract ticks; release if below zero; always yield.
   - Mode 1: `Ready` advances 2; `ServiceAbsent` and `NotReady` hold; always yield.
   - Other modes: hold without setting yield. The scheduler's per-run instruction bound applies.
   - B2 mode 1 never opens a delivery box and never sends a packet. Opening comes from s2c 0x04B command 0x0D.

## Differences from Kuluu and reason classes

Source: the parent's native preflight comment at `104a36a` (2026-11-10). This study did not read Kuluu source, so recheck each item before implementation.

| Difference | Reason class |
| --- | --- |
| Mode 0 uses a host-advanced wait, advances PC during the tick, and omits the release yield. | `needs-fix` |
| Mode 0 has no integer delivery clock; the session publishes fixed 100 ms fractional ticks. | `needs-fix` |
| Mode 1 sends a real delivery open request and advances on the server reply. The original only polls the predicate. | `needs-fix` |
| Unknown modes advance. The original holds them without a yield. | `needs-fix` |
| An automatic five-second cancellation applies. The original B2 has no timeout. | `needs-fix` |

## Still open

- Live cadence of `+0x38` on the reference (a control-port read of the scene root `+0x38` per frame would settle it).
- Producer lifetimes of the registry flag and context fields beyond the qualified attack-target slice.
- Semantics of actor codes 7 and 33.
- Paired rendered timing and the full parent implementation stay with `kuluu-next-f6s0.18.11.8.2.3`.
