# Lobby login bytes

This record compares the view-socket login packets of the reference and Kuluu.
It covers the 0x26 lobby login and the 0x07 character select.
Kuluu owners: `kuluu-session/src/lobby_client.rs`, `kuluu-session/src/lobby_wire.rs` and `ffxi-pol/src/authcode.rs`.

## Evidence identity

- Reference: pin `4cb22de`, root `build/reference-november`, game `30261102_0`.
- Launch: `scripts/run-reference.py` baseline profile with `FFXI_NET_TRACE=2`.
- Scenario: LandSandBoat trial server, account `jwref1102`, character Shadecheck, one login to Bibiki Bay. Date: 2026-11-14.
- Kuluu: `build_lobby_login` and `build_view_select`. The 0x07 section describes the current code.
- The trace held sign-in hashes. It was deleted after the comparison; only byte ranges are recorded here.

## 0x26 lobby login (0x98 bytes)

| Range | Field | Reference | Kuluu | Policy |
| --- | --- | --- | --- | --- |
| 0x00..0x0C | size, `IXFF`, command | 0x98, `IXFF`, 0x26 | same | match |
| 0x0C..0x1C | session hash | session value | session value | match |
| 0x1C..0x2C | account name | zero | zero | match |
| 0x2C..0x34 | client code | 05, then zero | same | match |
| 0x34..0x68 | auth code, meaningful part | zero on LandSandBoat | zero on LandSandBoat | match |
| 0x68..0x74 | auth code tail | 12 stale stack bytes: `09 00 00 00` and two image addresses | zero | keep zero |
| 0x74..0x83 | version string | `30261102_0`, then zero | same | match |
| 0x83 | last version byte | 0xFF, never written by the game | zero | keep zero |
| 0x84..0x88 | expansion code | 0x0FFF | 0x0FFF for this install | match |
| 0x88..0x98 | trailing field | zero | zero | match |

The two differing ranges hold memory that the game does not write.
The tail addresses are guest image layout. Kuluu does not reproduce them, as AGENTS.md asks.
Kuluu uses the same zero tail in the 0x07 checksum input, so its packets are self-consistent.

## 0x07 character select

| Mode | Reference | Kuluu |
| --- | --- | --- |
| PlayOnline | not observed | 0x58 bytes: name at 0x24, passwd at 0x34, index 3 at 0x44, checksum at 0x48 |
| LandSandBoat | 0x58 bytes with the same fields | the same 0x58-byte form (`kuluu-next-g7j8.17`) |

On LandSandBoat the form and field rules match.
The checksum bytes differ by policy: the reference hashes its stale tail, and Kuluu hashes a zero tail.
The md5key value can differ, because Kuluu does not send 0x1F.
Kuluu uses a file sum of zero when no install provides `FFXiMain.dll`.

Kuluu fills the LandSandBoat passwd in 0x07 and 0x24, as the reference was observed to do.
It leaves that field zero in 0x14, 0x21, 0x22 and 0x28, which were not observed.

### LandSandBoat field contents (observed 2026-12-24)

Evidence: pin `4cb22de`, game `30261102_0`, baseline profile, `FFXI_NET_TRACE=2`, account `sv8ref1128`.
Two logins selected Lobbyrone and then Lobbyrtwo. The traces held sign-in hashes and were deleted.

| Range | Field | Observed rule | Changes with |
| --- | --- | --- | --- |
| 0x00..0x0C | size, `IXFF`, command | 0x58, `IXFF`, 0x07 | nothing |
| 0x0C..0x1C | session hash | equals the 0x26 value; not an MD5 of the packet | session |
| 0x1C..0x20 | content id | selected character | character |
| 0x20..0x24 | world character id | equal to the content id for these low ids | character |
| 0x24..0x34 | name | character name, zero padded | character |
| 0x34..0x44 | passwd | MD5 of (MD5(session hash), md5key as u32 LE) | session |
| 0x44..0x48 | checksum index | 3 | nothing |
| 0x48..0x58 | checksum | MD5 of (authCode, passwd, index, file sum, content id) | session and character |

The checksum inputs are:

- authCode: the 64 bytes at 0x34..0x74 of the same client's 0x26, including the stale tail.
- passwd: the 16 bytes at 0x34 of this packet.
- index and file sum: u32 LE. The file sum is `ffximain_file_sum` of the install.
- content id: u32 LE.

The md5key is the 0x05 reply word at 0x1C, plus 1.
Each sent packet that carries a passwd adds 1, after its passwd is computed.
Each 0x03, 0x0B, 0x20 or 0x23 reply also adds 1.
The observed order was 0x1F, 0x20 reply, 0x24, 0x23 reply, 0x07.
So the 0x07 used the reply word plus 5.
The 0x1F and 0x24 packets carried passwd at 0x1C by the same rule.

This is the PlayOnline rule with MD5(session hash) as the PlayOnline passwd.
The header identifier stays the session hash, as in every LandSandBoat packet.
An offline Python copy of the rule reproduced passwd and checksum in both logins.
A checksum with a zero authCode did not match the reference, because of its stale tail.
Kuluu sends a zero tail, so its authCode is 64 zero bytes.
The `a_landsandboat_select_is_the_long_form` unit test fixes the Kuluu layout.

The PlayOnline checksum hashes the install's FFXiMain.dll file sum (`kuluu-next-g7j8.10`).

## Limits

LandSandBoat ignores the stale ranges, the passwd and the checksum, so a successful trial login proves nothing about them.
A retail server might check them. Retail login is a goal, not a verified capability.
If retail checks the stale bytes, decide a plausible fixed value in a new Bead; do not copy guest addresses.
