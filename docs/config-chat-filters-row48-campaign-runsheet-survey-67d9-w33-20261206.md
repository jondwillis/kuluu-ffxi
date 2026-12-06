# Chat Filters row 48 (Campaign-Related Data): fixture and runsheet (kuluu-next-1yjl.20.3)

Author: survey-67d9-w33, 2026-12-06. Code-only work. No client, server or lease was used. Nothing here was run live.
Serves gap: "config: Config > Chat Filters: Campaign-Related Data (row 48) suppresses Campaign lines" (owner kuluu-next-1yjl.20).
Pins: reference `4cb22de1`, game `30261102_0`, baseline profile; LSB `73e01519`. Row 48 is word C bit 10 (`docs/chat-filter-option-words.md`).

## Class

The reference code gives no direct answer. Read in the pinned recompilation (evidence only; function names locate it):

- The battle-line filter `f_100ade80` (0x100ade80) tests one descriptor per message category from 11 key tables (0x1035d248, 0xc8 bytes each, 50 entries). It calls the only descriptor getter `f_100e49d0`.
- No key table holds a C10 descriptor (`0x40000400`). Category 48 holds C17 (alter egos). Categories 46 and 47 hold none. So no basic-message category is filed under row 48.
- No code reads the byte at word C + 1 directly. The word C offset `0x2cfe0` appears only in the getter and setter functions at 0x100e49d0 to 0x100e4b40.
- The same blind spot hides row 46 (B26), which the reference does hide (mode 121, survey-67d9-p68). So this negative does not prove that row 48 gates nothing. The consumer is not found statically.

Conclusion: the gated class is not established. The run below collects it. The best candidate is the class that carries Campaign text in the data: zone dialog lines (s2c 0x02A, mode 121) of Jugner Forest [S] (zone 82) ids 7302-7305, 7293, 7294 (`docs/campaign-research-20261202.md` F6). LSB has no other Campaign sender (it sends only the 0x071 influence packet). If the six lines stay visible with row 48 ON, record that. Then the class is another one, and the Bead needs retail evidence or a hex-level search of the consumer.

## Fixture

`campaign-chat-lines-syncampaign` in `scripts/synthetic-provider/registry.json`. Overlay `scripts/synthetic-provider/fixtures/campaign-chat-lines-syncampaign/syncampaign.lua`, GM command `syncampaign` (permission 4). Lock server only.

- `!syncampaign all` sends the six lines in order. `!syncampaign N` (1-6) sends one.
- The line goes to the commanding character only. Run the command on each observer.
- The command refuses outside zone 82.

| N | Message id | Line |
| --- | --- | --- |
| 1 | 7302 | A Campaign battle has begun. |
| 2 | 7304 | The Beastman Confederate forces have retreated! |
| 3 | 7305 | The Allied Forces of Altana have retreated... |
| 4 | 7293 | San d'Orian Army Unit 12 leaves. Result: Victory |
| 5 | 7294 | Bastokan Army freelance 7 leaves. Result: Defeat... |
| 6 | 7303 | The Campaign battle has ended. |

Offline checks: `python3 -m unittest scripts.test_synthetic_provider -k syncampaign` (registry entry, gap name, GM line length, command output against a mock player).

## Live run

Lock-server work on a local slot. Never on xi-trial. Two observers: R (reference) and K (Kuluu). Both need GM level 4 or more.

1. Capacity and leases as in `.agents/skills/bead-cycle/references/environment.md`: `lease.py acquire --pool pair`, then `python3 scripts/synthetic_provider.py local any lock acquire --note kuluu-next-1yjl.20.3`. Record slot N. The acquire stages every overlay, so `syncampaign` loads at map start.
2. GM level: `local N sql "select charname,gmlevel from chars where charname in ('<R>','<K>')"`. Set below 4 to 5.
3. Stage by SQL, not `!pos`: `UPDATE chars SET pos_zone=82,pos_x=<x>,pos_y=<y>,pos_z=<z> WHERE charid IN (<R id>,<K id>)` through `local N sql`, with the characters offline. Take x, y and z from any open ground in zone 82 (an existing zone-82 character row, or the Jugner Forest [S] spawn).
4. Credentials with `local N creds`. Launch R with `XI_CONTROL_PORT` set to the leased `reference-port` (also pass it as `pair_drive.py --ref-port`). Launch K as Kuluu minimal-ui with `--chat-keep-visible` and `FFXI_AGENT_LISTEN`.
5. Baseline: Chat Filters row 48 OFF on R and K. Esc out of Config (four presses on the reference) before testing. Run `!syncampaign all` on R, then on K. Capture the chat on both. Record the mode of each line on R (reference chat trace). Expect six lines in mode 121.
6. Row 48 ON on R and K. Esc out of Config after the change. Run `!syncampaign all` on R and K. Record which lines print.
7. Row 48 OFF again on R and K. Esc out of Config. Run `!syncampaign all` once more. The lines must return. This proves the toggle, not a stale log.
8. Single lines: repeat steps 6 and 7 with `!syncampaign 1` and `!syncampaign 4` only if step 6 hid some lines but not all.
9. Control: with row 48 OFF, set row 47 (Lot results) ON and run `!syncampaign all`. The lines must stay, so the hide in step 6 belongs to row 48.
10. Cleanup: rows back OFF on R and K and capture the page. `/shutdown` each client; wait 90 s before a relogin. `local N lock release`, `lease.py release --all`, `host_capacity.py release --actor <actor>`.

## Evidence and scoring

- File: `docs/config-chat-filters-row48-campaign-paired-observations-<actor>-<date>.json`. Per step: command, line text, mode on R, Kuluu screenshot path, result on each client.
- Mark the lines `synthetic provider (not LSB-produced behaviour)`. Record slot, host and executable hashes.
- Expected Kuluu result: `chat_filter.rs` does not consume row 48, so Kuluu shows the lines with row 48 ON. If the reference hides them, that is `different`, reason class `needs-fix`.
- If the reference shows the lines with row 48 ON, the row gates another class. Record `class not reached`, keep the gap open, and keep the Bead's blocker note.
- The coordinator scores the gap. Only a paired run moves it.
