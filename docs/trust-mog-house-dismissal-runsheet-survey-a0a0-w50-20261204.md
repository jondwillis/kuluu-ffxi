# Trust dismissal on Mog House entry run sheet (kuluu-next-f6s0.51)

Author: survey-a0a0-w50, 2026-12-04. Bundle: `kuluu-next-f6s0.51`. Lane: local lock server slot, no shared-server work.
Gap: "trust: Trust dismissal messages and model despawn on Mog House entry with a Trust out".
Earlier pair: [tr1 observations](trust-distortion-paired-observations-tr1-20261203.json) T1 (refusal in door cities matched) and T2 (not producible on xi-trial).
Mog House entry method: [role-swap observations](mog-house-host-role-swap-paired-observations-20261202.json) and the recipe `trust-dismiss-gm` in [w22 recipes](trial-staging-recipes-20261202-w22.json).

## Finding: no Lua overlay is needed

`xi.trust.canCast` in the image (the LSB trust globals script) returns 0 for a caster with `getGMLevel() > 0` and `getVisibleGMLevel() >= 3`.
That return comes before the `canUseMisc(xi.zoneMisc.TRUST)` city check, so a visible-GM character can call a Trust in Southern San d'Oria.
Set the level per character with `!exec player:setVisibleGMLevel(3)` (glyph 0x95; `!togglegm` gives level 7 on clones).
Result label: `lock server GM command` (a GM bypass of the city refusal; the dismissal itself is server code).
Open risk: Kuluu may gate the Trust spell on the client side. If the cast never reaches the server, record that as a difference in its own right.

## Steps

1. `python3 scripts/hub_push.py --sync`, then `python3 scripts/synthetic_provider.py local any lock acquire --note kuluu-next-f6s0.51`. Note the slot N and ports.
2. Stage one leased character per side with `local N sql`: `chars.moghouse` set to its own charid, `pos_zone=230`, saved state first. Both clients offline during `place` and `sql`.
3. Launch through `scripts/run-reference.py` and `scripts/run-client.py` (`--menu-profile baseline`). Exit 75 means queued; stop at the first setup failure.
4. Per client, 2 s apart: `!addalltrusts <name>`, `!exec player:setVisibleGMLevel(3)`, `!pos 162.8 -2 163` (outside the Mog House door in zone 230), `!exec player:setVisibleGMLevel(3)` again if `!pos` clears it.
5. Summon Shantotto II with Magic > Trust (wait for the party row and model). Record chat log and party frames.
6. Hold A at the door. Record at the zone-in: dismissal line, party row, model removal, timing. Capture before and after.
7. In the Mog House, leave by the exit and check that no Trust returns. Repeat step 5 inside the Mog House only to log the refusal line, if any.
8. `!exec player:setVisibleGMLevel(0)`, log out, restore the saved SQL rows with UPDATE (never DELETE). Stop clients by own PID. `local N lock release` and release the leases.

## Scoring

Row text: "trust: Trust dismissal messages and model despawn on Mog House entry with a Trust out". Same lines and party-row change in both clients scores matched.
Every different row needs a reason class and a Bead. Close the gap only on the paired observation.
