# Lobby login bytes

This record compares the view-socket login packets of the reference and Kuluu.
It covers the 0x26 lobby login and the 0x07 character select.
Kuluu owners: `kuluu-session/src/lobby_client.rs`, `kuluu-session/src/lobby_wire.rs` and `ffxi-pol/src/authcode.rs`.

## Evidence identity

- Reference: pin `4cb22de`, root `build/reference-november`, game `30261102_0`.
- Launch: `scripts/run-reference.py` baseline profile with `FFXI_NET_TRACE=2`.
- Scenario: LandSandBoat trial server, account `jwref1102`, character Shadecheck, one login to Bibiki Bay. Date: 2026-11-14.
- Kuluu: `build_lobby_login` and `build_view_select` at the commit that adds this record.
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
| PlayOnline | not observed in this session | 0x58 bytes: name at 0x24, passwd at 0x34, index 3 at 0x44, checksum at 0x48 |
| LandSandBoat | 0x58 bytes with the same fields | 0x44 bytes: no passwd, index or checksum |

The LandSandBoat difference is open in `kuluu-next-g7j8.17`.
The PlayOnline checksum hashes the install's FFXiMain.dll file sum (`kuluu-next-g7j8.10`).

## Limits

LandSandBoat ignores the stale ranges, the passwd and the checksum, so a successful trial login proves nothing about them.
A retail server might check them. Retail login is a goal, not a verified capability.
If retail checks the stale bytes, decide a plausible fixed value in a new Bead; do not copy guest addresses.
