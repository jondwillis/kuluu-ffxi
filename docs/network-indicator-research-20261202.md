# Network indicator percentage: static research (census gap 572)

Owner Bead: `kuluu-next-ucg3.19`. Census gap 572: "Network indicator: percentage response to packet loss and added delay".
Author: survey-e1c4-zb, 2026-12-02. Static research only. No client, server or proxy ran.

## Identities and method

- Reference pin `reference/xi-on-anything` 4cb22de1a9997df324e0b25e77bd2eda1dac0ef2. Game 30261102_0.
- Unpacked DLL SHA256 `9ffe724cc88e61a1a4222c3e31b8c2e89bb3ecd0a0e9a88f4828ec0175143869`. Guest = file offset + 0x10329c00.
- Evidence is the generated recomp under `reference/xi-on-anything/generated/all/`. It is read as evidence. No code was copied.
- Kuluu source at HEAD 29d6c567: `kuluu-session/src/net_health.rs`, `kuluu-session/src/session/mod.rs`, `kuluu-render/src/hud/network_status.rs`.
- Earlier work confirmed here: survey-network58, survey-e1c4-wy and survey-e1c4-xp comments on `kuluu-next-ucg3.19`.
- Observed rows: "Network percentage during settled no-input baseline" (matched), "... at first visible zone-loading frame" and "... response to 18-second downstream silence" (different/needs-fix).
- All claims below are static and source-derived. They are predictions until a paired trial confirms them.

## 1. Reference algorithm

### 1.1 Inputs

The percentage has one input: the receive age. Loss rate, sequence gaps, ACK lag and latency are not inputs.

| Claim | Provenance |
| --- | --- |
| The percent is a 32-bit integer at netstat+8 (netstat = connection+0x4638). Every map connection sets it to 100 and the S/R rates to 0. | `f_100fcb50` funcs_017.c:8058; zero-fill in `f_100fa000` funcs_016.c:76229 |
| The HUD reads that integer through `f_100fccb0`. | funcs_017.c:8709; call at 0x10202a21 in `f_10202950` funcs_035.c:127536 |
| A packet gets a receive stamp (connection+0x4188) only after these checks pass: length, the debug drop, and a server sequence newer than the last one. | stamp at 0x100faa13–0x100faa20 (funcs_016.c:81235); freshness check at 0x100fa849 (:80271) in `f_100fa710` |
| A stale, duplicate or reordered-old datagram is discarded with error 6. It does not refresh the stamp. | 0x100fa849–0x100fa85f, funcs_016.c:80271 |
| The receive age (connection+0x4190) has two update paths. With a new stamp: age = now − previous recorded stamp, then the record advances. Without one: a 1000 ms gate sets age = now − recorded stamp. | `f_100fa5f0` funcs_016.c:79141, 0x100fa634–0x100fa705 |
| The 1000 ms gate (timer slot 6) adds frame time only on frames with no new packet. | 0x100fa6a7–0x100fa6ae with `f_100dbfe0` funcs_014.c:14384 |
| The clock is seconds × 1000 + milliseconds from the connection clock. Its source is WINMM `timeGetTime`. | `f_100dc060` funcs_014.c:14603; `f_100dbe00` (survey-network58) |

So the age is the time since the last fresh packet, refreshed about once a second during silence.
In steady flow the age is about one inter-arrival interval.

### 1.2 Update rule and cadence

| Claim | Provenance |
| --- | --- |
| A 3000 ms gate (timer slot 1) runs the update. The gate adds the frame delta and resets to 0 when it fires. The overshoot is lost, so the period is 3000 ms plus less than one frame. | `f_100fcc30` funcs_017.c:8496 with `f_100dbfe0` 0x100dc01e–0x100dc029 |
| On each tick: if age ≥ 10000 ms (unsigned), percent −= 2 × 3000 / 1000 = 6, with a floor of 0. Otherwise percent += 4 × 3000 / 1000 = 12, with a cap of 100. | `f_100fcbb0` funcs_017.c:8251 |
| There is no other smoothing, window or averaging. | same |
| The same tick turns the byte counters into bytes/s: rate = bytes × 1000 / 3000. The counters then reset. | `f_100fcb70` :8119, `f_100fcb90` :8185, 0x100fcc66–0x100fcc70 |
| The receive counter adds the datagram length after `recvfrom`. The send counter adds the `sendto` length. | `f_100fcc20` call at 0x100fa7ca (funcs_016.c:79985); `f_100fcc10` call at 0x100face5 (:82437) |
| The host wraps the frame net routine (`rt_wrap_frame_net`). It changes the cadence only at an uncapped frame rate: 30 Hz, with skipped frame time added. The baseline profile is not uncapped. | `reference/xi-on-anything/host/frame.c:286` |

