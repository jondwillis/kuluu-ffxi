# Lock bundle 4y3c runsheet, survey-67d9-p104, 2026-12-05

Source: re-trial queue (content rows whose owning Bead 8lvn closed with commit f8b93b2a) and docs/adoulin-nm-box-survey-131d-w136-20261205.json.
Label: synthetic provider (not LSB-produced behaviour). Pins: reference 4cb22de1 baseline, game 30261102_0. Bundle: kuluu-next-4y3c. Member Beads: kuluu-next-8lvn, kuluu-next-f6s0.27.27.1, kuluu-next-f6s0.27.27, kuluu-next-f6s0.27.30.
Server: `python3 scripts/synthetic_provider.py local any lock acquire --note kuluu-next-4y3c`. Kuluu binary: build/survey-67d9-p104/kuluu-bin (copy of target/debug/kuluu, includes f8b93b2a; launch with run-client.py --executable).
GM lines under 115 bytes, 2 s apart. One Kuluu agent client only.

Members (match gaps and rows by scenario text):
- [x] C1 "Shami's Trove chest closes again after its open animation (synthetic provider)": fixture `shamis-trove-talk-451-453`. `!zone 246`, `!exec` setStatus(0) on 17784990-92, `!pos -57 0 8 246`. Talk Crate (index 159) and Chest (160) in both clients, capture frames at 2, 8, 12, 30 s. Expect Kuluu lid closed by 8-10 s (reference within about 12 s).
- [x] C2 "Adoulin Treasure Box (Ceizak Battlegrounds 5005, model 969) open motion: lid opens with glow on Talk, then closes (synthetic provider)": fixture `adoulin-nm-box-ceizak-5005`. `!zone 261`, `!exec GetNPCByID(17846757):setModelId(969)`, `!synadoulinbox`, Talk index 485, frames at 1, 3, 5, 10 s.
- [x] C3 "Adoulin Treasure Box (Ceizak Battlegrounds 5005, model 969) removed with lid open: box disappears (synthetic provider)": after C2 Talk, `!synadoulinbox off` while open; frames 3 s and 15 s later.
Cleanup: `!synadoulinbox off`, `local N lock release`, `/shutdown` both clients, release leases and reservation.

Run result (local slot 1, Mac mini): C1 and C2 run, both differ (lid closes late, kuluu-next-yxn4.104). C3 run, still differs (kuluu-next-f6s0.27.27.1). Evidence docs/chest-close-timing-survey-67d9-p104-20261205.json.
Notes: the Kuluu character got no item 1065 from !synadoulinbox in this slot; use `!exec player:setLocalVar('synE', 5005)` on it. `reference-root` is reference/xi-on-anything on the mini.
