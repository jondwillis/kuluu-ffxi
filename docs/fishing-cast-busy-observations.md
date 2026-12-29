# Fishing cast entry, busy flag and cast timeout

Bead `kuluu-next-dwfc.2` audit slice for contracts `fishing.machine-start` and
`fishing.cast-watchdog`. Follow-up correction: `kuluu-next-dwfc.2.21`.
This slice changed no production behavior and ran no client.

## Evidence and identity

Static read of the pinned November reference. Raw disassembly and the
structured contract stay in `artifacts/implement-5f9d-w54/`.

| Input | Identity |
| --- | --- |
| Reference commit | `4cb22de1a9997df324e0b25e77bd2eda1dac0ef2` |
| Reference root | `build/reference-november` (worktree clean) |
| Game | `30261102_0` |
| Unpacked DLL | `generated/FFXiMain.unpacked.dll`, SHA-256 `9ffe724cc88e61a1a4222c3e31b8c2e89bb3ecd0a0e9a88f4828ec0175143869` |
| Patch metadata | `generated/patches.json`, SHA-256 `5447664e50ed302aada98d22c5461cc3074384be95a63eb6d368cd54ecd1d835` |

No recorded patch byte range overlaps a researched routine. A raw `.text`
scan finds seven references to the busy flag address, all in the routines
below. Guest addresses are locators only; Kuluu must implement the rules.

The contract file is
`artifacts/implement-5f9d-w54/fishing-cast-busy-contract.json`. It records
routine hashes, decoded status tables, findings and limits.

## Observable contract

1. `/fish` checks its state and water predicates, then checks the fishing busy
   flag. A set busy flag ends the command with no message and no packet.
2. Otherwise the command sends the fish action (category `0x0E`). The action
   sender also returns without sending when the actor status is one of
   `6`, `38`-`43`, `50`-`53` or `56`-`62` (already fishing or a special
   status). That case is also silent.
3. After a successful action send, the command sets the busy flag to 1.
4. No timer, countdown or elapsed-time test reads or clears the busy flag.
   The reference has no cast-confirmation timeout.
5. The busy flag clears to 0 in only three places:
   - s2c `0x052` EVENTUCOFF type 4 (fishing release or rejection);
   - the per-frame fishing machine on an active actor status: combined statuses
     `1`-`62` except `6` and `51`-`53`, which includes the new fishing statuses
     `56`-`62` and the old status `50`;
   - zone-in initialisation.
6. With actor status 0 and no `0x052` type 4, the busy flag stays set for an
   unlimited time. The client does not abandon the cast and sends no second
   action on its own.
7. Scene teardown and actor reset do not write the busy flag. No teardown path
   sends a packet.

## Native difference

Kuluu `FishingMachine` (`kuluu-session/src/fishing.rs`) starts `State::Casting`
with `CAST_CONFIRM_TIMEOUT_SECS = 6.0`. At 6.0 s it returns to `Idle` without
output. The reactor then publishes phase `None`, which clears snapshot
`self_fishing`. The eligibility gate becomes `Ready` again, so a second
`/fish` sends another fish action.

While the cast is pending, the snapshot carries `self_fishing` phase 0. The
gate is `Busy`, and the slash command path prints the Busy refusal line for a
repeat `/fish`. The reference is silent in that state.

The existing unit tests `cast_watchdog_recovers_if_confirmation_missed`,
`start_emits_cast_and_is_idempotent` and `rejected_cast_aborts_to_idle` pin
this native policy.

## Bounded correction

Keep `FishingMachine` pure and keep `FishingInputPlugin` as the only input and
command owner. Model the reference busy state as an explicit cast-pending flag.
Set it when the cast starts. Clear it only on an explicit server or lifecycle
event: `FishingEnded` (`0x052` type 4), entry into an active fishing status, or
zone/disconnect teardown. A repeat `/fish` while cast-pending must be silent.

Remove the 6 s timeout from the baseline. If a timeout is wanted as an
enhancement, select it in an enhanced `PluginGroup`, never in baseline.
Acceptance and the paired trial recipe are in `kuluu-next-dwfc.2.21`.

## Limits

- Static read only; no live paired observation yet.
- LSB sends `0x052` type 4 on normal rejection, so the missing-confirmation
  case needs a synthetic provider or packet log that withholds both `0x037`
  status 56 and `0x052`.
- The actor flag gate at `+0x1d0` bit 9 and the reachability of statuses
  `51`-`53` were read but not exercised live.
- Other `Busy` branches (dead, dialog, engaged) remain outside this slice.