Derived timing:

- After a silence starts, the first −6 lands between about 10 s and 14 s (1 s age refresh plus the 3 s tick phase).
- From 100, the percent needs 17 ticks to reach 0, about 51 s. The total is about 61–65 s after the last packet.
- Recovery is +12 per tick. 76 → 100 takes 2 ticks, and 0 → 100 takes 9 ticks (about 27 s).
- On the first packet after a gap of G, the age equals G until the next packet or the next 1 s refresh.
  A tick in that window applies one more −6. The probability is at most about 1/3.
- After a connection reset, the recorded stamp is 0, so the first refresh gives age = uptime. One tick before the first map packet gives 94.
  This explains the observed 94% on the first "Downloading data" frame.

### 1.3 Colour bands and icon animation

| Claim | Provenance |
| --- | --- |
| The percent picks one netmeter element family for both arrows: 0% gives element 0, 1–29 gives base 9, 30–59 gives base 5, 60–100 gives base 1. | 0x10202a2b–0x10202a46 in `f_10202950` |
| The phase in a family (0..3) advances every (11 − percent / 10) calls. That is each frame at 100, every 2 frames at 90–99, every 5 at 60–69, every 8 at 30–39, and every 11 at 1–9. At 0% the element is static. | `f_102028e0` funcs_035.c:127277 (counter 0x10664c88) |
| The number uses format `"%3d"` (file offset 0x5c758) and colour 0x60808080. The colour does not change with health. A separate element follows the number. | 0x10202a72–0x10202ac1; DLL bytes at 0x5c758 |
| The upper value is the receive rate (netstat+0). The lower value is the send rate (netstat+4). The S/R label strings are message 0xc/0x5d and the next one. Their order is unresolved. | getters `f_100fcc90` :8669 and `f_100fcca0` :8689 at 0x10202973 and 0x102029d1 |

### 1.4 Send cadence and disconnect

| Claim | Provenance |
| --- | --- |
| The client sends on its own timer (slot 0). The interval is connection+0x417c and starts at 5 × [[0x104e0920]+0x118] ms. | `f_100fa5f0` 0x100fa608–0x100fa61e; `f_100fa000` 0x100fa044–0x100fa049; args from `f_100ef590` funcs_015.c:76838 |
| The interval adapts. If (client sequence − server ACK) is between −1 and 1, it falls by the base interval, but not below it. Otherwise it grows by 50 ms per send, capped at base + 3000 ms. | `f_100fab40` funcs_016.c:81728, 0x100fab53–0x100fabcf |
| The disconnect timeout is 3 × [[0x104e1ca4]+0xc] ms. In state 3, now > stamp + timeout sets state 4 and raises client message 0xfa1. | init 0x100fa0a4–0x100fa0be; check 0x100fa336–0x100fa36f in `f_100fa2d0_body` funcs_016.c:77578 |
| A debug drop can discard received packets: if [[0x104e1ca0]+0x184] ≥ rand() % 100 + 1. Expected value 0; unverified. | 0x100fa7f1–0x100fa811; MSVC `rand` at 0x10315fe0 |

The base interval and the timeout are runtime values. Static reading did not resolve them.
The survey-network61 reference proxy log fits a base of about 400 ms: 21 sends in 18 s with +50 ms backoff.
That run did not disconnect, so the timeout is more than 18 s.

## 2. Predictions

Values assume a downstream rate near 2.5 packets/s, a base interval near 400 ms, and an LSB server that replies once to each client datagram.
These three assumptions are open (section 5). "n" is the number of server packets in 10 s (about 25).

### 2.1 Reference

