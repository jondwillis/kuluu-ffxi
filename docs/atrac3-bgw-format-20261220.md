# ATRAC3 BGW music streams

Kuluu decodes these streams in `ffxi-audio/src/atrac3/`. This note records the container layout found in the game data.
It also records the identified-binary evidence that confirms the layout.

## Scope

- Game install: the reference baseline game (`reference/baseline.json`, install `30261102_0`).
- 81 music files carry format word 3 at header offset `0x0C`: `sound` 24, `sound4` 23, `sound5` 18, `sound9` 12, `sound6` 4.
- Examples: `music142.bgw` (Besieged), `music143.bgw` (Einherjar chamber), `music178.bgw` (Al Zahbi), all in `sound4`.
- All 81 files have header bytes `0x2E` = 2 and `0x2F` = 0. Their data length is an exact multiple of 384 bytes.

## Header fields (format 3)

| Offset | Size | Meaning | Evidence |
| --- | --- | --- | --- |
| `0x00` | 8 | `BGMStrea` magic | data |
| `0x0C` | u32 | format, 3 = ATRAC3 | data |
| `0x10` | u32 | file size | data |
| `0x14` | u32 | track id | data |
| `0x18` | u32 | samples per channel; equals frame count x 1024 in all 81 files | data |
| `0x1C` | i32 | loop start in samples per channel; -1 means no loop | data, binary |
| `0x20`, `0x24` | u32, u32 | `(a + b) & 0x7FFFFFFF` is the sample rate (44100 in all files) | data |
| `0x24` | u32 | also the descramble seed (below) | data, binary |
| `0x28` | u32 | data offset, 0x30 | data |
| `0x2C` | u8 | per-track volume byte (0x40 to 0x7F) | data |
| `0x2E` | u8 | channel count, 2 | data |
| `0x2F` | u8 | codec mode (below); not an ADPCM block size | binary |

Loop starts: `music142` 215960, `music143` 140028, `music178` 1663.

## Codec mode (header byte `0x2F`)

| Mode | Frame bytes | Bit rate | Stereo coding | Channel unit bytes |
| --- | --- | --- | --- | --- |
| 0 | 384 | 132 kbps | dual mono | 192 |
| 1 | 304 | 105 kbps | dual mono | 152 |
| 2 | 192 | 66 kbps | joint stereo | not split |

Only mode 0 occurs in the install. Kuluu decodes modes 0 and 1 and reports mode 2 as unsupported.

## Frames

- Frames start at byte 48 (`0x30`) and follow each other with no padding.
- Each frame holds 1024 samples per channel at 44100 Hz.
- In dual mono, the first half of the frame is the left channel unit and the second half is the right channel unit.
- After descrambling, each channel unit starts with the 6-bit sound unit id `0x28` (first byte `0xA0` to `0xA3`).
  This was checked on the first frames of `music057`, `music142`, and `music143`.

## Descrambling

Frame bytes are scrambled. XOR each frame as little-endian 32-bit words with a key that restarts at every frame.

```text
seed  = u32 at header offset 0x24
k[0]  = rotate_left_32(seed, 11)
k[n+1] = k[n] + rotate_left_32(k[n], 3)   (wrapping 32-bit add)
word[n] of each frame ^= k[n]
```

The key generator makes 100 words. A 384-byte frame uses the first 96.

Exception found in the data: the last 3 frames of `music069`, `music071` and `music900` are stored unscrambled.
These are the only three tracks with no loop point (`0x1C` = -1).
Their raw units start with id `0x28`, and the descrambled units do not.
The decoder uses the raw frame when that is the case.

## Kuluu live check (2026-12-20)

Kuluu at commit `e139f1280` on the shared server, with `--sound` and master volume 0, logged:

- `!zone 48`: `audio: bgm 178 started (12026880 frames @ 44100Hz 2ch, loop_frame=Some(1663))`
- `!exec player:changeMusic(0,142)`: `audio: bgm 142 started (3630080 frames ..., loop_frame=Some(215960))`
- `!exec player:changeMusic(0,143)`: `audio: bgm 143 started (5852160 frames ..., loop_frame=Some(140028))`

No `decode failed` line was logged. Track 143 started 0.49 s after the 1 s fade-out of the old track ended (debug build).

## Loop and seek

The loop start counts samples on the continuous decoder output timeline.
The binary seeks a format-3 stream to frame `sample / 1024 - 1` and decodes one warm-up frame first.
Kuluu decodes the whole track once and loops the decoded PCM at the loop start sample, so it needs no seek.

## Codec tables checked in the binary

The ATRAC3 decoder follows the codec structure described under Provenance: four QMF bands, gain control, tonal and non-tonal spectral coding, and a 512-point IMDCT per band.
Addresses are virtual addresses in the pinned `FFXiMain.dll` (image base `0x10000000`). Kuluu names are in `ffxi-audio/src/atrac3/`.

