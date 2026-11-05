# Fishing input observations

## Provenance

These observations cover the local trial server image `3177d4f6aeff` and Cleanup, character 3 on account 1001.
Native runtime source is `9805271`; its executable SHA256 is `5ed1c464224bb5619bae61acc2c6008f703dfc8cba44fc9fb40901b771d7592f`.
The reference pin is `feca21f0ad3393a44d6b87f328949f805cecd60e`.
Its executable SHA256 is `f864fbad908dc802aaafe1e501cce6a03b2ea14c912572684037002520606434`.
The game DLL SHA256 is `f2245d1c9d06e02c36624942483913f5120c0d40777fc1bb8703c6f4bda823e4`.
The reference used the muted baseline profile, retail DATs, empty overrides, and 1280x720 output.
All 36 effective graphics getters matched the preceding verified baseline; the chat log recorded only the control addon loading.
Native used muted 1280x720 logical output, UI scale 1, and private Low graphics settings.

The native state machine follows secondary `research/xim` implementation history.
That source does not establish behavior of the pinned executable.
No runtime fishing policy changed during these observations.

## Server setup

The original startup setting was `map.FISHING_ENABLE=false`.
A GM Lua assignment returned `true`, but a real cast still reported that fishing was disabled.
The assignment was reverted with affirmative readback before the probe exited.
This result does not establish why the effective gate stayed disabled.

The map binary names the same settings key and exposes a `reload_settings` console command.
Its container has no attached standard input, so that console channel was unavailable.
With all accounts offline, a guarded scope temporarily enabled the startup setting and restarted only the map service.
A real native cast then received the server's cast confirmation and a bite.
After both clients exited, the scope restored the original file byte-for-byte and restarted map again.
No other service, shared time setting, game asset, or client graphics setting changed.

The original startup-file SHA256 is `15dac1ab611a86fadc22edc2f0b3c3b36491e0ee4d9fd8c61ce153b84542025b`.
The restored restart occurred at `2026-11-05T04:38:26.335746086Z`.
Scope evidence is in `artifacts/input-acceptance-20261105/fishing/startup-setting/provenance.json`.

## Native input and cleanup

The temporary fixture supplied willow rod 17391 and twelve little worms 17396.
GM positioning placed Cleanup at Ailbeche, entity 17723401, in Northern San d'Oria.
The retained target was Ailbeche.
The host agent submitted Fish; subsequent mini-game inputs used physical key-drive events.
This opening route does not establish reference command-path parity.

The first cast timed out without input after the observer watched the wrong event name.
It supplies cast, bite, and timeout evidence only.
The second cast received a real bite after a thirteen-second server delay.
During phase 1, Enter started the native prompts, Right reduced fish HP from 2185 to 1705, and Escape gave up.
The server reported line retrieval; fishing phase cleared, the HUD disappeared, Ailbeche remained selected, and the root menu reopened.
A third real phase-1 cast was interrupted by an explicit-zone GM position command.
Actual zone transitions from unknown to 231 cleared fishing and its HUD; the root menu remained usable.
These checks establish current native input ownership and cleanup, without asserting reference controls or numerical fish-health fidelity.

Native evidence is in `artifacts/input-acceptance-20261105/fishing/startup-native/validation.json`.

## Reference limits

The sequential reference trial began with byte-identical tracked pose, inventory, equipment, look, and health snapshots.
The NPC-overlap position and nearby fountain attempts returned “You cannot fish here.”
No reference cast, bite, target-retention contract, or manual fishing control was established.
A rejected location is a setup result; it does not prove a port translation defect.
Reference controls, presentation, timing, and packet parity remain open until a valid shore fixture is observed.

Reference evidence is in `artifacts/input-acceptance-20261105/fishing/startup-reference/observable-spec.json`.
Both clients exited normally and restored their tracked inventory, equipment, look, health, GM level, and pose exactly.
The shared startup setting and map service were restored after all accounts were offline.