| Condition | Predicted percent | Reason |
| --- | --- | --- |
| (a) s2c random loss N | 100 while N^n is very small. N = 0.2, 0.6: 100 always. N = 0.9: mostly 100, rare 94/88 dips (0.9^25 ≈ 0.07 per 10 s window). N = 0.95: frequent dips to 94–82, then +12 recovery. | Only a 10 s gap counts. Backoff stays near base because in-sync ACKs keep resetting it. |
| (b) constant delay D (either direction) | 100 for D < 10 s. A step to D ≥ 10 s gives one gap of D, so it decays as in silence. | Delay shifts arrivals and keeps their spacing. Backoff raises the send interval toward the RTT (capped at base + 3 s), so S/R rates fall. |
| (c) jitter ±J (delay ≥ J) | 100 for J < 5 s. Reordered old packets are dropped (error 6) and do not refresh the stamp, but the newer packet already did. | Gaps stay at or below the interval + 2J. |
| (d) c2s random loss N | 100 for N ≤ 0.9, like (a). The downstream rate falls by (1 − N) if the server replies only to client packets. | Lost upstream packets also stall ACKs, so the send interval backs off. |
| c2s blackhole S s | The same as an s2c blackhole of S s, if the server replies only to client packets. | No client packet, no reply. |
| s2c blackhole 25 s | 100 until about +10–14 s, then −6 per ~3 s to about 76–70 by +25 s, one possible extra −6, then +12 per tick to 100 by about +31–34 s. | 1.2 |
| Silence ≥ 61 s | 0 by about +61–65 s, unless the timeout (0xfa1) fires first. | 1.2, 1.4 |

### 2.2 Kuluu (from source)

| Condition | Predicted displayed percent | Reason |
| --- | --- | --- |
| s2c loss N | About 100 × (1 − N), updated every 500 ms, with sample noise of about ±sqrt(N(1−N)/64). For 0.2: about 80. For 0.6: about 40. For 0.9: 0–10, and the silence cap applies when a gap exceeds 3 s. | `recv_ring_health` counts packets over the summed sequence deltas of the last 64 packets (net_health.rs:75). |
| constant delay D | recv 100. send health falls as the ACK lag (about RTT / send interval) exceeds 2. At about 156 ms per send: D = 200 gives 92–100, D = 1000 gives about 60, D ≥ 2200 gives 0. | `send_ack_health` (net_health.rs:84), linear to 0 at 14 sequence IDs of lag. |
| jitter ±J | Falls when reordering occurs (J > half the send spacing). A late packet is skipped before `on_recv`, so its gap counts as loss. | session/mod.rs:6300–6309 (`is_fresh_bundle` before `on_recv`). |
| c2s loss N | recv about 100. send health dips with consecutive lost upstream packets. Display fluctuates, for example 60–100 at N = 0.5. | ACK lag (net_health.rs:84) |
| any blackhole | 0 within about 2–3 s (ACK lag and the 3 s silence cap), then an instant jump on recovery. A disconnect follows at 60 s of silence. | `silence_health` net_health.rs:98; session/mod.rs:6888 |

The source-derived values above estimate the Kuluu send spacing (about 156 ms) from 115 drops in 18 s in survey-network61.

## 3. Kuluu differences

