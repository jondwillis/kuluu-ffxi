# Inputs for open gap trials (survey-b64a, 2026-12-28)

No client ran for this sheet. GM commands and Lua calls were checked in `build/lsb-server` (LSB 73e01519).
DAT facts are from game 30261102_0. Send GM lines 2 s apart. Select a GM target before a command that uses it.

## Routine colour stage 0xA1 (kuluu-next-dwfc.15.2)

1. Use an Elvaan male actor (`char_look.race` 3). On a local server, set it before login with `local sql`.
2. Stand outdoors by day. The actor targets a second character (the colour lands on the target).
3. Actor: `!injectaction 3 257`. This sends category 3 (weapon skill finish) with animation 257, so both clients load file 61548.
4. `clor` starts about 3.2 s after the action. The `0xA1` black fade runs from about 3.3 s to 3.45 s.
5. Watch the target's body: light grey-cyan, then black, then cyan. Without `0xA1` there is no first black dip.
6. Capture with `--timing`. Count frames with `--fps-cap 60`; the whole `clor` lasts 1.4 s.

## Routine colour lock against overlay (kuluu-next-dwfc.15.3)

- Pair one: `!injectaction 11 1464` with any target (the actor itself is fine). File 51111 plays on the actor.
  The static rule says: no overlay shows on the actor's body. If the reading is wrong, a scrolling tint shows from 0.27 s to 1.3 s.
- Pair two: target yourself, then `!injectaction 11 2267` (file 87010). `tgt0` runs about 2.2 s after the start.
  The static rule says: its overlay colour fade to black (`00 00 00 80` at about 2.3 s) does not apply.
- Run both on one character and record the body crop with `--timing` in both clients.

## Ranged attack add-effect spark (kuluu-next-f6s0.22.22)

LSB gives a ranged hit an add-effect only through the ammunition (or an ammunition-less weapon). Enspell does not reach it.

1. Shooter: `!changejob RNG 99`, `!capallskills`, `!additem 17152` (Shortbow), `!additem 17322 99` (Fire Arrow).
   `/equip ranged "Shortbow"`, `/equip ammo "Fire Arrow"`.
2. Target: `!mobhere 17186880` (Forest Hare, zone 100), target it, then `!exec target:setUnkillable(true)`.
   A mob at 0 HP gets no add-effect, so it must not die. `!hp 30000` refills a targeted mob to its maximum.
3. `/ra <t>` from about 10 yalms. Fire Arrow has the default proc chance of 100%. A very low resist roll can still drop it.
4. Proof of a proc: the chat line "Additional effect: N points of damage".
5. Watch for routine `hit3` (global `ROM/0/0.DAT`, add-effect kind 1) from `atpr` at the hit. Compare both particle censuses.
6. Control shot: Iron Arrow (`!additem 17320 99`) has no add-effect.
7. Second kind, if needed: Bloody Bolt `18151` with Light Crossbow `17216` (kind 21, routine `hi26`); not on undead.

## Event picture backing, second 0x89 event (kuluu-next-f6s0.18.118)

Scan: event blocks of zones 102, 210, 256, 257, 261, 263, 267, 277, 282 and 284, constant operands of `0x89`.

- Use `!zone 210` (GM_Home), then `!cs 54`. Block of actor `0x10d2025` opens map id -102 at offset 26, at the start.
  A menu query comes first. The branch that reaches `0x89` was not decoded: take the first choice, then try the others.
- Fallbacks: zone 282 `!cs 1` (ids -122; long arrival scene), zone 261 `!cs 21` (-119), zone 284 `!cs 4` (-113 to -116).
- `!cs` names the player, not the block actor. It worked for `!cs 225` (zone 102); it is untried for these.
- Watch the four screen edges before, during and after the picture: no world may show.

## Cast sound when an actor is freed (kuluu-next-zm81.62)

Mob casting: `!exec target:castSpell(206, player)` makes the targeted mob cast Freeze (8.5 s) at you.
The mob needs MP, so use a mage mob (the fixture of kuluu-next-xxef). `!godmode 1` keeps you alive.
A mob with no MP can cast a song at no cost: `!exec target:castSpell(386, target)` (Mage's Ballad, 8 s).
A song may use other cast sounds than 5015 and 5032.

- Caster despawn: start the cast, and within 2 s send `!despawnmob` with the mob targeted.
  LSB sends the `kesu` fade at once and removes the mob about 3 s later. The cast state is frozen under the despawn state.
  Expect no interrupt action at the despawn (read from code; check the packet log).
- Cast target despawn: the player casts at a mob (`!changejob BLM 99`, `!addallspells`, `/ma "Freeze" <t>`).
  Within 2 s the second character sends `!despawnmob <mob id>` (the id from `!getid` before the cast).
- Zone change: while the mob casts, the listening character sends `!zone 100`.
- Record the sound log (`FFXI_SOUND_LOG=1` on the reference) and Kuluu `sfx requested` and `sfx stopped` lines.

## /heal just after a swing or a spell (kuluu-next-f6s0.134)

LSB refuses `/heal` while the player is engaged. It disengages on the first AI tick after the kill, up to 400 ms later.
So a `/heal` at 0.3 s can be refused. A run with no status change is void; repeat it until three runs hold.

Setup, per run: unarmed or one slow weapon, level 99, `!mobhere 17186880`, target it, `!hp 1`. The first swing kills.

Trigger (run from the repository root; set the ports from the launchers). Send `/attack <t>` after the script starts.

```python
import sys, time
sys.path.insert(0, 'scripts')
import pair_drive as p
client = p.Kuluu(agent=AGENT, key_port=KEY_PORT)  # or p.Reference(REF_PORT)
mark = client.chat_mark()
while True:
    lines, mark = client.chat_after(mark)
    if any('defeats' in (l['text'] or '') for l in lines):
        break
    time.sleep(0.02)
time.sleep(0.3)
client.chat('/heal')
```

Self-target Cure: `!changejob WHM 99`, `!addallspells`, `/ma "Cure" <me>`; use `'recovers'` as the pattern. No mob is needed.
Run each case three times per client, with `--timing`. Time the status (s2c 0x037) to the first kneel frame, own and observed.
`/heal` toggles: stand up (`/heal`) and wait 3 s before the next run.
