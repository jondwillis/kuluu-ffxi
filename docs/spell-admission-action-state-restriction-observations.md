# Spell admission: action state and command restriction

This page records the observable contract for two inputs of ordinary spell admission.
It extends [the ordinary admission predicates](ordinary-spell-admission-observations.json) (predicates 2 to 6).
The October [actor context audit](spell-admission-actor-context-observations.json) and [lifecycle addendum](spell-admission-actor-lifecycle-addendum.json) remain the earlier static record.
Bead: `kuluu-next-zdd.29.35`.

## Evidence identity

- Reference pin `4cb22de1a9997df324e0b25e77bd2eda1dac0ef2`, game `30261102_0`.
- `FFXiMain.dll` SHA-256 `d809ebe333019395ad43ab7ec1d94d9f58fe1f62c2ae730334f730fa8e7d48fb`; unpacked image `9ffe724cc88e61a1a4222c3e31b8c2e89bb3ecd0a0e9a88f4828ec0175143869`.
- Launcher baseline profile, 1280x720, 30 FPS pacing, no-device audio, no addons, empty overrides (`live_verified: false`).
- Host: MacBook Pro (Apple M1 Max), Metal. Server: `xi-trial` LSB image `sha256:3177d4f6aeffc68968a8c2405a8ccfc57068940444840f16a1d91aeb8c5d31db`.
- Fixture: WHM99 character with all spells, GM level 5, Southern San d'Oria. Trial date 2026-11-30.
- A read-only per-frame observer sampled the original fields with a repeated same-self identity guard.
  It also recorded incoming 0x00A, 0x00B and 0x037 packets and outgoing 0x01A packets.
- Static research used the November generated C for this exact image. Guest addresses stay in the Bead and in ignored artifacts.

## Action state (predicates 2 to 5)

The admission operand is the self actor's current action state. It is a client field, not the received byte itself.

- Producer: the self CHAR_STATUS 0x037 handler copies packet byte `0x30` into a pending action state.
  It accepts the packet only when the u32 at packet offset `0x24` equals the self character ID.
  An actor-local guard bit can skip this write.
- Promotion: the actor update copies pending into current when a second actor-local bit is clear.
  Other paths can install a local alternate value or restore the previous value.
- Observed: in six transitions (sit 0→47→0 in the city and in the Mog House, heal 0→33→0),
  pending and current both took the received byte value in the first frame sample after the packet.
  Both actor-local guard bits stayed clear in every sample.
- Casting Cure did not change the action state. Silence and Amnesia did not change it.

Observed refusals, all client-local (no outgoing 0x01A action packet):

| State | Received byte `0x30` | Refusal line | Result |
| --- | --- | --- | --- |
| Sitting (`/sit`) | 47 | You cannot perform that action while sitting. | 11 |
| Healing (`/heal`) | 33 | You cannot use that command while healing. | 10 |

The refusal came from both `/ma "Cure" <me>` and Enter on a Magic list row.
On refusal the list stayed open, focus stayed on the activated row, and no target picker opened.

## Command restriction (predicate 6)

The admission operand is bit `0x100` of a session controller flags word. Status effects do not write it.

- Set: the LOGIN 0x00A handler reads the u32 at packet offset `0x80` (the server's login state).
  Values 1, 4 and 5 set bit `0x100`. Values 2 and 3 do not set it.
  The handler also sets bit `0x1` for values 1 and 2.
- Clear: the controller is zero-filled when a map session starts. This was observed at one login and one zone change.
  No other writer touches bit `0x100`. The paired set and clear helpers are never called with it.
- Teardown: on 0x00B zone-out or logout the controller becomes absent. The original getter then returns 0.

Observed lifecycle (same character, same process):

| Step | Login state at `0x80` | Bit `0x100` | `/ma "Cure" <me>` |
| --- | --- | --- | --- |
| City login | 2 (packet not captured; flags show the value-2 path) | clear | casts |
| Logout | — | controller absent | — |
| Mog House login | 1 | set in the frame after LOGIN | You cannot use that command here. (result 7) |
| Zone change to the city | 2 | zeroed at session start, not set by LOGIN | casts |

In the Mog House, Enter on Cure in Magic > White Magic gave the same refusal. No 0x01A packet was sent.
Sitting in the Mog House gave the sitting refusal, which confirms predicate 5 runs before predicate 6.

## Row presentation

Neither input changed the Magic list. Learned rows kept the same colour when sitting and in the Mog House.
Do not derive admission from row colour, and do not grey rows for these states.

## Effects are separate

- Silence: the client sent the cast request. The server refused it with "Lobbyrone is unable to cast spells."
- Amnesia: the cast proceeded.
- Neither effect changed the action state or the restriction bit.

## Proposed Kuluu bridge

- Action state: the latest self 0x037 byte `0x30`, accepted only when packet offset `0x24` is the self ID.
  It is unknown until the first such receipt or LOGIN seed in the current zone session.
- Command restriction: `login_state ∈ {1, 4, 5}` from the current session's LOGIN packet.
  It is unknown before that LOGIN and resets at each zone change.
  Kuluu already decodes this field (`ServerLoginMyroom::login_state`).
- Check predicates in the published order. Unknown inputs never become idle or unrestricted.

## Unobserved branches

- Action states 5, 85 (mounted), 6 (fishing), 7 and 63 to 83. Their refusals follow the same copy path but were not run.
- The actor-local guard bits set, local alternates and reversions.
- Login states 3, 4 and 5. This server sends only 1 (Mog House, also Feretory) or 2.
  The Feretory alias was not run.
- Other consumers of bit `0x100` outside spell admission were not traced in behaviour.