| # | Difference | Suggested status | Reason class | Owner |
| --- | --- | --- | --- | --- |
| 1 | Kuluu lowers the percent on partial loss. The reference stays at 100 unless 10 s pass with no packet. | different | needs-fix | ucg3.19.2 |
| 2 | Kuluu lowers it on added delay and ACK lag. The reference ignores both. | different | needs-fix | ucg3.19.2 |
| 3 | Kuluu lowers it on reordering (jitter). The reference ignores reordering. | different | needs-fix | ucg3.19.2 |
| 4 | Kuluu shows min(send, recv), sampled every 500 ms. The reference has one value that changes only on a 3 s tick by −6 or +12. | different | needs-fix | ucg3.19.2 |
| 5 | Kuluu decays from 3 s of silence and reaches 0 at 60 s, linear in time. The reference waits 10 s, then steps. | different (row exists) | needs-fix | ucg3.19.2 |
| 6 | Kuluu refreshes `last_recv` on every decrypted datagram, stale ones included. The reference stamps only fresh packets. | undecided (small) | needs-fix if observable | ucg3.19.2 |
| 7 | Disconnect: Kuluu at 60 s of silence. Reference at 3 × [[0x104e1ca4]+0xc] ms, observed as 90 s (map-silence-timeout-paired-observations-implement-084c-w458-20261225.json), with message 0xfa1. | different | needs-fix | hwxa4 |
| 8 | Kuluu colours the text with a continuous green-to-red ramp. The reference text colour is constant. Health shows only in the arrow family, with bands at 60 and 30, and a static element at 0. | different | needs-fix | xgt2 |
| 9 | Kuluu colours the send and receive arrows separately. The reference uses one family from the single percent for both. | different | needs-fix | xgt2 |
| 10 | Kuluu animates arrows at a fixed 30 Hz plus a health-speed pulse. The reference slows the phase step as the percent falls and stops it at 0. | different | needs-fix | xgt2 (g1ie notes) |
| 11 | Kuluu sends whenever a 100 ms tick has a payload, with no backoff. The reference sends on an adaptive timer (+50 ms per out-of-sync send). This changes S/R values under delay and loss. | undecided | undecided | xgt2 / packet cadence survey |
| 12 | Reset to 100 on each map connection: both clients reset. Kuluu NetHealth is created per map connection (session/mod.rs:3569). | candidate matched | n/a | needs a zone-change trial |

Suggested new scorecard rows (family `status`), all unobserved until a trial:

- "Network percentage under 20% / 60% / 90% random downstream loss"
- "Network percentage under 200 ms and 1000 ms added downstream delay"
- "Network percentage under ±250 ms jitter with reordering"
- "Network percentage under 50% upstream loss and 25-second upstream silence"
- "Network percentage recovery steps after downstream silence"
- "Network silence disconnect time and message"
- "Network percentage across a zone change"
- Under xgt2: "Network indicator colour band and arrow animation rate at reduced percentage"

## 4. Trial recipe

Tool: `scripts/fault_proxy.py` (docs/fault-proxy.md). It applies seeded per-direction `loss`, `delay_ms`, `jitter_ms` and timed blackholes.
Jitter is uniform ±J, and the delay is clamped at 0, so set `delay_ms` ≥ `jitter_ms`.
The macOS `dnctl`/`pfctl` dummynet would affect all host traffic, so do not use it.

Isolation: use only the lock server `xi-survey`. Never point the shared `xi-trial` at the proxy.
`zone_settings` is global, so run the two clients one after the other through the same proxy and schedule.
survey-network61 used this routing successfully on a cloned backend.

1. Leases. Stop on "held by":
   `BEADS_ACTOR=<owner> python3 scripts/synthetic_provider.py lock acquire`;
   lease two trial accounts; `BEADS_ACTOR=<owner> python3 scripts/lease.py acquire proxy-port:54310 --note kuluu-next-ucg3.19`.
2. Stage both characters at the same position (survey-network61: zone 230, (159, −2, 158.7), heading 227) with `synthetic_provider.py place`.
3. Route the map link to the proxy on the private database only:
   `python3 scripts/synthetic_provider.py sql "UPDATE zone_settings SET zoneip='127.0.0.1', zoneport=54310;"`.
   The client must run on the proxy host. `lock release` and `ensure_zone_address` restore the values.
4. Write `sched.json` (times from proxy start; start the proxy just before launch):

   ```json
   [{"at_s":90,"action":{"cmd":"set","dir":"s2c","key":"loss","value":0.2}},
    {"at_s":150,"action":{"cmd":"clear"}},
    {"at_s":180,"action":{"cmd":"set","dir":"s2c","key":"loss","value":0.6}},
    {"at_s":240,"action":{"cmd":"clear"}},
    {"at_s":270,"action":{"cmd":"set","dir":"s2c","key":"loss","value":0.9}},
    {"at_s":330,"action":{"cmd":"clear"}},
    {"at_s":360,"action":{"cmd":"set","dir":"s2c","key":"delay_ms","value":200}},
    {"at_s":420,"action":{"cmd":"set","dir":"s2c","key":"delay_ms","value":1000}},
    {"at_s":480,"action":{"cmd":"clear"}},
    {"at_s":510,"action":{"cmd":"set","dir":"both","key":"delay_ms","value":300}},
    {"at_s":510,"action":{"cmd":"set","dir":"both","key":"jitter_ms","value":250}},
    {"at_s":570,"action":{"cmd":"clear"}},
    {"at_s":600,"action":{"cmd":"set","dir":"c2s","key":"loss","value":0.5}},
    {"at_s":660,"action":{"cmd":"clear"}},
    {"at_s":690,"action":{"cmd":"blackhole","dir":"c2s","seconds":25}},
    {"at_s":755,"action":{"cmd":"blackhole","dir":"s2c","seconds":25}},
    {"at_s":820,"action":{"cmd":"clear"}}]
   ```

