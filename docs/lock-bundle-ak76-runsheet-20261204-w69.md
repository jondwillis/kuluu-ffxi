# Run sheet: unscored ak76 members, header icon T7 self (bauw), 7F 93 string, Brenner 7472 (bundle kuluu-next-ak76)

Author: survey-a0a0-w69, 2026-12-04. Label `synthetic provider (not LSB-produced behaviour)`. Not run: the worker stopped on an API spend limit before any lease or lock.
Base: [w59 runsheet](lock-bundle-ak76-plate-bi-runsheet-20261204-w59.md), [gap 731 runsheet](gap-731-header-icon-runsheet-20261203.md).

## Status of the preferred members

| Bead | Gap | State |
| --- | --- | --- |
| `kuluu-next-yxn4.73` | 682, 793 | scored 2026-12-02: empty-string comma and the 0x02A string argument rows exist. No unscored leg. |
| `kuluu-next-f6s0.27.12.1` | 409, 410, 790, 791 | scored 2026-12-02. No open gap. Brenner 7472 name row is already in `instances`. |
| `kuluu-next-bauw` | T7 self of gap 731 (header icon) | UNSCORED. No census gap carries it. Fixture `header-icon-0x037-self-t7` encodes (96 bytes). Run first. |
| `kuluu-next-ak76.1` | 895 | V1 to V5 scored; rules B and C, empty DAT name and 17 to 24 byte names have no fixtures. |
| `kuluu-next-ucg3.19.3` | 897 | needs `scripts/fault_proxy.py` and a client relaunch. Not screenshot-only. |

## Steps (one hold, reference first, then Kuluu; GM lines 2 s apart, under 130 bytes)

| Step | Input | Record |
| --- | --- | --- |
| P0 | `lock acquire --ttl 90m`, `lease.py acquire --pool pair`, ports; launch both on a Mog House or zone 234 | server, slot, host, PIDs |
| T7a | `!exec player:setNewPlayer(true)`; select self with Tab or the id; crop target header | header glyph (new adventurer `?`) |
| T7b | `python3 scripts/synthetic_provider.py render header-icon-0x037-self-t7 --base capture --set 0x24:u32=<ServerId>`; `!inject synthetic/header-icon-0x037-self-t7.bin`; screenshot at 0.6 s or later | header glyph with GM-hide plus new bits |
| T7c | `!exec player:setNewPlayer(false)`, next real 0x037 restores | cleanup |
| D1 | zone 101, `!inject synthetic/zone-msg-dialog-7f93-string-101-11011.bin` | line text (re-pair only if the w34 rows need it) |

Rows to write through `scripts/scorecard_store.py` after the run: `hud: Target window header icon with GM-hide and new-adventurer bits on self (synthetic provider)`. Each differing row gets `needs-fix` plus a Bead.
Cleanup: `!setallegiance 1`, `setNewPlayer` restored, lock release, leases release.
