# Original mouse walking-input observations

This contract records conditional execution of identified October original instructions.
It does not establish live walking, rendered fidelity, or a native implementation policy.

## Identity and evidence

- Game build: `30261006_0`.
- Reference pin: `feca21f0ad3393a44d6b87f328949f805cecd60e`.
- Packed `FFXiMain.dll` SHA256: `042884888eea4fadac183e520f2ae9f8c4fa267860e685048e1880efd358e872`.
- Unpacked image SHA256: `e53eb32def76ed80d73629e04bcca7702f026c51cf93b25aedce33de6cc7d2cf`.
- Adapter: `artifacts/mouse-camera-recovery-20261109/mouse-held-original-research/verify_original.py`.
- Results: the same directory's `checks.json` and `execution-private.json`.

The adapter executes original bytes through a bounded instruction interpreter.
Function metadata supplies navigation and boundaries, rather than behavioral authority.
Guest addresses, layouts, instructions, and execution traces remain in ignored evidence.

The frozen run contains 265 vectors and 1,026 distinct executed instructions.
No executed program counter intersects a declared hook, wrapper entry, or generated patch range.
Four instruction mutations fail their checks: third-channel selection, drag threshold, actor channel selection, and UI state admission.

Controlled dependencies include clock deltas, reference choice, UI admission, hit testing, keyboard axes, and the UI recipient boundary.
These controls establish conditional branches; they do not reproduce the complete application environment.
The actor slice produces input vectors without executing world motion, collision, networking, or rendering.

## Observed original input paths

The original window-message dispatcher distinguishes left, right, and middle mouse buttons.
Executed `WM_MBUTTONDOWN` and `WM_MBUTTONUP` routes produce and release the distinct middle held channel.
Balanced middle press and release leave that channel unheld.

Both left/right press orders produce their two channels without producing the middle channel.
The original query callbacks preserve this distinction.
Their source-derived mapping does not establish the held values received during a live trial.

The existing cursor probe exposes an unnamed `object_gate.predicate`.
V3 recorded this predicate as true.
Its UI label and broader lifecycle remain unknown.

With that predicate true, the executed actor slice admits the middle held channel.
Left, right, and their combination do not substitute in this slice.
Both left/right press orders produced zero vectors under the tested reference choices and displacements.

An exclusive middle press can enter the relevant drag candidate immediately.
One tested reference-choice value stores the press position; the other stores the rectangle center.
Neither source value has a qualified Mouse/Cam label here.

## Activation and movement deadzones

Without the alternate predicate, the ordinary left drag candidate admits displacement beyond eight internal units.
Eight horizontal units did not activate it; nine did.
This activation threshold differs from the movement deadzone.

For a 1280×720 rectangle and the tested reference point:

| Internal displacement | Actor input-vector admission |
| --- | --- |
| Horizontal 60 units | Rejected |
| Horizontal 61 units | Accepted |
| Horizontal 80 units | Accepted |
| Vertical 34 units | Rejected |
| Vertical 35 units, either direction | Accepted |

The integrated middle-message producer and actor consumer also passed an 80-unit horizontal drag under both tested reference choices.
Ordinary left-drag activation at nine units still produced zero movement axes.
Its tested movement axes became nonzero at 61 horizontal units.

Stationary drag activation uses a countdown initialized to 25.
Each call subtracts a truncated clock-provider delta.
Controlled deltas of one, two, and three first activated after 25, 13, and nine calls respectively.
Zero and 0.9 did not activate within 32 calls.

These are provider units and call counts, not host frames, game frames, or milliseconds.
Both stationary left/right press orders reached the right-drag candidate after 25 controlled unit-delta calls.
Neither entered the ordinary left-drag candidate in those runs.
Changing only press order or extending the existing short chord lacks a qualified walking rationale.

## Release and UI arbitration

The executed UI prefix queries button releases separately from held input.
A right release in the ordinary click state reaches the admitted UI recipient through its generic action dispatch.
The corresponding action is suppressed in the tested drag states and without a recipient.
Releasing both left and right still admits the right-release action under those ordinary-click prerequisites.

The V3 live chord opened the original Commands menu and preserved all 120 sampled player poses.
That observation remains valid as a failed walking scenario.
The executed release branch is compatible with that outcome; its complete live causal chain remains unmeasured.

## One corrected bounded scenario

This scenario requires a separately implemented middle-button control capability and a qualified original held-channel probe.
It authorizes no launch or input by itself.

1. Establish owned, foreground, standing World state with no open menu or held button.
2. Revalidate baseline settings, module identity, and the observed true mode predicate.
3. Record applied Type1 and edge OFF settings without assigning labels to the unnamed source predicates.
4. Select a clear interior point and record actual internal cursor and reference coordinates.
5. Send one middle-button drag with an 80-pixel requested horizontal displacement and at most 12 host frames.
6. Require observed middle admission and reference-relative internal displacement beyond the executed deadzone before release.
7. Record original input-vector admission, player state, packets, and pixels as separate observations.
8. Release the admitted button, retire its owner, remove observers, and perform normal session cleanup.

Host coordinates do not establish internal coordinates or reference-relative displacement.
If actual admission or displacement remains unavailable, stop and preserve the scenario as unqualified.
Do not replace middle input with left/right combinations or extend an uncertain gesture by replaying it.
A nonzero actor vector does not establish live player movement.

## Missing capability and remaining limits

The V3 controlled executable exposes none, left, right, and both pointer selections.
Its reference source is `e6784021f3b6d9053992a0f8318f79777f5bf15e`.
Its executable SHA256 is `25bda33f821eaa4094f50093cf4180c7c331d63a77c4f02327ff99c6f86d1d70`.
It lacks an owner-tracked middle-button gesture through the existing overlay, DirectInput, and window-message path.
Follow-up `kuluu-next-lg9.9.1.3` defines that host-only capability and regression acceptance.
No host input implementation occurred during this original-binary research session.

The live API exposes no mouse held-mask snapshot getter.
A later read-only adapter can use existing `xi.memory`, after identity and field coverage qualification.
Do not treat an existing key-state getter as a mouse-mask observation.

Live held values and message parameters were not captured during V3.
Its coordinate offsets, physical handoff reset, and unmatched cursor/body/view conditions remain separate gaps.
This contract does not qualify edge boundaries, Type1/Type2 formulas, full player-motion execution, or paired native fidelity.
Independent implementation and any later runtime acceptance require separate sessions and their existing evidence gates.