5. Start the proxy:
   `python3 scripts/fault_proxy.py run --seed 1 --log /tmp/fp-ucg319-<client>.jsonl --sock /tmp/fp-ucg319.sock --map udp:54310:<XI_SURVEY_HOST>:59430 --schedule sched.json`.
   Get `<XI_SURVEY_HOST>` from `synthetic_provider.py status`.
6. Reference: `scripts/run-reference.py --server-ports 59431,59430,59001` with the baseline profile. Verify effective settings.
   Capture the HUD every 1 s or faster. The reference changes only on 3 s ticks, so 1 s bounds each step to ±1 s.
7. Kuluu: `scripts/run-client.py --server-ports 59431,59430,59001,59002 --graphics-profile saved` at 30 FPS. Record `NetStats` events (500 ms) and HUD frames.
8. Optional long silence, a separate run: `ctl --blackhole s2c 90`. Record the time of message 0xfa1 or the disconnect, and the percent floor.
9. Optional zone change: walk through a zone line after step 4 ends. The proxy stays in the path because every zone uses the same `zoneport`.
10. Cleanup: stop the proxy, `lock release`, release the port and account leases. Confirm that `zone_settings` is restored.

Use the proxy `stats` lines to record `fwd`/`drop` per direction each second. They check the reply-per-packet assumption and the send interval.

Expected readings (proxy time):

| Phase | Reference | Kuluu now |
| --- | --- | --- |
| 0–90 s settle | 100 (94 possible on the first frame) | 100, with known idle dips (row note) |
| 90–150 s s2c loss 0.2 | 100 | about 75–85 |
| 180–240 s s2c loss 0.6 | 100 | about 35–45, with dips |
| 270–330 s s2c loss 0.9 | mostly 100, rare 94/88 | 0–15 |
| 360–420 s s2c delay 200 ms | 100; S/R may fall | 90–100 |
| 420–480 s s2c delay 1000 ms | 100; S/R fall (backoff) | about 30–70 |
| 510–570 s both 300 ± 250 ms | 100 | well below 100 (reorder + lag) |
| 600–660 s c2s loss 0.5 | 100 | fluctuating 50–100 |
| 690–715 s c2s blackhole | 100 to about 700–704, then 94, 88, 82, ~76; then +12 per tick | 0 by about 693; instant recovery |
| 755–780 s s2c blackhole | the same shape as the c2s blackhole | 0 by about 758; instant recovery |

The proxy seed does not give identical drop patterns, because each client has a different packet rate. Compare distributions and step times, not single packets.

## 5. Open questions

1. Base send interval 5 × [[0x104e0920]+0x118] and timeout 3 × [[0x104e1ca4]+0xc]: measure them (c2s spacing at idle, and step 8).
2. Does the LSB map server send only in reply to client datagrams? `vendor/server` here lacks the map networking source. The proxy `stats` answer this.
3. Which netmeter DAT elements do the reference indices 0, 1–4, 5–8 and 9–12 select? xgt2 numbers the families 0–11, with 12 as shaft-only.
4. Are the S/R labels in receive-then-send order? The upper value is the receive rate (1.3). If "S" is on top, Kuluu may show the values swapped (xgt2).
5. Is the extra −6 after a silence visible live? Section 1.2 predicts that it happens at most about one time in three.
6. Is the debug drop value [[0x104e1ca0]+0x184] zero in the baseline? A nonzero value would add loss inside the client.
7. Kuluu `send_health` 0 in 91/200 idle samples (survey-aabd-w2, high host load) is still open on `kuluu-next-ucg3.19`.
