# Avatar and trust arrival effect (`spop`): static reference specification

Bead: `kuluu-next-ptu4.29` (also informs `kuluu-next-dwfc.4.14`). Static research only; no client was launched.

## Provenance

- Game `30261102_0`, pin `4cb22de`. On the Mac mini, `reference/xi-on-anything/generated` is the November image.
  `FFXiMain.unpacked.dll` sha256 `9ffe724c...75143869`. Addresses below are guest VAs in that image.
- DAT bytes: `build/game-installs/30261102_0`. File ids resolve through `VTABLE.DAT` / `FTABLE.DAT`.
- Scheduler times are routine frames. Kuluu runs the routine clock at 60 Hz (`ROUTINE_FPS`). Stage delays are relative to the previous stage.
- Server side: LSB `map/packets/entity_update.cpp` sets packet byte `0x28` bit `0x04` on `ENTITY_SPAWN` when
  `spawnAnimation == Special`. `pet_entity.cpp` and `trust_entity.cpp` set `Special` for the first spawn.

## 1. Flag decode (packet to actor)

- The 0x0E handler (`0x1009b550`) decodes the packet dword at `+0x28` inside the update-mask `0x04` section (test at `0x1009bd9f`).
- Bit 2 of that dword is copied to actor field `+0x12c` bit 23 (`0x00800000`), at `0x1009c42a`..`0x1009c456`.
  The actor is the entry for the packet's target index in the actor table at `0x10481ca0`.
- The 0x0D handler (`0x10099ae0`) writes the same actor bit at `0x1009a77f`. PCs can carry the flag as well.
- The bit is stored as state and is overwritten by each later status-section update. For a pet, LSB sets it only in the spawn packet.
  For a trust, LSB sets it in every 0x00E (byte `0x28`, value `0x45`).
- Kuluu: this is `PosHead.flags3` bit 2 (`ffxi-proto/src/decode/entity.rs`). `mod flags3` has no constant for it yet.

## 2. What the flag triggers

- Model build (`0x1008f740`) runs once per actor build. The per-frame materialise loop in `0x10095900` limits how many models it builds in one frame.
  - If actor `+0x12c` bit 23 is set, the model object is initialised (`0x100c56e0`) with FourCC `spop` (`0x706f7073`).
    Otherwise the FourCC is 0. A third path (an actor 2-bit form value of 1, `0x10087dc0`) uses another initialiser and ignores the flag.
  - The initialiser stores the FourCC as a pending action at model `+0x8c4`.
  - With `spop` and a nonzero actor kind (`+0xee`), the model colour `+0x660` becomes `0x00808080`: neutral RGB, alpha 0.
    The default is `0x80808080`. So the model is built fully transparent. Pets and trusts get a nonzero kind (1 for a standard model look).
- Model update (`0x100d1070`): when the model reports itself loaded (`0x100d12d0`) and a pending action exists,
  it calls `SetAction` (vtable slot `+0x298`, `0x100cee40`) with caster = target = this model.
  - Success clears the pending action. Failure keeps it and retries each frame (message at `0x103609a0`, "SetAction failed, retrying").
- `SetAction` looks up a scheduler (chunk kind 7) named by the FourCC in the model's own resources first.
  If none is found, it looks in the global scheduler table (`[0x1047e2d8]+0x40008`). It then starts that scheduler on the model.
- Result: the source is the avatar's own model DAT `spop` routine. The summon spell's action DAT is not the source.
  Spell animation 288 is file 3088 (`ROM/97/96.DAT`). Its `main` only plays motion `shsm` and calls `mdam` on the caster.

### Per-avatar data (models from LSB `mob_pools` / `pet_list`; file id = model + 1300)

| Avatar | Model | Model DAT | `spop` routine | Burst file (2800+index) |
|---|---|---|---|---|
| Carbuncle | 16 | 1316 `ROM/97/66.DAT` | lock 180, SpellEffect 600 at t=180 | 3400 `ROM/97/97.DAT` |
| Fenrir | 17 | 1317 `ROM/97/67.DAT` | lock 180, SpellEffect 601 at t=180 | 3401 `ROM/97/98.DAT` |
| Ifrit | 18 | 1318 `ROM/97/68.DAT` | lock 180, SpellEffect 602 at t=180 | 3402 `ROM/97/99.DAT` |
| Leviathan | 20 | 1320 `ROM/97/70.DAT` | lock 180, SpellEffect 604 at t=180 | 3404 `ROM/97/101.DAT` |

