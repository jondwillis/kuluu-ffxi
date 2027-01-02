# States that stop an emote packet

Read from game 30261102_0 (`build/reference-november/generated`, image base 0x10000000).

Scenario: `Emote packet while the performer or named alter ego is engaged: no emote motion`

## Question

Which states of the performer, or of a named alter ego, stop the motion of s2c 0x05A? Does the chat line still print?

## Rule

The client tests the performer once. When the test fails, neither the performer nor any named alter ego moves.

| Performer | Motion |
| --- | --- |
| Status 0, or event status 4 | the standing emote |
| Status 47, seated on the ground | a seated emote, see below |
| Status 63 to 83, seated on a chair | a chair emote, see below |
| Any other status: engaged 1, defeated 2 and 3, chocobo 5, fishing, resting 7 and 33, crafting 44, ranged 48, mount 85 | none |
| In a change of pose: drawing or sheathing, or while an emote file loads | none |
| In a change of pose: sitting down or standing up | held, and played after the change (observed) |
| Entity `+0x128` mask 0x4 set, whatever the status is (see below) | none |
| In a costume, or with a model look (actor kinds 2 to 5 and 8, see below) | none |
| In the actor list of a running event, or not drawn | none |
| Blacklisted | none, and no line |

- The actor kind comes from the low three bits of the look size. Size 1 gives kind 0 or 1, and sizes 5 and 6 give
  kinds 6 and 7: these pass, the automatons among them. Size 0 gives kind 2, sizes 2 to 4 give kinds 3 to 5, and
  size 7 gives kind 8. Kuluu decodes sizes 1 and 7 to one equipped look, so a size 7 actor passes there.
- The mask 0x4 is no crafting flag. The client sets it at pose stage 9 to 10, while an actor loads an emote file, and
  clears it when the load ends. The stage 9 write found is an event VM opcode handler (0x100b7598).
- Casting is not a test. A spell changes no status, so it does not stop the emote.
- An emote that still plays does not stop the next one of a player.
- A text-only emote has no motion. The name of a target and the distance do not matter.
- A refused `/aim` moves nobody. A seated performer whose emote has no seated motion stays still, but its alter egos move.

A named alter ego has its own, shorter test: [blocking cases](trust-emote-race-files.md#blocking-cases-of-a-named-alter-ego).
It does not test engaged. An engaged alter ego plays the emote of an idle performer.

The chat line comes after the motion and does not depend on it. Only the chat filter, the blacklist and the motion-only mode stop it.

## Seated emotes

A seated actor has a motion for eight emote ids. Every other emote moves nothing and prints its line.

| Emote id | 4 | 5 | 6 | 7 | 8 | 9 | 13 | 37 |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| Routine | `em00` | `em01` | `em02` | `em03` | `em04` | `em05` | `em06` | `em07` |

- The file is emote file 8 on the ground and emote file 29 on a chair, after the race base.
- The DAT files agree: file 8 holds the clips `xe0?` to `xe6?`, and file 29 holds `ce0?` to `ce6?`. The waist files hold slot 2 of each.

## The pet of the performer

A standing emote also starts on the pet of a performer without the alter ego flag, when the emote is not a job emote or `/aim`
and no event runs. The pet is the actor at the pet index of the performer, 0x700 to 0x8FF.

The pet takes the emote file offset of the performer and loads it by the rule of its own kind (0x100d1c80).
A pet is no alter ego, so only a [shared NPC file](trust-emote-race-files.md#rule) gives it a motion: NPC model 24 or an automaton.
Any other pet gets no emote file.

## Observation

- Engaged performer with two engaged alter egos: none moves (`artifacts/implement-ae58-w44/r-busy-eng.json`).
- Idle performer with two idle alter egos: all three move (`artifacts/implement-ae58-w44/r-busy-cast.json`).
- Paired run of 2027-01-02 (`docs/emote-blocking-states-paired-implement-ae58-w63-20270102.json`): engaged, resting, mounted,
  seated, chair, automaton, Carbuncle, blacklist, event menu and sheathe agree with the read. Engaged alter egos of an
  idle performer play. A sit-down or stand-up holds the motion and does not drop it; the read of that path is wrong or
  incomplete.
- Fishing, crafting (statuses set by GM command), defeated and costume agree with the read
  (`docs/emote-blocking-states-untried-paired-implement-ae58-w63-20270102.json`). Model looks come from the read only.
- A packet that arrives with the status change is answered in the posture before the change: a sit-down plays the
  standing motion and then sits, and a stand-up plays nothing for an emote with no seated motion
  (`docs/emote-held-and-turn-waist-paired-implement-ae58-w66-20270102.json`).

## Where read

- Handler 0x100a06e0: performer test 0x100a085c to 0x100a0907, alter ego loop from 0x100a0992, line from 0x100a0a9b.
- Actor kind by look size: switch at 0x1009c916, jump table 0x1009ce88.
- Status helpers: chairs 0x10095790, defeated 0x10095820. Blacklist 0x100a1a00.
- Table choice: 0x100a0b90. Tables: standing 0x1035c880, ground 0x1035c7b8, chair 0x1035c6f0.
- Pose stage at entity `+0x1bc`, status at `+0x170`, kind at `+0xee`. Stage machine 0x1008b460.

## Unknowns

- Whether the event list bit of `+0x120` covers the own character in each event. It did in one menu event.
- How the client holds an emote over a sit-down or stand-up. Kuluu holds it until its sit or stand clip ends. The
  reference starts the seated motion about 0.5 s later than that.
- Whether the routine `emot`, which the client also starts on the pet model, shows anything on a pet without an emote file.
- Kuluu does not apply the `+0x128` mask 0x4 test. For the event list it uses the participants of the event file and the deferred-task flag.
