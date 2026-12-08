# Run sheet: packet handlers, fixture group `packet-handlers`

Author: survey-131d-r20, 2026-12-05. File-only preparation. Nothing here was run. No client, server, lease or lock was used.
Census source: [docs/census/packet-handlers.json](census/packet-handlers.json), filed by `kuluu-next-f6s0.66`. Gap shards: `docs/feature-census-gaps/`.
Method rules: [verify](../.agents/skills/verify/SKILL.md), [bead-cycle](../.agents/skills/bead-cycle/SKILL.md), [trial driving](../.agents/skills/verify/references/trial-driving.md).
Pins: reference `4cb22de1` baseline profile, game `30261102_0`. Provider: `lsb` (local lock slot) with synthetic packet injection.
Scorer: the coordinator. The runner writes `docs/packet-handlers-paired-observations-<date>-<actor>.json` and comments on each owner Bead. It does not edit the scorecard or the census.
A closed Bead does not match a row. Reason classes are the scorer's call.
Every result that uses an injected packet carries the label `synthetic provider (not LSB-produced behaviour)`.

## Members

| Step | Gap quoted (census gap `scenario`) | Owner | State |
| --- | --- | --- | --- |
| P1 | "Server-closed shop (s2c 0x040): the open shop window closes and its list clears without player input" | `kuluu-next-tbel` | READY (fixture added) |
| P2 | "/volunteer <text> with and without a target: request (c2s 0x01E) and the reply or refusal line" | `kuluu-next-1yjl` | READY (c2s tap) |
| P3 | "/translate <term> with language arguments: request (c2s 0x02B) and the translated-term reply line (s2c 0x047)" | `kuluu-next-1yjl` | READY, syntax unknown |
| P4 | "/lockstyle or /lockstyleset with an item that cannot be locked: one refusal line per item (s2c 0x11C)" | `kuluu-next-1yjl` | READY (fixture added) |
| P5 | "Records of Eminence: claim a completable objective through its confirmation prompt (c2s 0x10E)" | `kuluu-next-f6s0.21` | READY (reference); Kuluu leg records "no window" |
| P6 | "Full Map: server location markers requested on map open (c2s 0x112) draw as two points or up to ten numbered labels" | `kuluu-next-rvly` | PARTIAL: request only (M1). Marker draw BLOCKED by `kuluu-next-rvly.35` |
| P7 | "Server music volume fade (s2c 0x060): the playing track fades to the server-given volume" | `kuluu-next-zm81` | READY (fixture added), audio unmeasured on the reference |
| P8 | "Two buyers browse one bazaar: the other buyer's purchase (s2c 0x109) prints its line and lowers or removes the row" | `kuluu-next-tbel` | BLOCKED by `kuluu-next-tbel.17` (third client) |

Blockers filed this session: `kuluu-next-tbel.17` (third client as seller) and `kuluu-next-rvly.35` (0x072 marker layout and fixture).
`needs` is set on the P6 and P8 gaps with `census_gaps_store.py`. P8 stays in this sheet as a conditional last block, run only when its blocker closes.

## Fixtures added by this sheet

Added to `scripts/synthetic-provider/registry.json`. Each has a layout source, a staging note, and a cleanup.
Pin the layout reading before scoring: the reference handler reads only the fields named below. LSB sends none of these packets on its own.

| Fixture | Packet | Layout | Basis |
| --- | --- | --- | --- |
| `shop-close-0x040-server-close` | s2c 0x040, size 8 | one zero word; the handler reads no field | handler resets the shop module and closes its menu (census row 0x040) |
| `music-0x060-fade-0-vol0` | s2c 0x060, size 8 | u16 @4 = 0, u16 @6 = 0 | handler passes the two u16 words to the music volume routine; LSB header names them time and volume |
| `music-0x060-fade-60-vol0` | s2c 0x060, size 8 | u16 @4 = 60, u16 @6 = 0 | separates a fade time from a slot index |
| `bazaar-sell-0x109-other-buyer` | s2c 0x109, size 36 | buyer id @4, quantity @8, name @16, seller slot @32 | LSB header; handler prints message 93 for a buyer other than self |
| `lockstyle-error-0x11c-two-items` | s2c 0x11C, size 40 | count @4 = 2, item ids @8 and @10 | LSB header; handler prints message 294 per item |

