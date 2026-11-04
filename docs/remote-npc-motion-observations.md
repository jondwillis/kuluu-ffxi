# Remote NPC motion observations

## Captured scenario

The subject was Zon-Fobun, entity 17739841, following its existing Bastok Markets patrol.
Readability observed the reference at a fixed position, with no movement input.
The trial used the baseline launcher profile, retail assets, empty overrides, and muted audio.
Effective graphics settings and fresh renders were recorded before sampling.

The reference pin was `feca21f0ad3393a44d6b87f328949f805cecd60e`.
Its executable retained the previously recorded local audio adapters; the source pin alone does not identify that executable.
Native observations used committed source `da63f3de1305814d8ce4626a585f01e5cc5f8e89`.
Complete executable hashes, settings, diagnostic sources, and captures remain under `artifacts/first-person-pose-20261103/`.

## Observable behavior

`npc-patrol-motion-reference-v4` contains 1,800 frame samples over 63.285 seconds and 81 incoming NPC packets.
Sampling required the expected entity identity and player status zero on every frame.
A passive callback timestamped only the subject's packets and was removed before shutdown.
No skeleton matrices were read.

The subject repeatedly entered walking and idle motion families.
No idle run shorter than one second appeared between complete walking runs in this capture.
This observation does not specify behavior under every possible packet delay.

`npc-patrol-native-v4` records native motion choices and arrival budgets using existing diagnostics.
One resumed movement update arrived after 0.729 seconds, exceeding the initial 0.5-second arrival budget.
Native selected idle for approximately 0.244 seconds before returning to walking.
Other short interruptions occurred after smaller budget overruns.

## Packet replay diagnostic

An independent headless driver replayed the reference's captured packets through the existing native prediction system.
It used reference sample times and callback frame indices, preserving packet order.
The driver seeded the initial position from the first reference sample.

Native prediction became stationary during two intervals where every captured reference motion track remained `wlk0`.
Those intervals spanned approximately 0.416 and 0.206 seconds.
Reference positions continued changing during both intervals.
This establishes a concrete comparison case for the existing arrival policy.

The replay is diagnostic evidence, not completed movement acceptance.
Callback ordering, initialization history, and public entity position versus rendered actor position still require explicit validation.
Transition comparisons must inspect every live motion track; the first track can remain idle while an incoming walk track gains weight.
The reference JSON bridge also rounds large absolute timestamps; subtracting the capture origin preserves useful timestamp precision.

## Implementation boundary

The existing arrival policy lives in `combat_stance::EntityPrediction` and `predict_entities_system`.
`EntityMotion` publishes its moving state to the actor animation coordinator.
`ViewerCorePlugin` currently registers these systems centrally.
The NPC motion-family loader is separate from this arrival policy.

No runtime correction follows from these observations yet.
Further research must establish the reference's arrival and stop rules before selecting a replacement policy.
Keep transform prediction, movement semantics, and pose selection under explicit plugin ownership, with ordered stages and zone cleanup.

Both clients exited normally, and their original test positions were restored.
The native trial used a process-local inert controller mapping after unexpected input invalidated an earlier trial.
These captures do not establish controller mapping or hotplug correctness.
