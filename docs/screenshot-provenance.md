# Screenshot frame receipts

Set `KULUU_SCREENSHOT_PROVENANCE=1` for screenshot timing verification.
Capture through the existing screenshot command with a new PNG output path each time.
The capture facilities plugin remains the sole camera retargeting and UI pinning owner.
This optional host capability has no original-client counterpart.
Ordinary screenshots retain their existing path when the gate is absent.
Frame-sequence capture is separate and does not gain these receipts.

Each successful image receives a sibling `<image-path>.capture.json` receipt.
The receipt appears after image publication and byte verification.
It contains the capture ID, screenshot entity, dimensions, encoded byte count, SHA-256, and source clocks.
Capture IDs are unique within the process and never wrap.
Existing output files are rejected.
Gated capture supports 8-bit RGBA and BGRA targets with PNG output.
It discards alpha exactly like Bevy's SDR screenshot writer.
Floating-point targets and other output formats fail without publishing an image or receipt.
HDR output parity is outside this capability.

`source.frame` is the main world's `FrameCount` when Bevy accepts the screenshot during extraction.
The source also records virtual simulation seconds, real elapsed seconds, and the extraction's Unix timestamp.
`real_clock_update_unix_seconds` maps the real clock's last update to host wall time.
It is a clock sampling time, not an action timestamp.
Wall-clock adjustments can affect Unix timestamp comparisons; retain the elapsed clocks and frame identity.

Bevy 0.20 inserts `Capturing` during `extract_screenshots`, after rejecting duplicate normalized targets.
The component observer executes when that system applies its main-world commands.
The observer records the accepted entity's current source frame and clocks.
Bevy prepares a fresh screenshot attachment for that extraction, then copies its rendered pixels for asynchronous readback.
The completion observer joins the returned image to the same entity.

Admission, extraction, readback observation, and image publication are separate stages.
Readback observation is the main world's completion callback time, not the GPU completion time.
Image encoding and publication run on the existing async compute pool, outside the simulation schedule.
The admission permit stays with that task until completion or failure, including after screenshot entity cleanup.
`image_publication_unix_seconds` records successful image verification before receipt publication; it is not a receipt timestamp.
GPU presentation time remains unknown and is serialized as `null`.
A receipt does not establish visual correctness; inspect the image and compare the required scenario.

At most eight gated captures may await readback or publication.
Further admissions are rejected with a diagnostic warning.
Bevy drops duplicate targets within one extraction; those entities produce no receipt and release their admission budget.
Requests without readback expire after ten seconds and release their budget.
Image conversion or publication failures produce no completion receipt.
A published image can remain without a receipt if metadata publication fails.
Missing source-clock resources also prevent a completion receipt.

Capture files must reside on a filesystem supporting hard links.
Atomic links publish complete files without replacing existing output names.
These receipts describe completed writes, not power-loss durability.

For dense occluded-window captures, also set `KULUU_SCREENSHOT_BURST=1`.
Both gates are required; visible-window screenshots keep their window target.
The first request still prepares the image target before capture.
Subsequent requests reuse that target, permitting accepted screenshots in consecutive extractions.
The existing eight-capture admission limit and duplicate-target rejection still apply.
Request frequency and rendering load can still leave gaps; verify each receipt's source frame.

The camera and implicit UI target stay pinned for 200 milliseconds after the last offscreen request.
The next update after that deadline restores their original targets.
Visibility, window replacement, size or scale changes, and lost cameras end the hold immediately on the next update.
An independently replaced camera target is preserved instead of overwritten during restoration.
Existing explicit UI camera markers remain unchanged.
This hold uses host monotonic time, so paused simulation time cannot extend it.
A stalled application cannot restore targets until its update schedule runs again.

A bounded burst can still saturate after readback while all eight publication tasks remain pending.
Observed publication delays do not distinguish task queueing, PNG encoding, and filesystem work.
CPU encoding uses the async compute pool rather than the background I/O pool.
Global effects, action DATs, and actor model preparation also use async compute tasks.
Pool separation alone therefore does not prove unaffected asset readiness or sustained capture cadence.
Check asset readiness, image receipts, and source-frame gaps in the same rendered trial.