`python3 scripts/synthetic_provider.py inject-command <id>...` prints each `!inject` line. All are under 130 bytes.
The first `!inject` of a hold needs the map restart rule in [the synthetic provider](synthetic-provider.md#packet-delivery): stage first, then restart the map once.

## Server class

| Step | Class | Reason |
| --- | --- | --- |
| P1, P4, P5, P6 (M1), P7 | lock-server eligible | `!inject` is only mounted on the lock image. Shared `xi-trial` has no staged fixtures |
| P2, P3 | shared-server eligible | Plain slash commands. Run them on the local slot to keep one hold |
| P8 | local slot with three accounts | Seller and two buyers; see its block |

Run the whole sheet on one ephemeral local slot, one hold, one launch of each client. Never use `xi-trial` or the `server:lock` queue while a local slot can start.

## One shared starting fixture

1. `export BEADS_ACTOR=<actor>`; `python3 scripts/hub_push.py --sync`; `python3 scripts/host_capacity.py reserve --actor <actor> --pair --ttl 3h`.
2. `python3 scripts/lease.py acquire --pool pair --ttl 30m --note kuluu-next-f6s0.66`, one `reference-port:<n>`, one `kuluu-keydrive-port:<n>`. Renew with `--ttl 30m` at each step.
3. `python3 scripts/synthetic_provider.py local any lock acquire --ttl 3h --note packet-handlers`. Note slot N, ports and the baseline checksum line. Get accounts with `local N creds`.
4. Stage the fixtures: `python3 scripts/synthetic_provider.py local N stage`, then restart the map once. Check `docker logs` for "Cannot open file" after the first `!inject`.
5. Characters: level 99, 5000 gil. WHM 99 matches the earlier shop trial. The state of the two characters must match on every item below.
6. Launch (gated runners; exit 75 means wait; prefix every command with `BEADS_ACTOR=<actor>`):
   - Reference: `XI_CONTROL_PORT=<port> python3 scripts/run-reference.py --reference-profile baseline --accept-agreement --window 1280x720 --ui 1280x720 --credentials <ref creds> --character <ref char> --server-ports <ports>`.
   - Kuluu: `FFXI_KEY_DRIVE=127.0.0.1:<port> FFXI_AGENT_LISTEN=auto FFXI_WINDOW_SIZE=1280x720 KULUU_TRACE_OUT_IDS=0x01E,0x02B,0x10E,0x112 python3 scripts/run-client.py --menu-profile baseline --credentials <kuluu creds> --character <kuluu char> --server-ports <ports>`.
     Enable the `map_packet` target at TRACE ([npc packet trace](npc-packet-trace.md)); without it the outbound ids do not log. Record the log path.
   - Without `FFXI_AGENT_LISTEN` the `!` lines fail on the Kuluu side.
7. Read the effective settings of both sides and record them. Record Vana time (`!time`).
8. Connection flags for every `pair_drive.py` call below: `--ref-port <ref> --agent <agent socket> --key-drive <port>`. Call it `PD`.
9. Keep both clients logged in for the whole sheet. After an unclean exit wait about 90 s before the next login ("select refused 201").

GM line rules: send each once, at least 2 s apart, one sender at a time. A `!pos` without a zone moves only the Kuluu character: always give the zone.
`/` lines go through key-drive (the Kuluu agent cannot type them); `!` lines go through the agent. `pair_drive.py chat` picks the route.

## Capture tools

- Reference outbound: `python3 scripts/reference_packet_tap.py --port <ref> install --direction c2s --ids 0x01E,0x02B --payload`, then `read --out <file>`, `read --clear`, `remove`.
  The tap holds one direction at a time. `install` again switches it. `--payload` needs `--ids` and shrinks the ring to 512 records.
  The c2s tap needs the host to wrap the packet-out hook; the ak76 T0 check (`kuluu-next-8nus`, closed) is the live precedent. If the tap returns nothing after a known send, record "c2s tap empty" and use frames instead.
- Reference inbound: `install --direction s2c --ids 0x047 --payload`.
- Kuluu outbound: `grep 'map subpacket' <log>` for the ids above, one grep after each command. Kuluu does not trace inbound ids unless it handles them.
- Frames: `pair_drive.py capture` with `expect_change`, one per step.
- Chat lines: `pair_drive.py compare --path 'chat[-1].text' --path 'chat[-1].mode'` after each command; read the last three lines when a command prints more than one.

## Ordered script

All steps run in Northern San d'Oria (231) at the vendor Lucretia, then the Records and Map steps in the same place. The order keeps the target clear until P2 ends and keeps music for last.

| Order | Step | Reason for position |
| --- | --- | --- |
| S0 | start pose and `/echo` marker | same pose and no target on both |
| S1 | P2 `/volunteer` without a target | needs no target |
| S2 | P3 `/translate` | needs no target |
| S3 | P4 lockstyle refusal | no target; fixture or real path |
| S4 | P2 `/volunteer` with a target | target the NPC |
| S5 | P1 shop close | opens the shop, then injects |
| S6 | P5 Records of Eminence claim | menu walk, fixture |
| S7 | P6 Map request (M1) | menu walk |
| S8 | P7 music fade | last, zone-in restores the volume |
| S9 | P8 two buyers | only when `kuluu-next-tbel.17` is closed |

### S0. Start pose

Same lines to both, 3 s apart. Lucretia is a Blacksmiths' Guild vendor in Northern San d'Oria (trial `sh3` of `kuluu-next-sir4`).

```
{"do":"chat","line":"!changejob WHM 99"}
{"do":"sleep","s":3}
{"do":"chat","line":"!setplayerlevel 99"}
{"do":"sleep","s":3}
{"do":"chat","line":"!setgil 5000"}
{"do":"sleep","s":3}
{"do":"chat","line":"!gotoname Lucretia"}
{"do":"sleep","s":4}
{"do":"state","path":"player.zone"}
{"do":"chat","line":"/echo S0 start"}
{"do":"capture","name":"s0","out":"artifacts/packet-handlers-<actor>","expect_change":false}
```

If `!gotoname` fails on the reference side (a GM line goes through the reference route chosen by `chat`), place both with `!pos <x> <y> <z> 231` from the Kuluu result and record the position. Both characters must stand within talking range of Lucretia, 2.4 yalms apart.

### S1. /volunteer without a target (P2 half A)

Tap: `install --direction c2s --ids 0x01E --payload`; `read --clear`.
Inputs, reference and Kuluu in the same order:

```
{"do":"note","text":"P2a volunteer no target"}
{"do":"chat","line":"/volunteer"}
{"do":"sleep","s":1.5}
{"do":"compare","paths":["chat[-1].text","chat[-1].mode"],"loose":true}
{"do":"chat","line":"/volunteer Looking for party"}
{"do":"sleep","s":2}
{"do":"compare","paths":["chat[-1].text","chat[-1].mode"],"loose":true}
{"do":"capture","name":"s1","out":"artifacts/packet-handlers-<actor>","expect_change":false}
```

Expected, reference: `/volunteer` with no argument matches the scored row (`slash-commands: /volunteer with no argument, outdoors`) and sends nothing. `/volunteer Looking for party` sends one c2s 0x01E: read the tap, record the text field. The reply or refusal line is unknown, observe: LSB handles 0x01E as the GM-call packet; record whether a line, a menu or nothing returns. Record log mode and exact text.
Expected, Kuluu: the census says Kuluu sends no 0x01E (`kuluu_sends` false). The grep shows none, and the command prints a not-supported line or nothing. Record both.
Read the tap after each command: `read --out /tmp/pk-s1-ref.json`, then `read --clear`.

### S2. /translate (P3)

Tap: `install --direction c2s --ids 0x02B --payload`; read after each command. Reference reply s2c 0x047 is read from the chat line; switch the tap to `--direction s2c --ids 0x047 --payload` for one repeat of the accepted input.
Syntax is unknown, observe. First read the usage line of the no-argument form, which is a scored row, and take the accepted shape from it.
Auto-translate terms cannot be typed as plain text. Try plain terms first; record every shape that the reference accepts.

```
{"do":"note","text":"P3 translate"}
{"do":"chat","line":"/translate"}
{"do":"sleep","s":1.5}
{"do":"compare","paths":["chat[-1].text","chat[-2].text"],"loose":true}
{"do":"chat","line":"/translate Cure","optional":true}
{"do":"sleep","s":2}
{"do":"compare","paths":["chat[-1].text","chat[-1].mode"],"loose":true,"optional":true}
{"do":"chat","line":"/translate Cure e j","optional":true}
{"do":"sleep","s":2}
{"do":"compare","paths":["chat[-1].text","chat[-1].mode"],"loose":true,"optional":true}
{"do":"chat","line":"/translate Cure en ja","optional":true}
{"do":"sleep","s":2}
{"do":"compare","paths":["chat[-1].text","chat[-1].mode"],"loose":true,"optional":true}
```

Expected, reference: an accepted shape sends one c2s 0x02B (2 header bytes plus a 64-byte term) and prints the term with the source and target language names (census: messages 0x67 to 0x6a with an auto-translate tag). A rejected shape prints the usage line and sends nothing. Record the accepted shape, the 64-byte term text and the printed line.
Expected, Kuluu: no 0x02B; the command prints a not-supported line (see `docs/census/packet-handlers.md`). Record the text.
JP, DE and FR targets may fall under the locale exclusion; try only the English pair and record any others as out of scope.

### S3. Lockstyle refusal (P4)

Two routes. Route A is the real server path. Route B is the fixture, used when route A prints no refusal.
Both clients keep the same equipment: the same body and head piece, both worn.

```
{"do":"note","text":"P4 lockstyle route A"}
{"do":"chat","line":"!additem 16509"}
{"do":"sleep","s":3}
{"do":"chat","line":"/equip main 16509"}
{"do":"sleep","s":2}
{"do":"chat","line":"/lockstyle on"}
{"do":"sleep","s":2}
{"do":"compare","paths":["chat[-1].text","chat[-2].text","chat[-3].text"],"loose":true}
```

Route B: type the fixture line on each client, one at a time, 2 s apart:

```
{"do":"note","text":"P4 lockstyle route B fixture"}
{"do":"chat","line":"!inject synthetic/lockstyle-error-0x11c-two-items.bin"}
{"do":"sleep","s":2}
{"do":"compare","paths":["chat[-1].text","chat[-2].text","chat[-3].text"],"loose":true}
{"do":"capture","name":"s3","out":"artifacts/packet-handlers-<actor>","expect_change":true}
```

Expected, reference: two chat lines, one per item id, in the form "The apperance of your <item> was unable to be locked." (the reference spells it so; census, message 294). The item names for 16509 and 16535 come from the item table. Record the log mode and the line order.
Expected, Kuluu: no handler for 0x11C (`kuluu_handles` false): no line is printed. This is the difference to score.
Cleanup: `/lockstyle off` if route A enabled it; `!delitem 16509` and unequip. Config Misc. Style Lock readback returns to its prior value.

### S4. /volunteer with a target (P2 half B)

```
{"do":"note","text":"P2b volunteer with target"}
{"do":"chat","line":"/targetnpc"}
{"do":"sleep","s":1}
{"do":"state","path":"target"}
{"do":"chat","line":"/volunteer Need a healer"}
{"do":"sleep","s":2}
{"do":"compare","paths":["chat[-1].text","chat[-1].mode"],"loose":true}
{"do":"capture","name":"s4","out":"artifacts/packet-handlers-<actor>","expect_change":false}
```

Tap as in S1. Expected, reference: one c2s 0x01E whose text carries the target name appended with the '%s T1 %s' form (census). Record the exact text field and the target name; the target is Lucretia on both sides. Expected, Kuluu: no 0x01E.
Leave the NPC targeted; S5 uses it.

### S5. Server-closed shop (P1)

```
{"do":"note","text":"P1 shop close"}
{"do":"key","keys":["enter"]}
{"do":"sleep","s":2}
{"do":"state","path":"menu"}
{"do":"capture","name":"s5a","out":"artifacts/packet-handlers-<actor>","expect_change":true}
{"do":"golden","name":"shop-open-before-0x040","paths":["menu"],"optional":true}
{"do":"chat","line":"!inject synthetic/shop-close-0x040-server-close.bin"}
{"do":"sleep","s":2}
{"do":"state","path":"menu"}
{"do":"compare","paths":["menu","menu_stack.depth"],"loose":true}
{"do":"capture","name":"s5b","out":"artifacts/packet-handlers-<actor>","expect_change":true}
{"do":"golden","name":"shop-closed-by-0x040","paths":["menu","menu_stack.depth"],"optional":true}
```

If the Enter does not open the shop on the reference, repeat `/targetnpc` and `Enter` once; record the window title, the first row and the Current Gil box before the inject.
Expected, reference (census): the shop window closes and its list buffer is discarded; no chat line is expected. Record whether the target stays, the cursor state and whether the camera and focus return to the world.
Expected, Kuluu: no 0x040 handler, so the window stays open (predicted; the old row `Vendor: target released after leaving the shop` covers only the player close). If it closes, record the line.
After the step close any window left open with `Escape`. Cleanup: none.

### S6. Records of Eminence claim (P5)

Fixture: `roe-activelog-0x111-development-slot42` (record 1067, count 0). The claim prompt needs a record whose count meets its required count.
Layout of the count: word at packet offset 172 = record id 0x42B plus count shifted left 12 bits, so count N is `(N<<12)|0x42B`.
Required count M of 1067 is unknown, observe: read it from the Objective List detail ("n/M" bar) first.

1. Reference tap: `install --direction c2s --ids 0x10E --payload`.
2. `{"do":"chat","line":"!inject synthetic/roe-activelog-0x111-development-slot42.bin"}`, once, on the reference.
3. Menu walk on the reference, one key per call, named by row text, not a count (ak76 lesson; the Kuluu key driver drops unknown key names without an error):
   `-` (numpad minus opens the menu), `Down` to Status, `Enter`, page to page 2, `Down` to Quests, `Enter`, Records of Eminence block, Current list, the 1067 row `Enter`.
   Use `menu-goto` for rows with a readable label, for example `PD --side ref menu-goto Status`.
4. Read the detail card: record the bar "n/M" and the rewards. If n is below M, re-render with `python3 scripts/synthetic_provider.py local N render roe-activelog-0x111-development-slot42 --set 172:u32=<(M<<12)|0x42B> --name roe-claim-<char>`, type the printed `!inject` line, and reopen the list.
5. Completable colour is `0x80909040` per the fixture note. Select the row, `Enter`, read the type-2 confirm prompt text (messages 0x73 and 0x75 of table 0xc), move the cursor to Yes, `Enter`.
6. Read the tap: expect one c2s 0x10E with the record id; record the bytes. `remove` the tap.
7. Cleanup: `!inject synthetic/roe-activelog-0x111-empty.bin`, or zone out and back in.

```
{"do":"note","text":"P5 roe claim reference leg"}
{"do":"key","side":"ref","keys":["-"]}
{"do":"sleep","s":1}
{"do":"state","side":"ref","path":"menu_stack.top.title"}
```

Kuluu leg: Quests prints "This command is not available yet." and opens no window (`kuluu-next-f6s0.21.1` open). Record one frame and the log grep for 0x10E (none). Do not repeat the walk.
Expected, reference: the prompt, then one c2s 0x10E. Confidence is low on the exact menu action (census), so record every prompt line and the button the claim comes from.

### S7. Full Map markers request (P6, step M1 only)

Tap: `install --direction c2s --ids 0x112 --payload`.

```
{"do":"note","text":"P6 M1 map open"}
{"do":"menu-goto","label":"Map"}
{"do":"sleep","s":2}
{"do":"state","path":"menu"}
{"do":"capture","name":"s7","out":"artifacts/packet-handlers-<actor>","expect_change":true}
{"do":"compare","paths":["menu","menu_stack.top.title"],"loose":true}
{"do":"key","keys":["escape"]}
```

Check the tap on the reference. Expected, reference: c2s 0x112 on Map open (3 send sites; kinds 0, 1 and 2 build the request; record the bytes of each). Record whether LSB answers with any s2c 0x072 (install `--direction s2c --ids 0x072 --payload` for one repeat), and whether any marker is drawn. Hypothesis, unmeasured: LSB sends no 0x072 for Northern San d'Oria and no marker draws.
Expected, Kuluu: no 0x112 sent (`kuluu_sends` false) and no marker draw. Record the grep.
Blocker: the marker draw itself needs a 0x072 type 1 fixture: `kuluu-next-rvly.35`. This step scores nothing about the draw.
If `menu-goto Map` raises "row not found", read the Commands page of the root menu and use the row label that shows; do not send more than 40 presses.

### S8. Music fade (P7)

Prepare: both clients unmuted, same Config music volume (record it), same zone music playing, no battle. Zone 231 continuous music is enough.
Reference audio: no volume readback is known. Use a per-process capture or listen one client at a time; if neither exists, record the Config readback and mark the fade `unmeasured`. Kuluu: the `[sound]` diagnostic records, normalised with `scripts/audio-event-log.py`.
Fade-time probe goes first, then the zero probe.

```
{"do":"note","text":"P7 music fade 60"}
{"do":"chat","line":"!inject synthetic/music-0x060-fade-60-vol0.bin"}
{"do":"sleep","s":5}
{"do":"note","text":"P7 music fade 0 after zone-in"}
{"do":"chat","line":"!pos 0 0 0 230"}
{"do":"sleep","s":10}
{"do":"chat","line":"!gotoname Lucretia"}
{"do":"sleep","s":10}
{"do":"chat","line":"!inject synthetic/music-0x060-fade-0-vol0.bin"}
{"do":"sleep","s":3}
```

Expected, reference: the playing track fades toward volume 0 (gradual for time 60, immediate for time 0) or does nothing when the first word is a slot index. State which. Record the track, the start and end time of the fade by ear or capture, and what the Config Music Volume reads afterwards.
Expected, Kuluu: the `MUSIC_VOLUME` arm handles the packet (census). Record the volume value Kuluu logs and whether the track fades over the packet time.
Restore: the zone hop above returns music on the next zone-in. If either side stays silent, relog it.
The `!pos 0 0 0 230` line also keeps a zone change between the two injects; the second `!gotoname` returns to the vendor spot. If `!gotoname` fails, use the position recorded in S0.

### S9. Two buyers browse one bazaar (P8), conditional

Run only when `kuluu-next-tbel.17` is closed. Needs a third client, the seller, with an open bazaar. The pair is two clients, so this block cannot run on the pair alone.
Fixture: `bazaar-sell-0x109-other-buyer`. The injection goes to each buyer client separately.

Third client: lease the seller with `BEADS_ACTOR=<actor> python3 scripts/lease.py acquire --account tp14nat1206 --note <bead>`. Pools never hand out this account. Launch it with `run-client.py --credentials reference/xi-on-anything/build/milestone-evidence/tp14-nat-login.json --character Bazaark` on its own leased agent and key-drive ports. The seller stays at Northern San d'Oria (staged by `build/survey-131d-w254/seller-stage.sql`: slot 25, item 4096 x12). Release it after the run.
Seller staging (seller offline): one ware in slot 9 with a quantity of 2 or more and `char_inventory.bazaar` set to a price, as in `kuluu-next-3bnz` step 1. Open the bazaar flag by SQL, not by the UI.
Inputs, reference and Kuluu in the same order:

```
{"do":"note","text":"P8 two buyers"}
{"do":"chat","line":"/targetnpc","optional":true}
{"do":"sleep","s":1}
{"do":"note","text":"target the seller, open Check, then View Wares, both buyers"}
{"do":"sleep","s":1}
{"do":"chat","line":"!inject synthetic/bazaar-sell-0x109-other-buyer.bin"}
{"do":"sleep","s":2}
{"do":"compare","paths":["chat[-1].text","chat[-1].mode","menu"],"loose":true}
{"do":"capture","name":"s9","out":"artifacts/packet-handlers-<actor>","expect_change":true}
```

Expected, reference (census): the line "<name> bought <item> x<n>." (system message 93), and the row count drops by one, or the row is removed when the count reaches zero. Run once with quantity 1 and stock 2 (row stays at 1), then `render ... --set 8:u32=1` again for a second purchase (row removed).
Expected, Kuluu: a `BazaarSoldToOther` handler exists (`kuluu-session/src/session/mod.rs`); record the line and the row change.
Note that the seller's browse line "Name begins to browse the merchandise in your bazaar." is a separate scored gap.

## Script order

One `pair_drive.py script` file per section keeps both clients logged in. Run them in this order, with the tap commands between them:

```
PD script artifacts/packet-handlers-<actor>/s0.jsonl
PD script artifacts/packet-handlers-<actor>/s1.jsonl     # tap c2s 0x01E first
PD script artifacts/packet-handlers-<actor>/s2.jsonl     # tap c2s 0x02B first, then one s2c 0x047 repeat
PD script artifacts/packet-handlers-<actor>/s3.jsonl
PD script artifacts/packet-handlers-<actor>/s4.jsonl     # tap c2s 0x01E
PD script artifacts/packet-handlers-<actor>/s5.jsonl
PD script artifacts/packet-handlers-<actor>/s6.jsonl     # tap c2s 0x10E
PD script artifacts/packet-handlers-<actor>/s7.jsonl     # tap c2s 0x112, then s2c 0x072
PD script artifacts/packet-handlers-<actor>/s8.jsonl
PD script artifacts/packet-handlers-<actor>/s9.jsonl     # only when kuluu-next-tbel.17 is closed
```

Each file holds the JSON lines of its section above. Exit codes: 3 wait timeout, 4 producer died, 5 capture not fresh, 6 mismatch with `require_match`.
`golden` steps with both clients attached run `compare`. Record reference-only goldens from a reference-only call: `PD --side ref golden shop-closed-by-0x040 --path menu`.

## Outputs and scoring

| Step | Reference output | Kuluu output (predicted) | Row to add |
| --- | --- | --- | --- |
| P1 | window closes, list discarded, no line | window stays open | `vendor: Server-closed shop (s2c 0x040)` |
| P2 | one c2s 0x01E with text, with target name appended | no 0x01E | `slash-commands: /volunteer with text`, with target |
| P3 | one c2s 0x02B and a language-name line | no 0x02B, not-supported line | `slash-commands: /translate with language arguments` |
| P4 | one refusal line per item id | no line | `equipment: Style Lock per-item refusal line` |
| P5 | claim prompt and one c2s 0x10E | no window, no 0x10E | `quests-roe: Records of Eminence claim` |
| P6 (M1) | c2s 0x112 on Map open; answer unknown | no 0x112 | request half only; draw half blocked |
| P7 | track fades to the packet volume | volume handled | `audio: Server music volume fade (s2c 0x060)` |
| P8 | line plus row change | line plus row change | `bazaar: Two buyers browse one bazaar` |

Differences go to the scorer as `needs-fix`, `intentional` or `undecided`. Label every injected result `synthetic provider (not LSB-produced behaviour)`.
Predictions in this sheet come from the census and are unverified; a run may show the reference doing less (an empty tap, no reply line).

## After the hold

1. All clients: `/shutdown`. `python3 scripts/synthetic_provider.py local N lock release`; record "database restored to baseline".
2. `python3 scripts/lease.py release --all`; `python3 scripts/host_capacity.py release --actor <actor>`.
3. Write the observation file. Comment on `kuluu-next-tbel`, `kuluu-next-1yjl`, `kuluu-next-f6s0.21`, `kuluu-next-rvly`, `kuluu-next-zm81`.
4. Do not drop `needs` on the P6 and P8 gaps: the coordinator does it after the blockers close.
