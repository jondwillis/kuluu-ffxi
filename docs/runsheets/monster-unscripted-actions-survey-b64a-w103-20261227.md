# Monster families without a scripted mob skill: mechanism queue

Desk work by `survey-b64a-w103` for `kuluu-next-w7r7`, 2026-12-27.
No client, server or build ran. No row moved.

## Files

- Script and test: [script](../runsheet-scripts/monster_unscripted_actions_survey_b64a_w103.py),
  [test](../runsheet-scripts/test_monster_unscripted_actions_survey_b64a_w103.py).
- Class of each family: [classes TSV](../runsheet-scripts/monster-unscripted-classes-survey-b64a-w103.tsv).
- Trial queue: [queue TSV](../runsheet-scripts/monster-unscripted-queue-survey-b64a-w103.tsv).

Regenerate from the repository root:

```sh
python3 docs/runsheet-scripts/monster_unscripted_actions_survey_b64a_w103.py \
  --server build/lsb-server --game build/game-installs/30261102_0 --out docs/runsheet-scripts
```

## Method

Measured from game 30261102_0 and `build/lsb-server`:

- 266 families come from `signature_queue_survey_b64a_w33.py --unreachable`.
- A model DAT holds routines (kind 0x07), generators (0x05) and motion clips (0x2B).
- A special routine is a model routine that no other routine of the model names, outside the generic set.
  The generic set is lifecycle, damage, casting, melee swing and turn routines (`GENERIC_ROUTINE` in the script).
- A mechanism is a routine opcode, a motion stage form, or a generator trait.
  Generator traits are the linked kind, the blend byte, the attach mode and each section opcode.
- Walks start at a routine and follow sub-routine calls, including calls into `ROM/0/0.DAT`, and generators.
- Exercised mechanisms (221) are those of the 52 compared skill DATs (176) and the generic routines of their models.

Inferred, not measured:

- A mechanism that a scored row runs counts as exercised. Parameter values and combinations are not compared.
- A row scored `different` also counts as exercised.
- LSB gives a mob skill list to only a few of these families. 21 class (c) families borrow the list of a server
  model with byte-identical skeleton chunks. Retail can give them other skills.
- A generator child is found by its name in the parent generator body. A name can match by chance.

## Classes

| Class | Families | Meaning |
| --- | --- | --- |
| a | 130 | No special routine, no mob skill list, and no unnamed clip that a mob-skill DAT can name. |
| b | 47 | Has special actions; every mechanism is already exercised. |
| c | 84 | At least one mechanism that no compared family exercises. |
| d | 5 | Holds clips that only a mob-skill DAT can name, and no source says which DAT. |

- Class c: 27 families have mob skill DATs. 57 rest on model routines alone, and 5 of those have an `sp??` routine.
  The others are mostly state routines such as `ini1` and `cnt0`.
- Without the generic model routines in the exercised set, class c is 123 families.
- Twelve class c families also hold unattributed clips: came, ei, eys, gbst, h_ho, huf, humes Arciela, m_le, mit,
  tar, trol, usa. The queue does not cover those clips.
- Class d: corp (1732), eve (1407), gilg (1423), rouj (90, 95, 1454), sid (63).
- Class a: six families hold other clips that no routine and no mob-skill DAT names. These are not special actions
  in the sense used here; no packet is known that plays them.

## Queue

The queue has 30 actions in 22 families. It covers all 51 new mechanisms (greedy set cover).
Lines 31 and 32 are class b samples. The census accepts an `alias` only with one paired sample from the class.

### Triggers

Both triggers are sent by the local LSB server to every player in range of the mob, so both clients receive
the same packet. Neither needs a mob id: `!exec` binds `target` to the GM's target and `player` to the GM.

- `skill` rows: s2c 0x028, category 11, the queued animation id (`injectActionPacket`).
  Message 185 and the skill id give the combat line. Damage 5 is display only.
- `routine` rows: s2c 0x038 with the routine FourCC (`entityAnimationPacket`). This is LSB's own packet for
  model routines. A 0x028 packet cannot name a model routine from `!exec`: its action parameter is 16 bits there.

### Fixture

1. `synthetic_provider.py local any lock acquire --why inject`.
2. `local N synmob --zone 270 --model <first model>` (one map restart), then `!zone 270` on both.
3. Launch both clients with `--timing`. Stack the characters as in section D3 of
   [the solo combat runsheet](gap-solo-combat-survey-b64a-w33-20261227.md).
4. For each line, from the reference: `!synmob off`, `!synmob hold <model>`, wait 6 s, target the mob, send the trigger.
   `hold` keeps the mob idle and in place.
5. Use a farther or raised camera for a large model. Capture 6 s on both at 10 fps or faster.
6. Tap s2c 0x028 and 0x038 once, to confirm that the packet arrived.

Compare the clip, the effect, its blend and position, sound and the combat line.
Score one row for each line. Label it `synthetic provider (not LSB-produced behaviour)`.
If both clients show nothing for a routine, record it. A state routine can need a mob state that `hold` does not set.
In that case the line does not exercise its mechanisms.
