# Kamihr Drifts synmob 2814 and 2815 paired check, implement-e757-w20, 2026-12-20

Local slot 0 (synthetic provider synmob, not LSB behaviour). Reference pin 4cb22de1 baseline; Kuluu build main 57f863614.
Three paired captures per model over about 12 s of idle and melee (both characters ran !synmob, two Synmobs spawned).
Model 2814: ice crystal cluster draws in both clients in every capture. Model 2815: large white snow mound draws in both, similar proportion.
Frames: artifacts/implement-e757-w20/m2814_{ref,kuluu}.png, m2815_{ref,kuluu}.png. Rows model, idle and melee set to matched.
The bug no longer reproduces on current main (fixed earlier, cause not bisected).
