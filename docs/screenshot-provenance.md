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
Image encoding and publication run outside the simulation schedule.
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