- Each `spop` has the same shape: `0x07` AnimationLock 180 frames at t=0, then `0x19` SpellEffect at t=180. Only the index differs.
- The burst file's `main` runs on the avatar. Its particle generators and the arrival motions (`pp00`, `pp10`, `pp30`, `pp40`) differ per avatar.
  Those motions come from the avatar's own model DAT.
- The global table holds a fallback `spop` (`ROM/0/0.DAT`): SpellEffect 616 (file 3416) at t=0. A model with no `spop` of its own uses it.

## 3. Visibility timeline (frames after the spawn packet's model finishes loading)

The avatar is transparent from model build. The `0x29` ActorFadeOnCaster stages of the burst set its colour. Times are absolute from the `spop` start.

| Avatar | Hidden until | Fade-in | Settle to neutral `0x80808080` | Idle transition (`0x28`) |
|---|---|---|---|---|
| Carbuncle | 262 | 262-266 to `0x80ffffff` (overbright white) | 326-406 | t=480, blend 60.0 |
| Fenrir | 245 | 245-285 to `0x7f808080` | already neutral | t=449, blend 24.0 |
| Ifrit | 265 | 265-297 to `0x148096aa`, 282-317 to `0x808096aa` | 334-414 | t=447, blend 20.0 |
| Leviathan | 220 | 220-280 to `0x7fffffff` (white flash) | 310-370 | t=370, blend 60.0 |

- Each burst also sets the colour to alpha 0 at its own start (`0x00ffffff` or `0x00808080`). This keeps the avatar hidden.
- Carbuncle burst `main` starts `cst0` at +12. Its stages hold the avatar busy and locked for 220 frames.
  It plays motion `pp00` from t=50 for 180 frames. At t=134 it starts the model's `efon` routine (gem glow, model DAT dir `ban_`).
  At t=220 it calls `mdam`. Sound `2073` plays at +32 of `main`.
- Locks: Carbuncle 220, Fenrir 210, Ifrit 262, Leviathan 160 (`0x59`). Fenrir also locks movement (`0x2e`) and facing (`0x2f`). Ifrit adds a `0x07` lock of the same length.
- Idle starts when the burst reaches its `0x28` TransitionToIdle stage. Each motion stage ends before that point.
- In seconds at 60 Hz, the avatar starts to appear 3.7-4.4 s after its model loads and is fully visible by 4.7-5.3 s. The burst particles start 3.0-3.3 s after.
  With a 5 s cast, the burst lands near 8 s from the command if the spawn packet arrives at cast end. The recorded observation says about 7 s.

## 4. Trusts (Curilla)

- Trusts take the same path. The flag is the same, and so are the model build, the `spop` lookup and the alpha-0 start.
- Curilla: model 3006 (`0x0BBE`), file 99913 `ROM/309/26.DAT`. Its `spop` (dir `all_`) is SpellEffect 921 at t=0, with no lock.
- File 3721 `ROM/310/110.DAT` `main`: alpha 0 at t=0, AnimationLock and movement lock for 80 frames, subroutine `cas0`.
  Then sound `6164` at t=31, and a fade to `0x80808080` over t=80-120. Curilla is invisible for 80 frames and fully visible at 2.0 s.

## 5. Cleanup

- The pending `spop` lives in the model object. If the actor's model is destroyed before load, nothing plays.
- The running routine is started with the model as caster and target. It is deleted with that actor (see Reason classes).
  Zone change discards all actor models.
- If a later build of the same actor happens while the actor bit is still set, it requests `spop` again.
  The return after `/hidetrust off` shows it live (docs/charts/trust-hidden-alter-ego-effects.md#return-after-hidetrust-off).

## Kuluu mapping

- `RoutineLookup::new().with_dat(model).with_dat(global)` matches the own-then-global lookup order.
- `look_resolver::npc_dat_id` gives the model DAT. `StageKind::SpellEffect` and `dispatch_spell_effect_stages` already
  resolve `SPELL_FILE_TABLE_OFFSET + index` and run `main`. Its comment says no trigger fires `spop` yet.
- `StageKind::ActorFadeOnCaster` (0x29) carries the colour fades. The missing parts:
  - the flag decode;
  - the alpha-0 initial colour at model build;
  - starting `spop` once the model is loaded.

## Reason classes

- Missing arrival effect, hidden start and fade-in in Kuluu: `needs-fix`.
- Cleanup on early despawn: traced. The routine holds caster and target references
  (`0x10062830`, `0x10062880`; vtable `0x1032c844`, slots `0x10057cf0` and `0x10057d10` delete the routine).
  The actor destructor walks both referrer lists (`0x10082B10`). So `spop` and its burst `main` end with the avatar's actor object.
