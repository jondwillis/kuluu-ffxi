import bevy_ui_render::ui_vertex_output::UiVertexOutput;

// The additive screen colour (stage 0x72, cutscene.rs ScreenAdd). The
// pipeline blends One/One, so the output RGB is added to the frame and the
// target clamps the sum. The reference adds gamma-encoded values; adding the
// same amount to linear values lands close to it over a mid-grey scene, and
// both saturate at full white.

@group(1) @binding(0)
var<uniform> color: vec4<f32>;

@fragment
fn fragment(in: UiVertexOutput) -> @location(0) vec4<f32> {
    return vec4<f32>(color.rgb, 0.0);
}
