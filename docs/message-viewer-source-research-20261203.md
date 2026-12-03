# Message viewer (f_102023f0): opener and data source

Worker: survey-5ef9-w36, 2026-12-03. Bead: kuluu-next-vxne.50. Mode: static research. No client was launched. No lease was taken.

## Provenance

- Reference pin 4cb22de1a9997df324e0b25e77bd2eda1dac0ef2. November recomp C at `build/reference-november/generated/all` (game 30261102_0, `build.json` build 2026-11-02). Read as evidence only. Nothing was copied into Kuluu.
- Format strings and tables were read from `build/reference-november/generated/FFXiMain.unpacked.dll`.
- The September recomp in `reference/xi-on-anything/generated` has other addresses. There, 0x102023f0 is not a function start.
- Host runtime (not original code): `runtime/portable/gamecore_presence.c` (slots 271, 836, 1483 and the request channel) and `host/host64.c` 380-470, 1171-1180.
- Slot behaviour of the original polcore: `specs/gamecore-slots.presence.txt` section "270..302" (August addresses).

## Result

The viewer shows a PlayOnline message, not delivery-box mail and not a game-server packet.
The text comes from the PlayOnline message service through the polcore mail slots. No FFXiMain packet handler reaches it.
Only a retail PlayOnline session supplies that data. LSB has no PlayOnline message service.

## Opener

1. Friend List main menu `flistmai` (handler f_101ed250, vtable entry 0x1033ae90): item 2 calls f_102021f0 with no filter (0x101ed2ae).
2. Friend List options menu `flmes` (handler f_101ecfa0, vtable entry 0x1033af48): item 3 calls f_102021f0 with the friend's id and a byte at +0x20 (0x101ed0a3).
3. f_102021f0 fills the `msglist` menu (object [0x10664c74], vtable 0x1033bd70) from the service client and opens it (0x1020226a). A failure prints system message 0x7a.
4. The `msglist` item action is vtable slot 23 (0x1033bdcc) = f_10202380. It takes the selected entry (f_10201c20) and starts a read job: f_100f7730(entry ids, callback 0x102023f0, menu) at 0x102023c6.
5. f_100f7730 queues the job on the service client [0x104e0ab8] (f_100f2690, f_100f3570, step table 0x10363260).
   The steps find the message file by its header (slot 291) and read it under install directory 7 or 8 (slots 126, 284, 285).
6. The job runner f_100f2dc0 splits the body with slot 271 (0x100f302c). It then calls the callback (0x100f3073):
   `cb(menu, type, status, 0, rec)`. Status is 0 on success and 0x10 when slot 271 returns 0.

The service client allocates its job slots only when slot 836 returns 1 (f_100f2040, 0x100f2060).
Without job slots f_100f2690 returns 0x10, and no viewer opens.
The parent object [0x10664c70] (f_10200610, vtable 0x1033bd28) is created by the UI init f_101d2790 at 0x101d294e.

## Fields (record `rec`, filled at 0x100f2eba-0x100f3054)

| rec offset | Field | Source |
|---|---|---|
| +0x00, +0x04 | id (u64) | header +0x30, +0x34 |
| +0x08 | From | header +0x10 (15-byte name), replaced by the matched friend or handle name |
| +0x0c | own name | service client +0x68 |
| +0x10 | Title | body text before the first 0x07 byte (slot 271, at most 127 bytes) |
| +0x14 | Message | body text after the 0x07 byte |
| +0x18 | header | the 0x48-byte PlayOnline message header |

- `type` = (u16 at header +0x3e >> 7) & 0x1f. f_102020b0 maps it to a category (table 0x10202148):
  0->0, 1->1, 3->10, 9->2, 10->3, 14->4, 15->5, 16->6, 17->7, 18->8, 19->9, 30->12. Other types map to 11.
- Category 11 prints system message 0x60 and stops (0x10202433).
- Categories 0, 7, 10 and 12 print user text (table 0x1020261c, target 0x102024a3). The others print `Title: ` and a slot 1483 template for the type, without a mask (0x1020253c).

## Output and masking (f_102023f0)

- Every line goes to the chat display f_10129090 on [0x10579310] with mode byte 0x12 (18).
- `From: %s` (0x10386328) uses rec +0x08. It is not masked.
- `Title: %s` (0x1038631c) is masked by f_101bb7d0 at 0x102024cf. `Message: %s` (0x10386310) is masked at 0x10202522.
  Each line is printed only when the text is at most 0x12c (300) bytes.
- Then the viewer window opens through f_10201770: `mes2frnd` ([0x10664c7c]) for type 1, else `mes1rcv` ([0x10664c78]).

## Why no synthetic packet fixture

- The body and header come from polcore slots 278/279 (fetch headers), 275/276 and 280/281, and the saved files under the Viewer's `msg` folders.
  No game-server opcode carries From, Title or Message to this path.
- LSB stores no title or message (docs/trial-server-gm-notes.md, "Delivery rows and the message viewer"). LSB has no PlayOnline service.
- The reference host can send PlayOnline requests to a launcher (`--pol-status stdio`, verbs `msglist` and `msgread`).
  A stand-in launcher could answer them. But the pinned runtime stubs slot 271 (`s271_split` returns 0).
  So the callback gets status 0x10, and f_102023f0 prints nothing, with retail data too.
  It also stubs slot 1483 (empty template text).
- Kuluu has no PlayOnline message client.

## Decision

`retail-only` for the census gap "Config > Global: Chat Language Filter in the message viewer (From, Title and Message of delivery mail)".
A paired trial also needs the original slot 271 split on the reference side, through an original-polcore emulation or a runtime fix.
