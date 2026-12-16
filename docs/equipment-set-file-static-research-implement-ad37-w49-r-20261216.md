# Equipment set files and packets (static research)

Bead: kuluu-next-kdo9. Actor: implement-ad37-w49-r. Reference xi-on-anything 4cb22de, game 30261102_0.
Source: static reading of the pinned recomp translation of FFXiMain.dll. No client was launched.
Layouts below are interoperability contracts. Addresses are guest addresses, for provenance only.

```text
FILE. USER/<char>/es{page}.dat, page = set/20 (0..9), 200 sets (name builder 0x101a9ab0/0x101a9dc0, strings "%s%d%s","es",".dat").
 Header 24 bytes (generic user-file class, writer 0x101bafe0, reader 0x101bb190): u32 version=1; u32 never assigned by the writer
 (stack residue, observed 0), ignored by the reader; 16-byte MD5 of the 0x640 payload. Read fails (version != 1, MD5 mismatch, short
 or missing file) -> the page is rebuilt in memory as defaults (0x101a9d70): names "Set%03d" (set+1), all slots Keep. Not written then.
RECORD 80 bytes: name[16] + 16 slot entries in equip-slot order. Default/Delete record built by 0x101a8b00.
SLOT ENTRY (0x101a8ac0 init, 0x101a8b90 Use Current, 0x101a8f00 resolve, 0x101a8d90 match):
 byte0 bits0-1 = state (0 Keep, 1 Item, 2 Remove); byte0 bits2-7 = bag/container id (bag<<2, 6 bits);
 byte1 = container index; bytes2-3 = u16 LE item id. Example: wardrobe 8 index 3 -> 0x21 0x03 lo hi; wardrobe2 (10) -> 0x29.
 Bag 63 (byte0|0xFC) is a transient "not found" marker used only during resolve. Equippable bags (0x101a8c90): 0, 8, 10..16.
NAME. Setter 0x101a89c0 zero-fills 16 bytes and copies only if strlen <= 15, else leaves the old name. Change Name (0x101a8670)
 opens the text input (0x101c71b0) with max 15 bytes, mode 4, initial text = current name; commit 0x101a8740 -> 0x101a9f60:
 an empty string restores "Set%03d". No ASCII filter in this path; text passes the client's multibyte conversion (0x101b8850).
 The observed 10-char inline limit has no source here; undecided (likely input-field width 0x14a or platform layer).
OPTIONS rows (jump table 0x101a9964): Edit, Change Name, Copy, Paste, Delete, Use Current, Equip, Style Lock.
 Paste, Delete and Use Current each ask Yes/No first (0x10212440, table 9 messages 0x115/0x116/0x117); only Yes mutates.
 Copy (0x101a8a10) mallocs an 80-byte client clipboard (global 0x106639a0); Paste (0x101a8a70) copies name+slots from it.
 Paste is dim while the clipboard is empty (0x101a88b0). Teardown 0x101a82d0 frees it: Copy does not persist and does not survive closing the list.
 Delete (0x101a8c60) resets the record to "Set%03d" + all Keep.
 Use Current (0x101a8b90): all 16 slots -> Remove (02), then each worn slot -> Item with its bag, index and item id. Confirmed:
 empty worn slots stay 02. Name unchanged.
WRITES. The page buffer holds the current page (20 records). The whole page (header + 0x640) is rewritten on: page change
 (0x101a87b0 next / 0x101a8800 previous) and on the list cancel key (0x101a8480 code 6). The dirty test 0x101aa060 always
 returns true, so the current page is written even with no change. Only the current page is written. Teardown (0x101a82d0)
 does not write; no logout write found. Edits in Edit/rename/Paste/Delete/Use Current only change memory until then.
EQUIP (0x101a90c0, row 7). Ignored within 900 clock ticks of the last Equip (0x101a9080). Resolve (0x101a8f00): if bag/index no
 longer hold the item id, search that bag, then bags 0,8,10..16 for an unused copy; if none, chat message 0x113 (item id) and the
 slot becomes Keep. Sends c2s 0x051 (0x100e5560), size 0x48: +4 u8 count (<=16), entries from +8, 4 bytes each:
 {u8 container index, u8 equip slot, u8 bag, u8 pad}. Keep slots omitted; Remove -> index 0, bag 0. Then chat line string 0xc/0x15d with set number.
STYLE LOCK (0x101a93c0, row 8). If less than 9000 ticks since the last lockstyle (0x101a92d0), shows message 0x22 and sends nothing.
 Uses stored entries without resolve, only slots main, sub, head, body, hands, legs, feet, range, ammo (0x101a9370).
 Sends c2s 0x053 (0x100e55d0), size 0x88: +4 u8 count, +5 u8 mode = 3, +6 bit0 = 1, entries from +8, 8 bytes each:
 {u8 index, u8 equip slot, u8 bag, u8 pad, u16 item id, u16 pad}; Remove -> index 0, bag 0, item 0. Sets lockstyle state 0xbf=1
 and prints string 0xc/0x1c8 with set number. (Same packet with count 0 for /lockstyle modes: 0x100e5660.)
KULUU DIFFERENCES: no es*.dat read/write, no 0x051/0x053 set send, no Copy/Paste clipboard, no Use Current -> needs-fix.
 Name limit 15 vs observed 10 -> undecided until a live 11-15 char rename trial.
```
