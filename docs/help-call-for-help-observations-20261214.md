# /help sends Call for Help (kuluu-next-f6s0.36.2)

Kuluu check 2026-12-14, actor implement-6f5f-w39, local server slot 0, baseline menu profile,
character Surveynat (charid 10), Kuluu built from branch commit of this change.

## Reference half (recorded, not re-run)

- Packet: from world, `/help` with no argument sends one c2s 0x01A action. The action id is 5 (Call for Help).
  The target id and index are the local player's own. Source: the November 20 passive trace and the
  2026-11-25 bounded trial in the Bead notes (reference pin 4cb22de, game 30261102_0).
- Reply: s2c 0x029 with the refusal. The log line is mode 122 "You cannot call for help at this time."
  when the player is not engaged on a claimed mob.
- Active claim: `<name> calls for help!` (chat mode 16) and the claimed mob label turns orange
  (w2 `cfh-10.png`). `/h` behaves as `/help`. `/callforhelp` is not a command. `/?` is a separate command.

## Kuluu result

- Standing solo in Southern San d'Oria and in West Ronfaure before any hit: `/help` and `/h` print
  "You cannot call for help at this time." and list no commands. Both lines come from the server reply.
- Engaged with a mob that fought back in West Ronfaure: `/help` printed "Surveynat calls for help!" in the
  yellow system colour. The mob label stayed the default pale colour. Claim colouring is
  kuluu-next-f6s0.36.1, so the active row stays different.
- Kuluu lists chat mode null for these server lines in the `chat_log` query, so no mode-based golden is recorded.
- Kuluu's own command list is `//help` (extension surface, Core set), unchanged. Retail `/?` keeps the retail
  listing. Baseline `/help` and `/h` no longer list commands.

## Observed state behind the orange (kuluu-next-f6s0.36.1)

Kuluu check 2026-12-14, actor implement-6f5f-w43, two characters in West Ronfaure on a local server.
This is a Kuluu observation of the server-sent flags, not a reference capture.

- The mob 0x0E update carries a flags word. Before `/help` it read 0x00008101 and the claim id was the caller.
  After `/help` it read 0x0000a101: bit 13 (the `Yell` bit, server entity flag `CALL_FOR_HELP` 0x20) is set.
- The same update clears the claim id to 0. The orange cannot come from the claim, so Kuluu keys on the flag.
- Name colour table rows from the `ncol` DAT group: claimed by party red, claimed by another player
  magenta-pink, yell orange (255,194,130).
- Measured Kuluu colours (modulated): other-player claim nameplate (208,112,208); party-member claim
  Target box (248,152,152) and nameplate red; after `/help` observer nameplate and Target box, and the
  caller's Target box, (224,168,112). The recorded reference orange (cfh-10) is about (226,172,114): within tolerance.
- Tab does not skip mobs another player claimed. Left unchanged: the recorded evidence comes from separate runs
  and needs a fresh paired trial.
