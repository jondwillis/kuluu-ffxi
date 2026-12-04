# Run sheet: Ballista Scout and Sprint refusal messages 7389/7390 (bundle kuluu-next-ak76)

Author: survey-a0a0-w51, 2026-12-04. Label: `synthetic provider (not LSB-produced behaviour)`.
Gap: "Ballista: Scout and Sprint refusal messages 7389/7390 from a Petra-held server decision" (`kuluu-next-f6s0.27.2.2`).
The server answer is injected, because the lock image has no Conflict handler. Fixtures `zone-msg-ballista-104-7389` and `zone-msg-ballista-104-7390`.
Base: [c2s run sheet](lock-bundle-ak76-c2s-runsheet-20261204.md), [w10 observations](lock-bundle-ak76-c2s-paired-observations-20261204-w10.json).

| Step | Input (reference, then Kuluu) | Record |
| --- | --- | --- |
| R0 | `!zone 104`, `!setallegiance 3`, `/sprint` | chat line or none, c2s 0x01A |
| R1 | `!inject synthetic/zone-msg-ballista-104-7389.bin` | line text, colour, channel |
| R2 | `/scout`, then `!inject synthetic/zone-msg-ballista-104-7390.bin` | line text, colour, channel |
| R3 | `!setallegiance 0` | cleanup |

Pairs `kuluu-next-f6s0.27.2.2`. GM lines 2 s apart, all under 130 bytes.
