# PlayOnline content list (cmd 1 sub 3) and messages (cmd 3): check in build 73b1864b

Serves `kuluu-next-7m8.27.23`, `.24`, `.25` and `.26`.
This record is a static reading. It does not match any scorecard row.
It corrects `playonline-content-id-list-implement-5f9d-w39-20261228.md` (reply form) and the side finding in `playonline-message-wire-form-implement-ae58-w7-20270102.md`.

## Builds

| | Newer | Older |
| --- | --- | --- |
| SHA-256 | `73b1864bf522d3aa6ec28e9f4bb226fcee956f7f4848a238c9c2d756dc703b06` | `f5af5837ffefaf205ae92eea9ed3187f030b76c7240ff90a7bd367b5e6067f15` |
| File version | 1.18.12 | 1.18.00 |
| PE timestamp (UTC) | 2011-08-19 12:37:43 | 2007-02-06 07:49:42 |

Each `.text` was decompressed without execution. No binary was run and no traffic was sent.
"Same code" below means equal instructions after absolute addresses are masked. Jump tables were not compared as code.

## Verdicts

| Claim | Verdict | Evidence in 73b1864b |
| --- | --- | --- |
| The content list checksum covers the preamble | Refuted as a check; the client compares no checksum | `0x10022260`, below |
| Kuluu's present check (records only, 4-byte trailer) is right | Refuted | same |
| The 0x68-byte wire record differs from the slot 177 record | Confirmed | `0x10022467` to `0x100226d6` |
| Cmd 1 sub 3 is the same in both builds | Confirmed, same code | old `0x100217a0` |
| Cmd 3 sub 3 is the same in both builds | Confirmed, same code | `0x100276e0`; old `0x10026ac0` |
| Cmd 3 sub 2 is the same in both builds | Confirmed, same code | `0x100271b0`; old `0x10026590` |
| Cmd 3 sub 0 is the same in both builds | Confirmed for the wire form; code differs | `0x10026150`; old `0x10025620` |
| The cmd 3 list checksum covers preamble and records | Confirmed | `0x10027a3a` with `0x1001f800` |

## Content list reply

The job has 9 states, dispatched by the table at `0x100227a4`.

1. State 4 reads 8 bytes. The record count is byte 0. Bytes 1 to 7 are not read.
2. State 5 (`0x100223fc`) reads records. It reads 0x7b8 bytes (19 records) while more than 0x800 bytes remain, then the rest.
3. State 6 stores the records, then returns to state 5.
4. With no records left, state 5 goes to state 8, which ends the job with success.

- The shared reader `0x1001f800` adds the preamble and the records to a running sum. Both calls pass a final flag of 0, so nothing compares it.
- State 7 (`0x100226f2`) would read a 4-byte trailer. No state leads to it. Its reader `0x1001fad0` also sets the sum to 0 before the compare.
- So the client never reads a trailer. Whether the service sends one is **unknown**. The client closes the connection in both cases.
- Kuluu must not wait for a trailer and must not check one. A wait can fail a good reply.
- The client has no limit of 64 on the count. It skips a record whose index is 0x40 or more.

### Wire record, 0x68 bytes

| Wire offset | Field | Slot 177 table field |
| --- | --- | --- |
| +0x00 u8 | content table index; the array order has no meaning | record number; also sets the valid bit |
| +0x01 u8 | unknown | +0x10 bits 0..7 |
| +0x04 u8 | bit 0: registered to a handle | +0x10 bit 15 |
| +0x05 u8 | handle index | +0x10 bits 16..21; its low 3 bits also go to bits 22..24 |
| +0x06 u8 | position among the 8 characters of the handle | handle record byte +0x20 + position, set to used and the table index |
| +0x08 u16 | content type, 1 is FFXI | +0x02 |
| +0x0a, +0x0b u8 | used only for type 4 and higher; unknown | +0x10 bits 26..33 and 34..41 |
| +0x0c u32 | packed character ID | +0x04 |
| +0x10 u32 | content ID | +0x08 |
| +0x14 u32 | must be 0 for a character match | +0x0c |
| +0x18 char[16] | name, at most 15 bytes | +0x18 |
| +0x28 char[64] | text, at most 63 bytes; meaning unknown | +0x28 |

Bytes +0x02, +0x03 and +0x07 are not read.
The handle link is written only when +0x04 is not 0 and +0x05 is less than 0x40.

### Third defect: the character position

Kuluu sends the record index as the character position (`content_links` in `kuluu-session/src/pol_inhouse.rs`).
The value must be the position 0..7 among the characters of the handle, which is wire +0x06.
`docs/pol-stub-handle-research-20261202.md` gives the same table: slot 173 +0x20 holds 8 bytes, each with a used bit and a content table index.

### Refusal

State 0 clears all valid, registered and handle-link bits before the connection opens. So a refusal leaves the Viewer's own tables empty.
Kuluu keeps its old links by the Bead's acceptance. This record does not change that decision.

## Messages

- List: count is a u32. The final call reads 4 bytes with the final flag set, so the sum over the preamble and all records is compared.
- Read: the newer build reads the payload in a tighter loop and refuses a header name shorter than 96 characters. Offsets, lengths, byte order and checksum are equal.
- Delete: declared length 0x198. Status 0x7e (-5326) is also success there.
- The header name codec is the same code in both builds (`0x1001bdd0`).
