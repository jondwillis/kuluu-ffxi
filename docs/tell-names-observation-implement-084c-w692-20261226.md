# Recent Tell names: reference observation

Bead `kuluu-next-0u71g`. It extends the static record `docs/auction-sort-and-tell-name-files-implement-084c-w680-20261226.md`.

- Reference pin `4cb22de1a9997df324e0b25e77bd2eda1dac0ef2`, game `30261102_0`, baseline profile, Standard keys, shared server.
- Character Surveyfivr (id 17), Zeruhn Mines. Headless Kuluu partners Surveyfivn and Trialbk were online.
- A `--user-dir` folder kept USER across three relaunches.
- Evidence: `artifacts/implement-084c-w692/` (row crops `sp sw sx sy se g1 g2 t1 st`, and the written `acq.dat`). Not in Git.

## Chat mode window

| Rule | Observed |
| --- | --- |
| Open | The command menu (confirm on a target, or with no target), then right on the Chat row. The main menu has no Chat row. |
| Step | Right, on the Tell row, steps forward. It wraps. There is no backward step: left closes the chat mode window. |
| Order | Name of the current Tell mode (green), current target (yellow, seen with self), then the list, newest first (white). An absent item is skipped. |
| First shown | The Tell mode name, else the target, else the newest list name. |
| Duplicates | The Tell mode name also appears again at its list place. |
| Reopen | The row starts at the first item each time. In Tell mode, the window opens with the Tell row selected. |

## The list

| Rule | Observed |
| --- | --- |
| Refused Tell | `/tell Nosuchname x` to an offline name is in the list. The send puts it there, not the reply. |
| Repeat | A repeated name moves to the front, without a duplicate. `surveyfivn` matched `Surveyfivn`. |
| Case | The first letter is capitalized (`trialzk` shows and is stored as `Trialzk`). |
| Length | 15 letters are accepted and kept. 16 or more give `...A command error occurred.` and add nothing. |
| Count | 8 names. The ninth distinct name drops the oldest. |

## Tell mode

- Confirm on the Tell row sets the default chat mode to Tell with the shown name.
  It opens the input line with a `Tell` tab and an empty field. No `/tell Name` prefix is put in the field.
- Enter sends the text to that name (`>>Surveyfivn : hello`).
- A typed `/tell` does not change the default chat mode.
- After a zone change (`!pos` reload of the same zone) the green name was gone from the row. The log frame still read `Tell`.
  A walk through a zone line was not tried.
- After a relogin the mode was `Say`.

## USER/<id in hex>/acq.dat

- No file exists before the first write. Eight Tells did not change it on disk.
- It was written at the zone change and again at `/logout`.
- 152 bytes: `u32` 1, 4 tag bytes, MD5 of the last 128 bytes, then 8 records of 16 bytes.
- A record is a NUL-terminated plain ASCII name, newest first. Unused records are zero.
  Bytes after the NUL can hold remains of an older name. Read to the first NUL only.
- Tag: `df a2 a3 42` here. A file with the tag changed to `5b 84 a8 c4` loaded.
- A file with one payload byte changed (stale MD5) gave an empty list.
- After a relogin the row stepped through the same 8 names in the same order.

The static record gave 0x80 bytes. That is the payload; the file has a 24-byte header like the macro files.

## Implementation

- Owner: one per-character list, fed by each `/tell` that Kuluu sends. The server reply does not remove a name.
- Add when the command sends. Compare names without case. Capitalize the first letter. Keep 8.
- Reject a name longer than 15 letters at the command, with the command error.
- Read at world entry. Write at zone change and logout. Clear on character change.
- File: the 152-byte layout above. Write the tag that `kuluu/src/macro_store.rs` uses. Require version 1, size and MD5 to load.
- Tell row: right steps and wraps; left closes the window. Confirm starts Tell mode and opens an empty input line.

## Tests

- Order, move to front without case, capital first letter, ninth name, 15 and 16 letters.
- Store: 152 bytes, header, round trip, bytes after NUL ignored, bad MD5, wrong size, other tag accepted, character change.
- Row: mode name, target and list order; each item absent; wrap; duplicate mode name kept.
- Paired: after Tells to two names, both rows step the same, and again after a relogin.
