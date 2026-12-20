---
name: client-plugins
description: Design, implement, compose, or replace Kuluu client features using Bevy Plugins and Plugin Groups, including reference baseline and enhanced profiles.
---

# Client plugins

Implement client behavior as selectable Bevy plugins with stable semantic boundaries.
Support progressive replacement from reference behavior through quality-of-life additions to comprehensive changes across subsystems.
This skill defines architecture; it does not authorize importing historical code or changing the reference pin.
Read [user decisions](../../../docs/user-decisions.md) before you design menus, launcher, input, or graphics-preset behavior.

## Establish the behavior

Classify Kuluu defects using [the reference evidence gate](../reference-client/SKILL.md#before-changing-client-behavior).
Kuluu-only corrections can proceed from reproduction evidence and independently specified acceptance checks in the current session.
Reference execution and disassembly can inform diagnosis but must not block those corrections.
Preserve plugin ownership, composition checks, lifecycle cleanup, and rendered verification when relevant.
Apply the remaining reference requirements to reference-derived behavior and extractions that require that baseline.
This requirement applies even when a Bead says to observe only before claiming fidelity.
Establish the affected reference baseline before moving existing owners or choosing baseline/enhanced policies.
Record the intended behavior, dependencies, ownership, profile selection, and acceptance checks in Beads before implementation.
Missing reference evidence blocks reference-dependent implementation, not independently specified Kuluu bug corrections.
Reuse applicable observations rather than repeating covered scenarios without a concrete reason.
Use [paired verification](../verify/SKILL.md#compare-against-the-observed-specification) before closing reference-fidelity acceptance.
Close proven Kuluu corrections using their Kuluu acceptance checks; record unresolved reference comparisons separately.
Composition success and unchanged Kuluu behavior alone do not establish reference fidelity.
Identify whether the change preserves observed reference behavior, adds an enhancement, or replaces existing behavior.
Use [reference-client](../reference-client/SKILL.md) for executable observation and [verify](../verify/SKILL.md) for Kuluu verification.
Write Kuluu code from the observable specification, not by transcribing recomp output or disassembly, as required by `AGENTS.md`.

The reference baseline targets observed behavior from `reference/xi-on-anything`, including documented uncertainty and suspected translation defects.
The profile name alone does not establish parity, retail compatibility, or complete feature coverage.
Document intentional differences, including launch helpers already authorized by the reference-client skill.

## Carry architecture into Beads

Follow [the Beads task-writing workflow](../beads/SKILL.md#architectural-direction-for-client-work) for behavior tasks and audit findings.
Put architectural direction in `design`, where the implementing agent can discover it without reading the originating chat.
Create linked extraction subtasks when existing behavior lacks a selectable plugin owner.
Keep immediate corrective work and unfinished composition acceptance explicit.

## Define replaceable boundaries

Inspect actual client publications through [direct state probes](../verify/SKILL.md#choose-the-state-probe) before defining provider admission.
Server configuration and fixture intent do not establish the client's received semantic state.
Use the affected client's MCP or socket channel; reference MCP observations cannot establish Kuluu provider state.
Keep configured values, published sources, model readiness, and rendered output distinct.
Reuse existing diagnostics before adding an observer or another state owner.

- Define typed resources, components, messages, or traits for subsystem state, inputs, outputs, and commands.
- Keep guest addresses, binary layouts, and reference calls inside adapters.
- Keep baseline consumers and enhanced consumers dependent on semantic contracts, rather than concrete providers.
- Separate shared data acquisition from replaceable policy, input mapping, presentation, and actions when their ownership differs.
- Identify required providers and optional capabilities. Reject invalid compositions clearly or disable only the unsupported feature.
- Declare ownership of input consumption, authoritative state, command submission, presentation suppression, timing, and cleanup where relevant.
- Keep unrelated features independently selectable. Render code lives in the layer crates of [docs/render-crates.md](../../../docs/render-crates.md). A new render module must name its layer in `scripts/render-layers.json`. Create another crate only when dependencies or reuse justify that boundary.

An enhancement can coexist with baseline behavior when their effects do not conflict.
A replacement must suppress or deactivate the previous behavior before producing equivalent effects.
This includes retained reference behavior, such as native input handling or drawing beneath a replacement interface.
If the adapter cannot suppress that behavior, keep replacement acceptance open and report the limitation.
Observational shadow execution may compare outputs, but must not duplicate commands or authoritative writes.

## Compose features and profiles

Use `Plugin::build` to register each feature's systems, resources, messages, and lifecycle hooks.
Use `PluginGroup` to expose named compositions and their configurable constituent plugins.
Keep the application entry point responsible for profile selection, platform configuration, and app startup.
Avoid adding feature implementation to a growing bootstrap function.

Keep a baseline composition available as enhancements replace individual capabilities.
Select enhancements explicitly through a profile or configuration. Record any deliberately chosen enhanced default.
For comprehensive changes, compose replacements across affected subsystems while retaining unaffected providers and features.
Do not require baseline plugins for behavior that a replacement completely owns.

Use `PluginGroupBuilder::set` to configure an existing plugin of the same type.
Use `disable::<BaselinePlugin>()` and `add(ReplacementPlugin)` to select a different implementation before adding the group to the app.
Do not use `set` as a generic replacement operation between different plugin types.
Expose replaceable constituent plugins through group composition instead of registering them unconditionally inside another plugin.
Avoid duplicate registration of shared providers. Make dependency ownership explicit at the composition boundary.

The following composition is illustrative; these proposed types are not existing repository APIs:

```rust,ignore
impl PluginGroup for ReferenceClientPlugins {
    fn build(self) -> PluginGroupBuilder {
        PluginGroupBuilder::start::<Self>()
            .add(SessionPlugin)
            .add(ReferenceTargetingPlugin)
            .add(ReferenceHudPlugin)
    }
}

// Choose this composition before App::add_plugins.
let enhanced = ReferenceClientPlugins
    .build()
    .disable::<ReferenceTargetingPlugin>()
    .add(EnhancedTargetingPlugin)
    .add(TargetDetailsPlugin);
```

Here, `SessionPlugin` and `ReferenceHudPlugin` remain available during targeting replacement.
Their contracts must support the selected targeting provider without depending on its concrete implementation.
Check APIs against the workspace's resolved Bevy version before implementing examples.
See Bevy's [PluginGroupBuilder documentation](https://docs.rs/bevy/latest/bevy/app/struct.PluginGroupBuilder.html) for composition operations.

## Keep one feature in one module tree

Put each HUD or menu feature in one module tree named for the feature.
The tree holds `plugin.rs`, `model.rs`, `input.rs`, a view module, and `tests`.
`model.rs` holds typed state and messages, without Bevy UI.
`input.rs` routes keys in the feature's input mode.
The view module builds Bevy UI from shared tokens and the shared menu list.
Only `plugin.rs` registers the feature's systems, resources, and messages.
Expose public `SystemSet`s from `plugin.rs` for stages that other features order against.
Central files add the plugin or its `PluginGroup`. They never register feature systems.
The render and native crates each hold their half under the same feature name.
Split by responsibility, not by line count.
Example: the catalogue menu in `kuluu-render-windows/src/hud/catalogue_menu` and `kuluu/src/view_native/text_input/catalogue_menu`.

## Order execution and manage activation

Plugin registration order does not establish system execution order.
Expose public `SystemSet`s for meaningful stages and configure their ordering with explicit schedule constraints.
Define snapshot freshness, command timing, deferred changes, and update cadence where they affect behavior.
Keep required build-time resource ordering explicit, separate from runtime scheduling.

Builder selection occurs during app construction; disabling a builder entry does not remove an installed plugin at runtime.
Use states, activation resources, and run conditions when runtime switching is required.
Run conditions alone do not clean up entities, release held input, restore suppressed presentation, or stop background work.
Define deactivation, disconnect, zone transition, reactivation, and shutdown behavior for resources the feature owns.
Transfer exclusive ownership before enabling replacement effects. Reject incompatible combinations instead of relying on last-writer behavior.
Provide baseline fallback only when the handoff is defined and verified.
Do not build a general capability registry or dynamic loader unless a concrete composition requires it.

## Verify the composition

Select checks that cover the affected boundary:

- Baseline behavior remains available without optional enhancements.
- Each optional feature can be omitted without breaking unrelated features or shared providers.
- Replacement selection leaves exactly one owner for each exclusive effect.
- Missing dependencies and conflicting owners produce defined, visible outcomes.
- System ordering preserves required state freshness and command timing.
- Runtime switches, when supported, clean up and restore ownership without stale state or duplicate effects.
- Rendered behavior matches evidence, or records the intended difference. Compare packets and timing when relevant.

Use small headless Bevy apps for composition and lifecycle checks when rendering is unnecessary.
Test registration permutations only when the contract promises registration-order independence.
Record source versions, reference identity, local patches, game hash, settings, scenario, and unresolved acceptance checks in Beads.
Keep baseline evidence separate from evidence for intentional enhancements.

## Architectural examples

### Official Bevy examples

Start with these official examples when choosing plugin boundaries and composition APIs:

- [Plugin](https://bevy.org/examples/application/plugin/): plugin configuration becomes resources and systems during app construction.
- [Plugin Group](https://bevy.org/examples/application/plugin-group/): a custom group exposes constituent plugins for disabling and registration ordering.
- [Game Menu](https://github.com/bevyengine/bevy/blob/main/examples/showcase/game_menu.rs): separate splash, menu, and game modules register function plugins.
  It combines state entry systems, update conditions, and `DespawnOnExit` for screen lifecycle management.
- [Custom Render Phase](https://github.com/bevyengine/bevy/blob/main/examples/shader_advanced/custom_render_phase.rs): a rendering plugin configures extraction, render resources, and ordered render systems.
  Consult this when a feature spans the main world and `RenderApp`.
- [States](https://github.com/bevyengine/bevy/blob/main/examples/state/states.rs): state entry, conditional updates, and explicit exit cleanup.
- [Example index](https://github.com/bevyengine/bevy/tree/main/examples): discover additional game, scheduling, rendering, and lifecycle examples as needed.

The game-menu example uses function plugins; use named plugin types when callers need type-based group customization.
These examples demonstrate mechanisms, not Kuluu's ownership handoffs or verified replacement behavior.
Bevy's `main` branch and website examples can differ from the workspace's resolved release.
Check `Cargo.lock`, then consult the corresponding release tag or resolved dependency source before adapting APIs.
Do not update Bevy merely to match an example.

### Repository examples

Read these examples when choosing feature boundaries or composition checks.
They are source-design examples, not executable parity evidence or instructions to import the historical workspace.

Current repository: `kuluu/src/view_native/world_plugins.rs` exposes movement, grounding, navigation, and optional overlay plugins through `WorldPlugins`.

User-supplied worktree: `/Users/jon/.codex/worktrees/recomp-bevy-pipeline/ffxi/`, inspected at commit `e2227082c2609b116cf4cb65f9491184997bfca5`.
The following inspected files had no local changes:

- `recomp/app/src/lib.rs`: `SemanticTargetPlugins`, independent feature selection, and an optional agreement plugin.
- `recomp/app/tests/composition.rs`: registration permutations and isolation when a capability is missing.
- `recomp/bevy/src/semantic.rs`: typed semantic contracts and ordered `SemanticSystems` stages.
- `recomp/features/target-panel/src/lib.rs`: feature registration, semantic action requests, and activation-aware presentation.
- `recomp/features/agreement-skip/src/lib.rs`: a small feature plugin with bounded behavior and cleanup responsibility.

Reuse architectural ideas selectively. Review licensing, attribution, tests, and source identity separately before any source import.