| Table | Binary address | Result |
| --- | --- | --- |
| Subband boundaries (33 entries) | `0x10344A30` | matches `SUBBAND_BOUNDS` |
| QMF half window (24 taps) | `0x10343AD0` | ratios match `QMF_HALF` to 1e-7 |
| Gain levels `2^(4 - i)`, 16 entries | `0x103444E8` | matches |
| Gain interpolation step `2^(-n/8)`, 8 entries | `0x10344528` | matches |
| Scale factors `2^((i - 15) / 3)`, 64 f32 | `0x103CC308`; read at `0x102CF40C`, `0x102CF75B`, `0x102D1CC4` | matches `scale_factor` to 2e-8 |
| Codebook descriptors (VLC, CLC), 64 bytes each | `0x10344370` (VLC), `0x103443B0` (CLC); selected at `0x102CF37C`, `0x102CF6E1` | 7 length-table pointers, 7 lookup pointers, 7 shift bytes |
| Spectral VLC code lengths, selectors 1 to 7 | `0x10343E70`, `0x10343E7C`, `0x10343E84`, `0x10343E8C`, `0x10343E98`, `0x10343EA8`, `0x10343EC8` | every code length and code word matches `HUFFMAN_LENGTHS` (canonical codes) |
| Spectral VLC lookup (code to symbol) | `0x10343F08`, `0x10343F28`, `0x10343F30`, `0x10343F40`, `0x10343F60`, `0x10343FA0`, `0x10344020` | peek widths 5, 3, 4, 5, 6, 7, 8 bits |
| Mantissa values per symbol, pre-scaled by `4882.5 * INV_MAX_QUANT` | `0x10344120` (selector 1 pairs, read as `T[s], T[s+1]` at `0x102CF53C`); selectors 2 to 7 by pointer table `0x10344350` (`0x10344148`, `0x1034415C`, `0x10344178`, `0x1034419C`, `0x103441D8`, `0x10344258`) | every code maps to the same value as Kuluu (`PAIR_VLC`, sign-alternating symbols) |
| `INV_MAX_QUANT` | not stored; the value tables above hold `mantissa * 4882.5 / m`, `m` = 1.5, 2.5, 3.5, 4.5, 7.5, 15.5, 31.5 | matches |
| `CLC_BITS` | shift bytes at `0x103443E8` (`32 - 4` for selector 1, `16 - n` otherwise); lookups `0x10343D90` to `0x10343DF0` | matches 4, 3, 3, 4, 4, 5, 6 |
| Constant-length values (`PAIR_CLC`, signed codes) | same lookups; code `0xFF` raises error flag 2 at `0x102CF6BB` | valid codes match; out-of-range codes are errors (fixed in Kuluu: `MAX_MANTISSA`, pair half `0b10`) |
| IMDCT post-twiddle `2cos((2k+1)pi/512)` | column 3 of the 128 x 16-byte table `0x103CB6D0` | matches |
| IMDCT synthesis window | not found as a table in the file; not established | see below |
| Output clipping | `0x10343994` (-32767), `0x10343998` (32767) | matches |

The window search covered every f32 run in the file, forward, reversed and at strides 1 to 8.
It looked for the Kuluu window `a / (a^2 + b^2)`, the analysis window `a`, and two sine windows.
None was found. The x87 IMDCT (`0x102CDC10`; SSE variant `0x102CD650`, selected at `0x102CD45E`) multiplies by all four columns of `0x103CB6D0`.
Columns 1 and 2 hold values near 1e-13 in the file, so that table is probably filled at run time.
The window is then folded into it. No writer was found in the ATRAC3 code range.
Next check: read `0x103CB6D0` to `0x103CBED0` from a running reference after ATRAC3 playback starts, and compare with the Kuluu window and twiddles.

Resolved 2026-12-27: the game's own decoder code, run offline, agrees with Kuluu within 1.5 LSB on 40 s of `music143` and `music178`.
The window and the output scale are therefore confirmed by output. See `docs/atrac3-decode-comparison-survey-b64a-c50-20261227.json`.

## Provenance

Identified binary: the pinned `FFXiMain.dll` recompilation in `reference/xi-on-anything` (evidence only, not copied).

- Key generator at `0x10246A20`; frame XOR at `0x10246A70`.
- Format-3 stream setup at `0x102479F7`; seek at `0x10246EBB`.
- Codec configuration tables at `0x10343850` to `0x10343950` (frame bytes, bit rate, joint-stereo flag).
- ATRAC3 library entry points from `0x102CA000` (create `0x102CA130`, decode `0x102CA1F0`).
- QMF coefficients in `.rdata` at `0x10343AD0`.

### ATRAC3 decoder attribution

No ATRAC3 specification document or decoder source file was opened during this work (2026-12-20).
The decoder was written from the implementer's recalled knowledge of ATRAC3.
That knowledge of the bitstream detail comes from FFmpeg's ATRAC3 decoder (`libavcodec/atrac3.c`, `atrac.c`, `atrac3data.h`), LGPL-2.1-or-later.
Treat these parts as following FFmpeg: the unit syntax (gain control, tonal components, spectrum),
the Huffman code lengths and pair tables, `CLC_BITS`, `INV_MAX_QUANT`, the scale-factor formula,
the IMDCT window, gain compensation, and the QMF band tree.
LGPL-2.1-or-later code may be relicensed under GPL-3.0-or-later, the licence of this repository.

The tables were then checked against the binary (table above). All match except two points.
Constant-length codes outside the mantissa range are errors in the binary; Kuluu now rejects them too.
The IMDCT window is not established from the binary.
The FFmpeg attribution stays for the unit syntax, gain compensation, IMDCT structure and the QMF tree.
