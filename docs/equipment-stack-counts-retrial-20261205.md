# Equipment stack counts paired re-trial (kuluu-next-f6s0.22.9, implement-ec11-w29, 2026-12-05)

Identities.
- Reference: pin 4cb22de, game 30261102_0, baseline profile, 1280x720. Executable sha256 34e15b0104e885b7a808c309722ab278ffaebbda85f20050075d99fd5ff09f36. Character Surveythrr (charid 13, WAR99/WHM49).
- Kuluu: main 104537ec (Bead commit e4a24989 included), `kuluu` debug build with `native-window`, sha256 91cc23ebbb51b2b34650f16c180474682f80d92db6ac0a4d2dcf576f6468fd38. The build also held other sessions' uncommitted edits in ffxi-event and kuluu-session (cargo reported "Sources changed during Cargo"). Baseline menu profile, minimal-ui graphics at 15 FPS cap, Standard keyboard. Character Surveythrn (charid 14, WAR30/WHM15; level differs from the reference and is tracked by kuluu-next-xfej).
- Server: shared xi-trial. Pair lease sv3ref1114 and sv3nat1114.

Fixture. Both characters held Troll Gun, Bronze Bullet 96, Judge's Arrow 98 and Little Worm 9. Staging used named `/equip range "Troll Gun"` and `/equip ammo "Bronze Bullet"` on both clients. West Ronfaure `!pos 147 -49.7 116 100`, Forest Funguar 17187262 spawned with `!mobhere` and held with NO_MOVE and Unkillable. Both characters were restored by UPDATE (equipment slots, Bronze Bullet 96, position).

Results.
- Ammo slot count: both clients draw 96 before and 95 after one ranged attack (reference ra1/req, Kuluu keq3). Database quantity agreed (95).
- List counts: both clients show 98 Judge's Arrow, 96 then 95 Bronze Bullet and 9 Little Worm before the stackable rows. Reference list names abbreviate; names are tracked by kuluu-next-ikm2.
- `Equipment changed.`: reference printed it for each of the two `/equip` lines (chat_log mode 121, seq 7 and 8). Kuluu printed it in the chat window after each named `/equip` (chat4_kuluu.png). Kuluu chat mode is not readable (no `chat_log` key-drive query, kuluu-next-j48h), so mode 121 is observed on the reference only.
- Kuluu `/ra` needs the target in front of the character: the server answered "You cannot see the Forest Funguar." until `!mobhere` placed the mob on the facing side.
- No golden recorded: the pair state reader has no Kuluu chat or config query yet.

Artifacts: artifacts/implement-ec11-w29/ (not tracked).

## Log Window tab filtering (kuluu-next-0v2r.1), keys only
- Reference: `f`, Enter on the Chat menu reaches the Log Window row, Enter opens the full-screen log. Tabs in order: Window 1, Say, Tell, Party, Linkshell, Linkshell 2, Assist J, Assist E, Unity, Shout. Window 1 shows every line. After numpad+ the Say tab is selected and shows only the Say lines (the typed GM lines), so each tab filters (fl3_ref, fl4_ref).
- Kuluu: `f`, Enter opens the full-screen log with a text tab strip: Window 1, Say, Tell, Party, Linkshell, Linkshell 2, Assist E, Assist J, Unity, Shout. numpad+ moves the highlight (Say, then Tell) but the log keeps showing every line, including system and combat lines (fl2_kuluu, fl4_kuluu). Assist E and Assist J are in the opposite order to the reference.
- Differences: selected tab does not filter in Kuluu (needs-fix); Assist J and Assist E order (needs-fix); tab chrome (tabbed plates versus a text strip) is presentation inside tolerance.
- Pointer selection stayed unobserved: `pointer_window.py` has no click verb. Event posting is permitted on the MacBook (CGPreflightPostEventAccess true).
