# Live Kuluu-only golden check of menu_stack.open (kuluu-next-f6s0.81, survey-131d-w385, 2026-12-08)

Local LSB slot 0, Kuluu baseline menu profile, character Surveythrn. No reference client. Commit d8f12fdb5 under test.
Command: `pair_drive.py golden NAME --side kuluu --require-match` (exit 0 = match, 6 = mismatch).

| Golden | State | Result |
| --- | --- | --- |
| roe-menu-after-party-line-w371 | menu closed | fail (menu_stack.open true vs false), rc 6 |
| roe-menu-after-party-line-w371 | Quests > Current open (row 2), party line printed | match, rc 0 |
| roe-menu-after-linkshell-line-w377 | same menu, linkshell line printed | match, rc 0 |
| both roe goldens | menu closed again | fail, rc 6 |
| fishing-menu-blocked-w372 | on foot, status 0 | fail (player.status 0 vs 56) |
| fishing-menu-blocked-w372 | Selbina, rod and bait, /fish, status 56, menu closed | match, rc 0 |
| fishing-menu-blocked-w372 | numpad minus pressed during the wait | fail (menu_stack.open true vs false), rc 6 |

Route: menu key, Left (Missions row 12), Down (Quests row 13), Enter, Down twice. Peer lines via agent `chat` GM line `!exec player:printToPlayer(text, xi.msg.channel.PARTY|LINKSHELL, 'Bsender')`.
The last fishing failure is the known Kuluu divergence kuluu-next-f6s0.72.24 (Kuluu opens Commands while a rod is cast; the reference does not).
