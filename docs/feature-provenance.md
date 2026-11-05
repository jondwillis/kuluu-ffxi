# Feature provenance

Record feature origin separately from observed behavior, current implementation ownership, and profile selection.
A feature can have multiple contributors or different origins across its parts.

## Origin labels

| Label | Required support |
| --- | --- |
| Original game | Identified original executable or assets establish the specific behavior and scope. |
| Reference port | Identified port source or patches establish the addition or modification. |
| Addon | Identified addon source, configuration, or documentation establishes its contribution. Name the addon. |
| Native Kuluu | Native registration and implementation establish the capability. Record imported-source attribution separately. |
| Server setup | Identified server handler or fixture establishes the setup capability. |
| Unknown | Available evidence does not establish origin. Record competing explanations without selecting one. |

Do not infer original-game origin from a working command, familiar spelling, screenshot, baseline profile, or shared server result.
An executable observation establishes behavior in that identified environment.
An original-binary routine establishes its scoped behavior, rather than the complete feature's history or earliest origin.
Source reuse, licenses, and distribution rights require separate review.

## Evidence record

Record these fields in the affected Bead before making a provenance-dependent implementation decision:

- Feature and precise claim, including command prefix or UI path.
- Origin label, supporting evidence, and unresolved alternatives.
- Reference/game identities, local patches, effective settings, addons, fonts, and overlays where applicable.
- Scenario, ordered inputs, observed outputs, and excluded branches.
- Current implementation owner and baseline or enhancement selection.
- Required verification and the limits of the resulting claim.

Use the [reference evidence gate](../.agents/skills/reference-client/SKILL.md#before-changing-client-behavior) for behavior changes.
Use existing cohort Beads under `kuluu-next-dwfc` for unresolved historical claims.
Preserve attribution and immutable evidence when correcting an unsupported claim.

## Current examples

| Claim | Supported conclusion | Unresolved conclusion |
| --- | --- | --- |
| Native `//fps` changes frame pacing | A Kuluu development command selects `FramepaceSettings`. | Whether `/fps` exists in an original client, reference-port addition, Windower, or Ashita requires separate evidence. |
| A feature appears in a baseline reference capture | The identified reference configuration displays it in the recorded scenario. | Original-game origin and unaffected behavior in other scenarios remain unproven. |
| A server command prepares a trial fixture | The identified server supports that setup operation. | Client command support and original-game provenance remain separate questions. |

The native `fps` registration uses `CommandSet::Dev` in
[slash_commands.rs](../kuluu/src/view_native/slash_commands.rs).
Its `SetTargetFps` effect updates the limiter in
[slash_apply.rs](../kuluu/src/view_native/text_input/slash_apply.rs).
[The motion observations](remote-npc-motion-observations.md#verification-controls-and-provenance) record the accepted native prefix and evidence limits.

The reference baseline disables known modifications, but retains necessary host and control adapters.
Its label does not establish that every port difference has been eliminated.
Keep original-game provenance unknown until the evidence supports a narrower conclusion.
